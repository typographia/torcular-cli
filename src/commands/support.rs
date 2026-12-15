//! Shared argument parsing, page-range parsing, JSON/colour helpers and open/save options.

use std::io::Write as _;
use std::process::ExitCode;

use crate::*;

pub(crate) fn password(args: &[String]) -> Option<&str> {
    flag_value(args, "--password")
}


pub(crate) fn open_document(
    file: &torcular_syntax::PdfFile,
    args: &[String],
) -> Result<torcular_syntax::Document, String> {
    file.document_with_password(password(args))
        .map_err(|error| error.to_string())
}


/// The facade's open options, so a command that writes through `torcular-engine`
/// still honours `--password`.
pub(crate) fn engine_options(args: &[String]) -> torcular_engine::OpenOptions {
    torcular_engine::OpenOptions {
        password: password(args).map(str::to_owned),
    }
}


/// `Full` unless the caller asked for `--incremental`.
pub(crate) fn save_mode(incremental: bool) -> torcular_engine::SaveMode {
    if incremental {
        torcular_engine::SaveMode::Incremental
    } else {
        torcular_engine::SaveMode::Full
    }
}


/// Resolves one page through the on-demand reader.  Returns the page plus a
/// document containing the shell and that page's transitive object closure.
pub(crate) fn lazy_page(
    path: &str,
    page_number: u32,
    password: Option<&str>,
) -> Option<(torcular_syntax::Document, torcular_content::PageInfo, usize)> {
    let mut lazy = torcular_syntax::LazyDocument::open_file_with_password(path, password).ok()?;
    let info = torcular_content::document_info(lazy.shell()).ok()?;
    let page = info
        .pages
        .iter()
        .find(|page| page.index == page_number)?
        .clone();
    let document = lazy.page_document(page.object_id).ok()?;
    Some((document, page, info.pages.len()))
}


pub(crate) fn ensure_editable(file: &torcular_syntax::PdfFile) -> Result<(), String> {
    if file.was_encrypted().map_err(|error| error.to_string())? {
        return Err("encrypted PDFs are read-only in this build; decrypt them first".to_string());
    }
    Ok(())
}


/// `--eager` (or `TORCULAR_EAGER=1`) forces the whole-file loader for
/// commands that otherwise use the on-demand reader.  Useful when CPU time
/// matters more than peak memory on a form-heavy single page.
pub(crate) fn force_eager(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--eager") || std::env::var_os("TORCULAR_EAGER").is_some()
}


pub(crate) fn sanitize_image_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "image".to_string()
    } else {
        cleaned
    }
}


/// Like [run_page_or_xfa], with control over the pageArea's own draw/field
/// children.  The layout/text commands pass `true`; the renderer passes it
/// only for a virtual XFA page N>1, so page 1 keeps its existing output.
#[allow(clippy::too_many_arguments)]
/// Writes a dump to stdout, ignoring a closed pipe: piping the dump into head
/// is a normal debugging flow and must not panic.
pub(crate) fn write_stdout(text: &str) {
        let mut stdout = std::io::stdout();
    let _ = stdout.write_all(text.as_bytes());
    let _ = stdout.flush();
}


pub(crate) fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter()
        .position(|arg| arg == flag)
        .and_then(|index| args.get(index + 1))
        .map(String::as_str)
}


/// /F bit policy for annotation painting.  The default follows ISO 32000-1
/// 12.5.3; `all` reproduces pdfium's and pdf.js's bitmap output, `print`
/// paints NoView annotations but still hides Invisible/Hidden ones.
pub(crate) fn annotation_visibility(
    args: &[String],
) -> Result<torcular_content::AnnotationVisibility, String> {
    match flag_value(args, "--annotations").unwrap_or("screen") {
        "screen" => Ok(torcular_content::AnnotationVisibility::Screen),
        "print" => Ok(torcular_content::AnnotationVisibility::Print),
        "all" => Ok(torcular_content::AnnotationVisibility::All),
        other => Err(format!(
            "unknown --annotations mode `{other}` (expected screen, print or all)"
        )),
    }
}


pub(crate) fn flag_values<'a>(args: &'a [String], flag: &str) -> Vec<&'a str> {
    args.iter()
        .enumerate()
        .filter(|(_, arg)| *arg == flag)
        .filter_map(|(index, _)| args.get(index + 1).map(String::as_str))
        .collect()
}


/// Stream pretty JSON straight to stdout instead of materialising the whole
/// document string and printing it.
pub(crate) fn print_json_pretty<T: serde::Serialize>(value: &T) -> serde_json::Result<()> {
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    serde_json::to_writer_pretty(&mut out, value)?;
    let _ = writeln!(out);
    let _ = out.flush();
    Ok(())
}


pub(crate) fn parse_page_range(
    value: Option<&str>,
) -> Result<Option<std::collections::BTreeSet<u32>>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let mut pages = std::collections::BTreeSet::new();
    for part in value.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err("empty range".to_string());
        }
        let (start, end) = match part.split_once('-') {
            Some((start, end)) => (
                start
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| format!("invalid page {start:?}"))?,
                end.trim()
                    .parse::<u32>()
                    .map_err(|_| format!("invalid page {end:?}"))?,
            ),
            None => {
                let page = part
                    .parse::<u32>()
                    .map_err(|_| format!("invalid page {part:?}"))?;
                (page, page)
            }
        };
        if start == 0 || end < start {
            return Err(format!("invalid range {part:?}"));
        }
        for page in start..=end {
            pages.insert(page);
        }
    }
    if pages.is_empty() {
        return Err("empty range".to_string());
    }
    Ok(Some(pages))
}


/// Expands a 1-based page spec (`1-3,7`) preserving first-seen order.
pub(crate) fn parse_page_indices(value: &str) -> Result<Vec<u32>, String> {
    let mut pages = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for part in value.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err("empty range".to_string());
        }
        let (start, end) = match part.split_once('-') {
            Some((start, end)) => (
                start
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| format!("invalid page {start:?}"))?,
                end.trim()
                    .parse::<u32>()
                    .map_err(|_| format!("invalid page {end:?}"))?,
            ),
            None => {
                let page = part
                    .parse::<u32>()
                    .map_err(|_| format!("invalid page {part:?}"))?;
                (page, page)
            }
        };
        if start == 0 || end < start {
            return Err(format!("invalid range {part:?}"));
        }
        for page in start..=end {
            if seen.insert(page) {
                pages.push(page);
            }
        }
    }
    if pages.is_empty() {
        return Err("empty range".to_string());
    }
    Ok(pages)
}


pub(crate) fn json_rect(value: &serde_json::Value) -> Result<[f32; 4], String> {
    let array = value.as_array().ok_or("rect must be an array")?;
    if array.len() != 4 {
        return Err("rect must have four numbers".to_string());
    }
    let mut rect = [0.0f32; 4];
    for (slot, item) in rect.iter_mut().zip(array) {
        *slot = item.as_f64().ok_or("rect values must be numbers")? as f32;
    }
    Ok(rect)
}


pub(crate) fn json_colour(value: Option<&serde_json::Value>) -> [f32; 3] {
    let mut colour = [0.0f32; 3];
    if let Some(array) = value.and_then(|value| value.as_array()) {
        for (slot, item) in colour.iter_mut().zip(array) {
            *slot = item.as_f64().unwrap_or(0.0) as f32;
        }
    }
    colour
}


pub(crate) fn points(micro: i64) -> f64 {
    micro as f64 / 1_000_000.0
}


pub(crate) fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

