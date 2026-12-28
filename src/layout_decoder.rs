//! Decoding of the PP-DocLayout output tensor into page-space regions.
//!
//! PP-DocLayoutV3 exported `[class, score, x0, y0, x1, y1, read_order]`
//! rows; V4 exports quadrilaterals in the model, but its ONNX deployment
//! keeps the same rectangular row decode (and some exports drop the explicit
//! read-order column).  We therefore decode strictly by the tensor's last
//! dimension: 7 columns carry a reading-order index, 6 columns do not, and a
//! leading batch dimension of 1 is ignored.
//!
//! The boxes are in rendered-pixel coordinates (the PaddleDetection export
//! passes `im_shape`/`scale_factor` at the resize target), so the page-space
//! mapping is the existing convention: `point = pixel / (dpi / 72)`.

use std::cmp::Ordering;
use std::fmt;

/// One decoded row, still in rendered-pixel coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct RawDetection {
    pub class_id: usize,
    pub score: f32,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub read_order: i64,
}

/// A detection mapped into page-space points (top-left origin), matching the
/// single-page JSON written by the original `layout-head` command.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub class: String,
    pub score: f32,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub read_order: i64,
    /// Four `(x, y)` corners in page points (top-left origin), clockwise from
    /// top-left. `None` for detector exports that only carry an axis-aligned
    /// box (PP-DocLayoutV3's 6/7-column rows).
    pub corners: Option<[[f64; 2]; 4]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodeError {
    EmptyShape,
    UnsupportedRowWidth(usize),
    RaggedTensor { elements: usize, row_width: usize },
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyShape => f.write_str("box tensor has no shape"),
            Self::UnsupportedRowWidth(width) => {
                write!(f, "box rows have {width} columns, expected 6 or 7")
            }
            Self::RaggedTensor {
                elements,
                row_width,
            } => write!(
                f,
                "box tensor has {elements} elements, not a multiple of {row_width}"
            ),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Returns the row width accepted by the decoder (`6` or `7`).
pub fn row_width(shape: &[i64]) -> Result<usize, DecodeError> {
    match shape.last() {
        Some(6) => Ok(6),
        Some(7) => Ok(7),
        Some(other) => Err(DecodeError::UnsupportedRowWidth(*other as usize)),
        None => Err(DecodeError::EmptyShape),
    }
}

/// Decodes every row of the tensor.  A `[1, N, 6]`/`[1, N, 7]` batch
/// dimension is just a leading dimension and needs no special case because
/// the row count comes from the data length and the row width.
pub fn decode_rows(shape: &[i64], data: &[f32]) -> Result<Vec<RawDetection>, DecodeError> {
    let row_width = row_width(shape)?;
    if data.len() % row_width != 0 {
        return Err(DecodeError::RaggedTensor {
            elements: data.len(),
            row_width,
        });
    }
    let rows = data.len() / row_width;
    let mut detections = Vec::with_capacity(rows);
    for row in 0..rows {
        let base = row * row_width;
        let class = data[base].max(0.0) as usize;
        let score = data[base + 1];
        let read_order = if row_width >= 7 {
            data[base + 6] as i64
        } else {
            row as i64
        };
        detections.push(RawDetection {
            class_id: class,
            score,
            x0: data[base + 2],
            y0: data[base + 3],
            x1: data[base + 4],
            y1: data[base + 5],
            read_order,
        });
    }
    Ok(detections)
}

/// Maps decoded pixel rows into score-filtered, reading-order-sorted
/// page-space regions.  `labels` may be shorter than the tensor's class ids;
/// a missing label falls back to the numeric id, which is also how the class
/// count is taken from the tensor instead of a fixed 25-class table.
pub fn rows_to_regions(
    rows: &[RawDetection],
    labels: &[String],
    dpi: f32,
    score_threshold: f32,
) -> Vec<Region> {
    let pixels_per_point = f64::from(dpi) / 72.0;
    let mut regions: Vec<Region> = Vec::new();
    for row in rows {
        if row.score < score_threshold {
            continue;
        }
        regions.push(Region {
            class: labels
                .get(row.class_id)
                .cloned()
                .unwrap_or_else(|| row.class_id.to_string()),
            score: row.score,
            x0: f64::from(row.x0) / pixels_per_point,
            y0: f64::from(row.y0) / pixels_per_point,
            x1: f64::from(row.x1) / pixels_per_point,
            y1: f64::from(row.y1) / pixels_per_point,
            read_order: row.read_order,
            corners: None,
        });
    }
    regions.sort_by(|a, b| {
        a.read_order
            .cmp(&b.read_order)
            .then_with(|| a.y0.partial_cmp(&b.y0).unwrap_or(Ordering::Equal))
            .then_with(|| a.x0.partial_cmp(&b.x0).unwrap_or(Ordering::Equal))
    });
    regions
}

/// One detected page ready to be exported as the portable
/// [`torcular_layout::doc_ir::LayoutAnalysis`] translation input.
pub struct AnalysisPageInput<'a> {
    pub page: u32,
    pub width_pt: f64,
    pub height_pt: f64,
    pub regions: &'a [Region],
}

/// Converts top-left-origin detector regions (rendered pixels scaled to
/// page points) into the bottom-left-origin analysis contract consumed by
/// `translate-dual --analysis`.  The y axis is flipped and boxes are clamped
/// to the page; reading order becomes `order`, score becomes `confidence`.
pub fn to_layout_analysis(
    pages: &[AnalysisPageInput<'_>],
) -> torcular_layout::doc_ir::LayoutAnalysis {
    let mut analyzed = Vec::with_capacity(pages.len());
    for input in pages {
        let width = input.width_pt.max(0.0);
        let height = input.height_pt.max(0.0);
        let regions = input
            .regions
            .iter()
            .map(|region| {
                let left = region.x0.clamp(0.0, width);
                let right = region.x1.clamp(0.0, width);
                let top_from_top = region.y0.clamp(0.0, height);
                let bottom_from_top = region.y1.clamp(0.0, height);
                let bottom = height - bottom_from_top;
                let top = height - top_from_top;
                torcular_layout::doc_ir::AnalyzedRegion {
                    latex: None,
                    formula_png: None,
                    label: region.class.clone(),
                    bbox: [left, bottom, right, top],
                    order: (region.read_order >= 0).then_some(region.read_order as u32),
                    confidence: Some(f64::from(region.score.clamp(0.0, 1.0))),
                    lines: Vec::new(),
                }
            })
            .collect();
        analyzed.push(torcular_layout::doc_ir::AnalyzedPage {
            page: Some(input.page),
            regions,
            tables: Vec::new(),
        });
    }
    torcular_layout::doc_ir::LayoutAnalysis {
        producer: Some("torcular-layout-head".to_string()),
        pages: analyzed,
    }
}

fn detector_number(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Result<f64, String> {
    object
        .get(key)
        .and_then(serde_json::Value::as_f64)
        .ok_or_else(|| format!("detector JSON: missing numeric {key}"))
}

/// Parses the JSON emitted by `torcular layout detect` (single-page
/// `regions` form or multi-page `pages` form) into the portable translation
/// analysis contract, applying the same y-flip and clamping as
/// [`to_layout_analysis`].
pub fn detector_json_to_analysis(
    value: &serde_json::Value,
) -> Result<torcular_layout::doc_ir::LayoutAnalysis, String> {
    let pages: Vec<&serde_json::Value> =
        if let Some(pages) = value.get("pages").and_then(serde_json::Value::as_array) {
            pages.iter().collect()
        } else if value.get("regions").is_some() {
            vec![value]
        } else {
            return Err("detector JSON: expected single-page regions or pages".to_string());
        };
    let mut owned_regions: Vec<Vec<Region>> = Vec::with_capacity(pages.len());
    let mut metadata: Vec<(u32, f64, f64)> = Vec::with_capacity(pages.len());
    for (index, page) in pages.iter().enumerate() {
        let object = page
            .as_object()
            .ok_or_else(|| format!("detector JSON: page {} is not an object", index + 1))?;
        let width =
            detector_number(object, "width_pt").or_else(|_| detector_number(object, "width"))?;
        let height =
            detector_number(object, "height_pt").or_else(|_| detector_number(object, "height"))?;
        let page_number = object
            .get("page")
            .and_then(serde_json::Value::as_u64)
            .map(|page| page as u32)
            .unwrap_or(index as u32 + 1);
        let mut regions = Vec::new();
        if let Some(items) = object.get("regions").and_then(serde_json::Value::as_array) {
            for (region_index, item) in items.iter().enumerate() {
                let region = item.as_object().ok_or_else(|| {
                    format!(
                        "detector JSON: page {page_number} region {region_index} is not an object"
                    )
                })?;
                let class = region
                    .get("class")
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| {
                        format!(
                            "detector JSON: page {page_number} region {region_index} missing class"
                        )
                    })?;
                regions.push(Region {
                    class: class.to_string(),
                    score: detector_number(region, "score").unwrap_or(0.0) as f32,
                    x0: detector_number(region, "x0")?,
                    y0: detector_number(region, "y0")?,
                    x1: detector_number(region, "x1")?,
                    y1: detector_number(region, "y1")?,
                    read_order: region
                        .get("read_order")
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(region_index as i64),
                    corners: None,
                });
            }
        }
        owned_regions.push(regions);
        metadata.push((page_number, width, height));
    }
    let inputs: Vec<AnalysisPageInput<'_>> = metadata
        .iter()
        .zip(owned_regions.iter())
        .map(|((page, width_pt, height_pt), regions)| AnalysisPageInput {
            page: *page,
            width_pt: *width_pt,
            height_pt: *height_pt,
            regions,
        })
        .collect();
    Ok(to_layout_analysis(&inputs))
}

/// The largest class id present in the tensor, useful for reporting an
/// effective class count when the labels file is shorter than the model.
#[cfg_attr(not(test), allow(dead_code))]
pub fn max_class_id(rows: &[RawDetection]) -> Option<usize> {
    rows.iter().map(|row| row.class_id).max()
}


/// Page-level geometry predicted by PP-DocLayoutV4's deformation head.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageWarp {
    /// Rectifying roll in degrees, `[-180, 180)`.
    pub roll_deg: f64,
    /// Confidence of the roll quadrant; rectification is skipped below 0.9.
    pub quadrant_confidence: f64,
    /// Shear in degrees.
    pub shear_deg: f64,
    /// Horizontal perspective (keystone) coefficient.
    pub perspective_x: f64,
    /// Vertical perspective (keystone) coefficient.
    pub perspective_y: f64,
}

/// Decodes PP-DocLayoutV4's postprocessed ONNX outputs.
///
/// `quads` is `[class, score, x1, y1, ..., x4, y4]` per detection in rendered
/// pixels (already scaled by the model's `scale_factor` input),
/// `query_indices` maps each detection back to its decoder query, and the two
/// `[num_queries, num_queries]` matrices are the D²RO relative and successor
/// logits.  Returns page-point regions sorted by reading order.
#[allow(clippy::too_many_arguments)]
pub fn decode_v4(
    quads: &[f32],
    query_indices: &[i64],
    count: usize,
    relative: &[f32],
    successor: &[f32],
    num_queries: usize,
    labels: &[String],
    dpi: f32,
    score_threshold: f32,
) -> Vec<Region> {
    let pixels_per_point = f64::from(dpi) / 72.0;
    let kept_count = count
        .min(quads.len() / 10)
        .min(query_indices.len())
        .min(num_queries.max(1));
    if kept_count == 0 || num_queries == 0 {
        return Vec::new();
    }

    struct Kept {
        query: usize,
        class: usize,
        score: f32,
        corners: [[f64; 2]; 4],
    }

    let mut kept: Vec<Kept> = Vec::new();
    for index in 0..kept_count {
        let base = index * 10;
        let score = quads[base + 1];
        if !(score >= score_threshold) {
            continue;
        }
        let query = query_indices[index];
        if query < 0 {
            continue;
        }
        let query = query as usize;
        if query >= num_queries {
            continue;
        }
        let mut corners = [[0.0f64; 2]; 4];
        for corner in 0..4 {
            corners[corner] = [
                f64::from(quads[base + 2 + corner * 2]) / pixels_per_point,
                f64::from(quads[base + 3 + corner * 2]) / pixels_per_point,
            ];
        }
        kept.push(Kept {
            query,
            class: quads[base].max(0.0) as usize,
            score,
            corners,
        });
    }
    if kept.is_empty() {
        return Vec::new();
    }

    // The pairwise matrices are indexed by decoder query, not by detection:
    // one query may appear under several labels.  Restrict them to the
    // queries that survived the score threshold, in ascending order, matching
    // `torch.unique` in the reference postprocess.
    let mut unique_queries: Vec<usize> = kept.iter().map(|item| item.query).collect();
    unique_queries.sort_unstable();
    unique_queries.dedup();
    let sub_len = unique_queries.len();
    let mut sub_relative = vec![0.0f32; sub_len * sub_len];
    let mut sub_successor = vec![0.0f32; sub_len * sub_len];
    for row in 0..sub_len {
        for column in 0..sub_len {
            let source = unique_queries[row] * num_queries + unique_queries[column];
            sub_relative[row * sub_len + column] = relative.get(source).copied().unwrap_or(0.0);
            sub_successor[row * sub_len + column] = successor.get(source).copied().unwrap_or(0.0);
        }
    }
    let ranks = decode_reading_order(&sub_relative, &sub_successor, sub_len);

    let mut ordered: Vec<(i64, usize, Kept)> = kept
        .into_iter()
        .map(|item| {
            let local = unique_queries
                .binary_search(&item.query)
                .expect("query was collected above");
            (ranks[local] as i64, item.query, item)
        })
        .collect();
    ordered.sort_by_key(|(rank, _, _)| *rank);

    ordered
        .into_iter()
        .map(|(rank, _, item)| {
            let x0 = item.corners.iter().map(|corner| corner[0]).fold(f64::INFINITY, f64::min);
            let x1 = item
                .corners
                .iter()
                .map(|corner| corner[0])
                .fold(f64::NEG_INFINITY, f64::max);
            let y0 = item.corners.iter().map(|corner| corner[1]).fold(f64::INFINITY, f64::min);
            let y1 = item
                .corners
                .iter()
                .map(|corner| corner[1])
                .fold(f64::NEG_INFINITY, f64::max);
            Region {
                class: labels
                    .get(item.class)
                    .cloned()
                    .unwrap_or_else(|| item.class.to_string()),
                score: item.score,
                x0,
                y0,
                x1,
                y1,
                read_order: rank,
                corners: Some(item.corners),
            }
        })
        .collect()
}

/// Decodes the D²RO reading order (PaddleX's successor/relative decoder).
///
/// `successor[i * n + j] > 0` means `j` directly follows `i`;
/// `relative[i * n + j] > 0` means `i` is read before `j`.  The successor
/// graph is made acyclic by dropping the weakest edge of the first DFS cycle,
/// split into connected components, sorted topologically inside each, and the
/// components are ordered by their mean relative-order vote.
pub fn decode_reading_order(relative: &[f32], successor: &[f32], n: usize) -> Vec<usize> {
    if n <= 1 {
        return vec![0; n];
    }
    let mut edges: Vec<((usize, usize), f32)> = Vec::new();
    for row in 0..n {
        for column in 0..n {
            let value = successor[row * n + column];
            if row != column && value > 0.0 {
                edges.push(((row, column), value));
            }
        }
    }
    let dag = remove_cycles(n, edges);
    let components = connected_components(n, &dag);

    let mut relative_scores = vec![0.0f64; n * n];
    for row in 0..n {
        for column in 0..n {
            relative_scores[row * n + column] = if row == column {
                0.0
            } else {
                sigmoid(f64::from(relative[row * n + column]))
            };
        }
    }
    let mut node_votes = vec![0.0f64; n];
    for column in 0..n {
        for row in 0..n {
            node_votes[column] += relative_scores[row * n + column];
        }
    }

    let mut component_orders: Vec<(f64, Vec<usize>)> = Vec::new();
    for component in components {
        if component.len() == 1 {
            component_orders.push((node_votes[component[0]], component));
            continue;
        }
        let mut nodes = component;
        nodes.sort_unstable();
        let mut local_index = vec![usize::MAX; n];
        for (local, node) in nodes.iter().enumerate() {
            local_index[*node] = local;
        }
        let local_edges: Vec<(usize, usize)> = dag
            .iter()
            .filter(|(a, b)| local_index[*a] != usize::MAX && local_index[*b] != usize::MAX)
            .map(|(a, b)| (local_index[*a], local_index[*b]))
            .collect();
        let local_scores: Vec<f64> = {
            let mut scores = vec![0.0f64; nodes.len() * nodes.len()];
            for (row, node) in nodes.iter().enumerate() {
                for (column, other) in nodes.iter().enumerate() {
                    scores[row * nodes.len() + column] = relative_scores[node * n + other];
                }
            }
            scores
        };
        let local_order = topological_sort(nodes.len(), &local_edges, &local_scores);
        let order: Vec<usize> = local_order.iter().map(|local| nodes[*local]).collect();
        let mean = order.iter().map(|node| node_votes[*node]).sum::<f64>() / order.len() as f64;
        component_orders.push((mean, order));
    }
    // Python's `sort` is stable, so equal means keep discovery order.
    component_orders.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut ranks = vec![0usize; n];
    let mut rank = 0;
    for (_, order) in component_orders {
        for node in order {
            ranks[node] = rank;
            rank += 1;
        }
    }
    ranks
}

/// Parses the five deformation values into [`PageWarp`].
pub fn decode_warp(values: &[f32]) -> Option<PageWarp> {
    if values.len() < 5 {
        return None;
    }
    Some(PageWarp {
        roll_deg: f64::from(values[0]),
        quadrant_confidence: f64::from(values[1]),
        shear_deg: f64::from(values[2]),
        perspective_x: f64::from(values[3]),
        perspective_y: f64::from(values[4]),
    })
}

fn sigmoid(value: f64) -> f64 {
    if value >= 0.0 {
        1.0 / (1.0 + (-value).exp())
    } else {
        let exponential = value.exp();
        exponential / (1.0 + exponential)
    }
}

fn remove_cycles(n: usize, mut edges: Vec<((usize, usize), f32)>) -> Vec<(usize, usize)> {
    while let Some(cycle) = find_cycle(n, &edges) {
        let mut weakest_index = 0;
        let mut weakest = f32::INFINITY;
        for step in 0..cycle.len() {
            let edge = (cycle[step], cycle[(step + 1) % cycle.len()]);
            let value = edges
                .iter()
                .find(|(key, _)| *key == edge)
                .map(|(_, value)| *value)
                .unwrap_or(f32::INFINITY);
            if value < weakest {
                weakest = value;
                weakest_index = step;
            }
        }
        let drop = (cycle[weakest_index], cycle[(weakest_index + 1) % cycle.len()]);
        edges.retain(|(key, _)| *key != drop);
    }
    edges.into_iter().map(|(key, _)| key).collect()
}

fn find_cycle(n: usize, edges: &[((usize, usize), f32)]) -> Option<Vec<usize>> {
    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); n];
    for ((from, to), _) in edges {
        adjacency[*from].push(*to);
    }
    let mut visited = vec![false; n];
    let mut on_path = vec![false; n];
    for node in 0..n {
        if visited[node] {
            continue;
        }
        let mut path = Vec::new();
        if let Some(cycle) = visit(node, &adjacency, &mut visited, &mut on_path, &mut path) {
            return Some(cycle);
        }
    }
    None
}

fn visit(
    node: usize,
    adjacency: &[Vec<usize>],
    visited: &mut [bool],
    on_path: &mut [bool],
    path: &mut Vec<usize>,
) -> Option<Vec<usize>> {
    visited[node] = true;
    on_path[node] = true;
    path.push(node);
    for &neighbor in &adjacency[node] {
        if !visited[neighbor] {
            if let Some(cycle) = visit(neighbor, adjacency, visited, on_path, path) {
                return Some(cycle);
            }
        } else if on_path[neighbor] {
            let start = path.iter().position(|&item| item == neighbor)?;
            return Some(path[start..].to_vec());
        }
    }
    path.pop();
    on_path[node] = false;
    None
}

fn connected_components(n: usize, edges: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..n).collect();
    for (from, to) in edges {
        union(&mut parent, *from, *to);
    }
    let mut root_component = vec![usize::MAX; n];
    let mut components: Vec<Vec<usize>> = Vec::new();
    for node in 0..n {
        let root = find_root(&mut parent, node);
        if root_component[root] == usize::MAX {
            root_component[root] = components.len();
            components.push(Vec::new());
        }
        components[root_component[root]].push(node);
    }
    components
}

fn find_root(parent: &mut [usize], node: usize) -> usize {
    if parent[node] != node {
        let root = find_root(parent, parent[node]);
        parent[node] = root;
    }
    parent[node]
}

fn union(parent: &mut [usize], left: usize, right: usize) {
    let left_root = find_root(parent, left);
    let right_root = find_root(parent, right);
    if left_root != right_root {
        parent[right_root] = left_root;
    }
}

fn topological_sort(n: usize, edges: &[(usize, usize)], scores: &[f64]) -> Vec<usize> {
    let mut in_degree = vec![0usize; n];
    let mut graph: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (from, to) in edges {
        graph[*from].push(*to);
        in_degree[*to] += 1;
    }
    let mut candidates: Vec<usize> = (0..n).filter(|&node| in_degree[node] == 0).collect();
    let mut order = Vec::with_capacity(n);
    while !candidates.is_empty() {
        let best = if candidates.len() == 1 {
            candidates[0]
        } else {
            let mut best = candidates[0];
            let mut best_score = -1.0f64;
            for &candidate in &candidates {
                let score: f64 = candidates
                    .iter()
                    .filter(|&&other| other != candidate)
                    .map(|&other| scores[candidate * n + other])
                    .sum();
                if score > best_score || (score == best_score && candidate < best) {
                    best_score = score;
                    best = candidate;
                }
            }
            best
        };
        candidates.retain(|&candidate| candidate != best);
        order.push(best);
        for &neighbor in &graph[best] {
            in_degree[neighbor] = in_degree[neighbor].saturating_sub(1);
            if in_degree[neighbor] == 0 {
                candidates.push(neighbor);
            }
        }
    }
    if order.len() < n {
        for node in 0..n {
            if !order.contains(&node) {
                order.push(node);
            }
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels() -> Vec<String> {
        ["text", "image", "table"]
            .iter()
            .map(|s| (*s).to_string())
            .collect()
    }

    #[test]
    fn decodes_seven_column_rows_and_maps_to_page_points() {
        let data = vec![
            0.0, 0.9, 20.0, 40.0, 220.0, 240.0, 2.0, //
            2.0, 0.8, 0.0, 0.0, 10.0, 10.0, 1.0,
        ];
        let rows = decode_rows(&[2, 7], &data).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].class_id, 0);
        assert_eq!(rows[0].read_order, 2);

        // 144 dpi is exactly 2 px per point.
        let regions = rows_to_regions(&rows, &labels(), 144.0, 0.5);
        assert_eq!(regions.len(), 2);
        assert_eq!(regions[0].class, "table");
        assert_eq!(regions[0].read_order, 1);
        assert_eq!(regions[1].class, "text");
        assert_eq!(regions[1].read_order, 2);
        assert_eq!(regions[1].x0, 10.0);
        assert_eq!(regions[1].y0, 20.0);
        assert_eq!(regions[1].x1, 110.0);
        assert_eq!(regions[1].y1, 120.0);
    }

    #[test]
    fn analysis_export_flips_y_clamps_and_keeps_reading_order() {
        let regions = vec![
            Region {
                class: "title".to_string(),
                score: 0.5,
                x0: 10.0,
                y0: 10.0,
                x1: 110.0,
                y1: 40.0,
                read_order: 0,
                corners: None,
            },
            Region {
                class: "text".to_string(),
                score: 1.5,
                x0: -5.0,
                y0: 80.0,
                x1: 250.0,
                y1: 120.0,
                read_order: -1,
                corners: None,
            },
        ];
        let input = [AnalysisPageInput {
            page: 2,
            width_pt: 200.0,
            height_pt: 100.0,
            regions: &regions,
        }];
        let analysis = to_layout_analysis(&input);
        assert_eq!(analysis.producer.as_deref(), Some("torcular-layout-head"));
        let page = analysis.page(2).expect("page 2");
        assert_eq!(page.regions.len(), 2);
        assert_eq!(page.regions[0].label, "title");
        assert_eq!(page.regions[0].bbox, [10.0, 60.0, 110.0, 90.0]);
        assert_eq!(page.regions[0].order, Some(0));
        assert_eq!(page.regions[0].confidence, Some(0.5));
        assert_eq!(page.regions[1].bbox, [0.0, 0.0, 200.0, 20.0]);
        assert_eq!(page.regions[1].order, None);
        assert_eq!(page.regions[1].confidence, Some(1.0));
        let encoded = serde_json::to_string(&analysis).expect("json");
        let decoded: torcular_layout::doc_ir::LayoutAnalysis =
            serde_json::from_str(&encoded).expect("parse");
        assert_eq!(decoded, analysis);
    }

    #[test]
    fn detector_json_converts_single_and_multi_page_outputs() {
        let single: serde_json::Value = serde_json::from_str(
            r#"{"page":3,"width_pt":200.0,"height_pt":100.0,"regions":[
                {"class":"display_formula","score":0.8,"x0":10.0,"y0":10.0,"x1":60.0,"y1":40.0,"read_order":4}
            ]}"#,
        )
        .unwrap();
        let converted = detector_json_to_analysis(&single).unwrap();
        let page = converted.page(3).expect("single page");
        assert_eq!(page.regions[0].label, "display_formula");
        assert_eq!(page.regions[0].bbox, [10.0, 60.0, 60.0, 90.0]);
        assert_eq!(page.regions[0].order, Some(4));
        assert_eq!(
            torcular_layout::doc_ir::class_for_label(&page.regions[0].label),
            Some(torcular_layout::doc_ir::SemClass::Formula)
        );

        let multi: serde_json::Value = serde_json::from_str(
            r#"{"pages":[
                {"page":1,"width":100.0,"height":100.0,"regions":[]},
                {"page":2,"width":300.0,"height":200.0,"regions":[
                    {"class":"vertical_text","score":0.6,"x0":5.0,"y0":20.0,"x1":50.0,"y1":70.0,"read_order":1}
                ]}
            ]}"#,
        )
        .unwrap();
        let converted = detector_json_to_analysis(&multi).unwrap();
        assert_eq!(converted.pages.len(), 2);
        let page = converted.page(2).expect("multi page");
        assert_eq!(page.regions[0].label, "vertical_text");
        assert_eq!(page.regions[0].bbox, [5.0, 130.0, 50.0, 180.0]);
        assert!(detector_json_to_analysis(&serde_json::json!({"foo": 1})).is_err());
    }

    #[test]
    fn six_column_rows_keep_tensor_order_as_reading_order() {
        let data = vec![
            1.0, 0.9, 10.0, 10.0, 30.0, 30.0, //
            0.0, 0.7, 0.0, 0.0, 5.0, 5.0,
        ];
        let rows = decode_rows(&[2, 6], &data).unwrap();
        assert_eq!(rows[0].read_order, 0);
        assert_eq!(rows[1].read_order, 1);
        let regions = rows_to_regions(&rows, &labels(), 72.0, 0.5);
        assert_eq!(regions[0].class, "image");
        assert_eq!(regions[1].class, "text");
        assert_eq!(regions[0].x0, 10.0);
    }

    #[test]
    fn batched_six_column_rows_decode_like_unbatched() {
        let data = vec![
            0.0, 0.9, 0.0, 0.0, 20.0, 20.0, //
            1.0, 0.8, 20.0, 20.0, 40.0, 40.0, //
        ];
        let rows = decode_rows(&[1, 2, 6], &data).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].class_id, 1);
        assert_eq!(rows[1].x0, 20.0);
    }

    #[test]
    fn batched_seven_column_rows_keep_their_reading_order() {
        let data = vec![
            2.0, 0.9, 0.0, 0.0, 20.0, 20.0, 5.0, //
            0.0, 0.8, 20.0, 20.0, 40.0, 40.0, 4.0, //
        ];
        let rows = decode_rows(&[1, 2, 7], &data).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].read_order, 5);
        assert_eq!(rows[1].read_order, 4);
        let regions = rows_to_regions(&rows, &labels(), 72.0, 0.5);
        assert_eq!(regions[0].class, "text");
        assert_eq!(regions[1].class, "table");
    }

    #[test]
    fn score_filter_and_numeric_labels_take_the_class_count_from_the_tensor() {
        let data = vec![
            7.0, 0.4, 0.0, 0.0, 1.0, 1.0, 0.0, //
            7.0, 0.9, 0.0, 0.0, 2.0, 2.0, 1.0,
        ];
        let rows = decode_rows(&[2, 7], &data).unwrap();
        assert_eq!(max_class_id(&rows), Some(7));
        let regions = rows_to_regions(&rows, &labels(), 72.0, 0.5);
        assert_eq!(regions.len(), 1);
        assert_eq!(regions[0].class, "7");
    }

    #[test]
    fn rejects_five_column_rows_and_ragged_tensors() {
        assert_eq!(
            decode_rows(&[2, 5], &[0.0; 10]),
            Err(DecodeError::UnsupportedRowWidth(5))
        );
        assert_eq!(
            decode_rows(&[2, 7], &[0.0; 13]),
            Err(DecodeError::RaggedTensor {
                elements: 13,
                row_width: 7
            })
        );
    }

    #[test]
    fn reading_order_follows_a_successor_chain() {
        let n = 3;
        let mut successor = vec![0.0f32; n * n];
        successor[1] = 2.0; // 0 -> 1
        successor[1 * n + 2] = 2.0; // 1 -> 2
        let relative = vec![0.0f32; n * n];
        assert_eq!(decode_reading_order(&relative, &successor, n), vec![0, 1, 2]);
    }

    #[test]
    fn reading_order_drops_the_weakest_edge_of_the_first_cycle() {
        let n = 3;
        let mut successor = vec![0.0f32; n * n];
        successor[1] = 3.0; // 0 -> 1
        successor[1 * n + 2] = 1.0; // 1 -> 2 (weakest)
        successor[2 * n] = 2.0; // 2 -> 0
        let relative = vec![0.0f32; n * n];
        // 1 -> 2 is removed, leaving 2 -> 0 -> 1.
        assert_eq!(decode_reading_order(&relative, &successor, n), vec![1, 2, 0]);
    }

    #[test]
    fn reading_order_orders_components_by_relative_votes() {
        let n = 4;
        let mut successor = vec![0.0f32; n * n];
        successor[1] = 1.0; // 0 -> 1
        successor[2 * n + 3] = 1.0; // 2 -> 3
        let mut relative = vec![0.0f32; n * n];
        for row in [2, 3] {
            for column in [0, 1] {
                relative[row * n + column] = 10.0;
            }
        }
        // Component {2, 3} has the lower mean vote, so it is read first.
        assert_eq!(decode_reading_order(&relative, &successor, n), vec![2, 3, 0, 1]);
    }

    #[test]
    fn decode_v4_orders_detections_and_keeps_quadrilaterals() {
        let n = 2;
        let labels: Vec<String> = ["text", "title"].iter().map(|s| (*s).to_string()).collect();
        // [class, score, x1, y1, x2, y2, x3, y3, x4, y4] in pixels at 72 dpi.
        let quads = vec![
            0.0, 0.9, 10.0, 10.0, 110.0, 10.0, 110.0, 40.0, 10.0, 40.0, //
            1.0, 0.8, 10.0, 50.0, 110.0, 50.0, 110.0, 80.0, 10.0, 80.0,
        ];
        let query_indices = vec![0i64, 1i64];
        let mut successor = vec![0.0f32; n * n];
        successor[0 * n + 1] = 5.0; // query 0 -> query 1
        let relative = vec![0.0f32; n * n];
        let regions = decode_v4(
            &quads,
            &query_indices,
            n,
            &relative,
            &successor,
            n,
            &labels,
            72.0,
            0.5,
        );
        assert_eq!(regions.len(), 2);
        assert_eq!(regions[0].class, "text");
        assert_eq!(regions[0].read_order, 0);
        assert_eq!(regions[0].corners.unwrap()[0], [10.0, 10.0]);
        assert_eq!(regions[0].x0, 10.0);
        assert_eq!(regions[0].y1, 40.0);
        assert_eq!(regions[1].class, "title");
        assert_eq!(regions[1].read_order, 1);
    }

    #[test]
    fn decode_v4_filters_low_scores_and_bad_queries() {
        let labels: Vec<String> = vec!["text".to_string()];
        let quads = vec![
            0.0, 0.4, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, //
            0.0, 0.9, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0,
        ];
        let query_indices = vec![0i64, 7i64];
        let relative = vec![0.0f32; 4];
        let successor = vec![0.0f32; 4];
        let regions = decode_v4(
            &quads,
            &query_indices,
            2,
            &relative,
            &successor,
            2,
            &labels,
            72.0,
            0.5,
        );
        assert!(regions.is_empty(), "low score and out-of-range query drop out");
    }

    #[test]
    fn warp_params_decode_in_order() {
        let warp = decode_warp(&[-6.9, 1.0, -1.96, 0.00098, 0.0087]).unwrap();
        assert!((warp.roll_deg + 6.9).abs() < 1e-5);
        assert_eq!(warp.quadrant_confidence, 1.0);
        assert!((warp.shear_deg + 1.96).abs() < 1e-5);
    }
}
