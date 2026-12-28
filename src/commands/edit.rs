//! Mutating commands: pages, annotate, redact, metadata, sign, overlay and write.

use std::io::Write as _;
use std::process::ExitCode;

use crate::*;

pub(crate) fn overlay_pdf(input: &str, output: &str, args: &[String]) -> ExitCode {
    let text = match flag_value(args, "--text") {
        Some(text) => text,
        None => {
            eprintln!("torcular overlay: missing --text");
            return ExitCode::from(2);
        }
    };
    let page = flag_value(args, "--page")
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let x = flag_value(args, "--x")
        .and_then(|value| value.parse().ok())
        .unwrap_or(72.0);
    let y = flag_value(args, "--y")
        .and_then(|value| value.parse().ok())
        .unwrap_or(720.0);
    let size = flag_value(args, "--size")
        .and_then(|value| value.parse().ok())
        .unwrap_or(12.0);
    let document = match torcular_engine::Document::open_path_with(input, &engine_options(args)) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular overlay: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    let font_data = match flag_value(args, "--font") {
        Some(font_path) => match std::fs::read(font_path) {
            Ok(font_data) => Some(font_data),
            Err(err) => {
                eprintln!("torcular overlay: {font_path}: {err}");
                return ExitCode::from(1);
            }
        },
        None => None,
    };
    let request = torcular_engine::OverlayRequest {
        page,
        x,
        y,
        size,
        text: text.to_string(),
        font_data,
    };
    let written = match document.overlay_text(&request) {
        Ok(written) => written,
        Err(err) => {
            eprintln!("torcular overlay: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    if let Err(err) = std::fs::write(output, &written) {
        eprintln!("torcular overlay: {output}: {err}");
        return ExitCode::from(1);
    }
    println!(
        "wrote {output} ({} bytes, text overlay on page {page})",
        written.len()
    );
    ExitCode::SUCCESS
}

pub(crate) fn write_pdf(
    input: &str,
    output: &str,
    full: bool,
    xfa_pages: bool,
    keep_xfa: bool,
    args: &[String],
) -> ExitCode {
    let document = match torcular_engine::Document::open_path_with(input, &engine_options(args)) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("torcular write: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    let search = font_search(args);
    let request = torcular_engine::WriteRequest {
        full,
        xfa_pages,
        keep_xfa,
        wrap_fixed: wrap_fixed_default(args),
    };
    let report = match document.write_document(&request, &search) {
        Ok(report) => report,
        Err(err) => {
            eprintln!("torcular write: {input}: {err}");
            return ExitCode::from(1);
        }
    };
    for warning in &report.warnings {
        eprintln!("warning: {warning}");
    }
    if let Err(err) = std::fs::write(output, &report.bytes) {
        eprintln!("torcular write: {output}: {err}");
        return ExitCode::from(1);
    }
    match report.xfa_page_total {
        Some(pages) => println!(
            "wrote {output} ({} bytes, {} XFA pages{})",
            report.bytes.len(),
            pages,
            if report.flattened { ", flattened" } else { "" }
        ),
        None => println!(
            "wrote {output} ({} bytes, {})",
            report.bytes.len(),
            if report.full { "Full" } else { "Incremental" }
        ),
    }
    ExitCode::SUCCESS
}

pub(crate) fn verify_output(path: &str, placements: &[serde_json::Value]) -> Result<(), String> {
    let document = torcular_engine::Document::open_path_with(path, &engine_options(&[]))
        .map_err(|error| error.to_string())?;
    let fonts = torcular_content::substitute::FontSearch::default();
    let mut font_cache = torcular_content::FontCache::new();
    let mut page_text = std::collections::BTreeMap::new();
    for page in document.pages() {
        let (layout, _diagnostics) = match document.text_page_layout_with_diagnostics(
            page.index,
            true,
            true,
            false,
            &fonts,
            &mut font_cache,
        ) {
            Ok(result) => result,
            Err(_) => continue,
        };
        let text = layout
            .blocks
            .iter()
            .flat_map(|block| block.lines.iter())
            .map(|line| line_text(&layout, line))
            .collect::<Vec<_>>()
            .join(" ");
        page_text.insert(page.index, text.split_whitespace().collect::<String>());
    }
    for placement in placements {
        let Some(page) = placement["page"].as_u64().map(|page| page as u32) else {
            continue;
        };
        let Some(target) = placement["target"]
            .as_str()
            .filter(|text| !text.trim().is_empty())
        else {
            continue;
        };
        let wanted = target.split_whitespace().collect::<String>();
        if wanted.is_empty() {
            continue;
        }
        let found = page_text
            .get(&page)
            .is_some_and(|text| text.contains(&wanted));
        if !found {
            return Err(format!(
                "page {page}: translated text {target:?} was not extracted from the output"
            ));
        }
    }
    Ok(())
}

#[cfg(feature = "edit")]
pub(crate) fn pages_usage() -> ExitCode {
    eprintln!("usage: torcular pages <in> --extract|--remove SPEC --out OUT.pdf");
    eprintln!("       torcular pages <in> --rotate DEG --pages SPEC --out OUT.pdf");
    eprintln!("       torcular pages <in> --move SPEC --to N --out OUT.pdf");
    eprintln!("       torcular pages --merge a.pdf b.pdf [c.pdf ...] --out OUT.pdf");
    ExitCode::from(2)
}

#[cfg(feature = "edit")]
pub(crate) fn pages_write(output: &str, bytes: Vec<u8>) -> ExitCode {
    match std::fs::write(output, bytes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("torcular pages: {output}: {error}");
            ExitCode::from(1)
        }
    }
}

#[cfg(feature = "edit")]
pub(crate) fn pages_command(args: &[String]) -> ExitCode {
    let extract = flag_value(args, "--extract");
    let remove = flag_value(args, "--remove");
    let rotate = flag_value(args, "--rotate");
    let move_from = flag_value(args, "--move");
    let merge_at = args.iter().position(|arg| arg == "--merge");
    let operations = [
        extract.is_some(),
        remove.is_some(),
        rotate.is_some(),
        move_from.is_some(),
        merge_at.is_some(),
    ]
    .into_iter()
    .filter(|present| *present)
    .count();
    if operations != 1 {
        eprintln!("torcular pages: exactly one of --extract, --remove, --rotate, --move or --merge is required");
        return pages_usage();
    }
    let Some(output) = flag_value(args, "--out") else {
        eprintln!("torcular pages: --out PDF is required");
        return pages_usage();
    };
    let incremental = args.iter().any(|arg| arg == "--incremental");

    if let Some(position) = merge_at {
        if incremental {
            eprintln!("torcular pages: --incremental is not supported with --merge");
            return ExitCode::from(2);
        }
        let mut paths = Vec::new();
        let mut index = position + 1;
        while index < args.len() && !args[index].starts_with('-') {
            paths.push(args[index].as_str());
            index += 1;
        }
        if paths.is_empty() {
            eprintln!("torcular pages: --merge needs at least one input file");
            return pages_usage();
        }
        let mut documents = Vec::with_capacity(paths.len());
        for path in paths {
            match torcular_engine::Document::open_path_with(path, &engine_options(args)) {
                Ok(document) => documents.push(document),
                Err(error) => {
                    eprintln!("torcular pages: {path}: {error}");
                    return ExitCode::from(1);
                }
            }
        }
        return match torcular_engine::Document::merge(&documents) {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    let Some(input) = args
        .get(1)
        .map(String::as_str)
        .filter(|arg| !arg.starts_with('-'))
    else {
        eprintln!("torcular pages: missing input file");
        return pages_usage();
    };

    if let Some(spec) = extract {
        if incremental {
            eprintln!("torcular pages: --incremental is not supported with --extract");
            return ExitCode::from(2);
        }
        let indices = match parse_page_indices(spec) {
            Ok(indices) => indices,
            Err(message) => {
                eprintln!("torcular pages: --extract: {message}");
                return ExitCode::from(2);
            }
        };
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        return match document.extract_pages(&indices) {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(spec) = remove {
        let indices = match parse_page_indices(spec) {
            Ok(indices) => indices,
            Err(message) => {
                eprintln!("torcular pages: --remove: {message}");
                return ExitCode::from(2);
            }
        };
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        let written = document.remove_pages(&indices, save_mode(incremental));
        return match written {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(value) = rotate {
        let degrees = match value.parse::<i32>() {
            Ok(degrees) => degrees,
            Err(_) => {
                eprintln!("torcular pages: --rotate: invalid rotation {value:?}");
                return ExitCode::from(2);
            }
        };
        let Some(spec) = flag_value(args, "--pages") else {
            eprintln!("torcular pages: --rotate needs --pages SPEC");
            return pages_usage();
        };
        let indices = match parse_page_indices(spec) {
            Ok(indices) => indices,
            Err(message) => {
                eprintln!("torcular pages: --pages: {message}");
                return ExitCode::from(2);
            }
        };
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        let written = document.rotate_pages(&indices, degrees, save_mode(incremental));
        return match written {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    if let Some(spec) = move_from {
        let Some(to) = flag_value(args, "--to") else {
            eprintln!("torcular pages: --move needs --to N");
            return pages_usage();
        };
        let to_index = match to.parse::<u32>() {
            Ok(index) => index,
            Err(_) => {
                eprintln!("torcular pages: --to: invalid page {to:?}");
                return ExitCode::from(2);
            }
        };
        let indices = match parse_page_indices(spec) {
            Ok(indices) => indices,
            Err(message) => {
                eprintln!("torcular pages: --move: {message}");
                return ExitCode::from(2);
            }
        };
        let document = match torcular_engine::Document::open_path_with(input, &engine_options(args))
        {
            Ok(document) => document,
            Err(error) => {
                eprintln!("torcular pages: {input}: {error}");
                return ExitCode::from(1);
            }
        };
        let written = document.move_pages(&indices, to_index, save_mode(incremental));
        return match written {
            Ok(bytes) => pages_write(output, bytes),
            Err(error) => {
                eprintln!("torcular pages: {error}");
                ExitCode::from(1)
            }
        };
    }

    pages_usage()
}

#[cfg(feature = "edit")]
pub(crate) fn sign_pdf(path: &str, args: &[String]) -> ExitCode {
    let Some(key_path) = flag_value(args, "--sign") else {
        eprintln!("torcular signatures: --sign KEY.pem is required");
        return ExitCode::from(2);
    };
    let Some(output_path) = flag_value(args, "--out") else {
        eprintln!("torcular signatures: --out PDF is required when signing");
        return ExitCode::from(2);
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular signatures: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let key_pem = match std::fs::read_to_string(key_path) {
        Ok(pem) => pem,
        Err(error) => {
            eprintln!("torcular signatures: {key_path}: {error}");
            return ExitCode::from(2);
        }
    };
    let cert_pem = match flag_value(args, "--cert") {
        Some(cert_path) => match std::fs::read_to_string(cert_path) {
            Ok(pem) => Some(pem),
            Err(error) => {
                eprintln!("torcular signatures: {cert_path}: {error}");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let request = torcular_engine::SignRequest {
        key_pkcs8_pem: key_pem,
        cert_pem,
        reason: flag_value(args, "--reason").map(str::to_string),
        location: flag_value(args, "--location").map(str::to_string),
        contact: None,
        field: flag_value(args, "--field").map(str::to_string),
        rect: None,
        name: None,
    };
    let document = match torcular_engine::Document::open_with(bytes, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular signatures: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let signed = match document.sign(&request) {
        Ok(signed) => signed,
        Err(error) => {
            eprintln!("torcular signatures: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = std::fs::write(output_path, &signed) {
        eprintln!("torcular signatures: {output_path}: {error}");
        return ExitCode::from(2);
    }
    let signed_document = match torcular_engine::Document::open(signed.clone()) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular signatures: {output_path}: {error}");
            return ExitCode::from(2);
        }
    };
    let signatures = match signed_document.signatures() {
        Ok(signatures) => signatures,
        Err(error) => {
            eprintln!("torcular signatures: {output_path}: {error}");
            return ExitCode::from(2);
        }
    };
    for signature in &signatures {
        if !signature.signed {
            continue;
        }
        let contents = signature.contents.len();
        let verification = signature.verify(&signed);
        println!("field: {}", signature.name);
        println!("byte_range: {:?}", signature.byte_range);
        println!("cms_length: {contents}");
        println!("verified: {}", verification.verified);
    }
    ExitCode::SUCCESS
}

#[cfg(feature = "edit")]
pub(crate) fn show_annotate(path: &str, args: &[String]) -> ExitCode {
    let Some(spec_path) = flag_value(args, "--json") else {
        eprintln!("torcular annotate: --json SPEC is required");
        return ExitCode::from(2);
    };
    let Some(output) = flag_value(args, "--out") else {
        eprintln!("torcular annotate: --out PDF is required");
        return ExitCode::from(2);
    };
    let spec_text = match std::fs::read_to_string(spec_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("torcular annotate: {spec_path}: {error}");
            return ExitCode::from(1);
        }
    };
    let spec: serde_json::Value = match serde_json::from_str(&spec_text) {
        Ok(spec) => spec,
        Err(error) => {
            eprintln!("torcular annotate: {spec_path}: {error}");
            return ExitCode::from(1);
        }
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular annotate: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let document = match torcular_engine::Document::open_with(bytes, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular annotate: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let incremental = args.iter().any(|arg| arg == "--incremental");
    let written = document.annotate_spec(&spec, incremental);
    match written {
        Ok(bytes) => match std::fs::write(output, bytes) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("torcular annotate: {output}: {error}");
                ExitCode::from(1)
            }
        },
        Err(error) => {
            eprintln!("torcular annotate: {error}");
            ExitCode::from(1)
        }
    }
}

#[cfg(feature = "edit")]
pub(crate) fn redact_command(args: &[String]) -> ExitCode {
    let Some(path) = args.get(1) else {
        eprintln!(
            "usage: torcular redact <in> --out OUT.pdf [--annotations] \
             [--region PAGE:LEFT,BOTTOM,RIGHT,TOP ...] [--fill R,G,B] [--json]"
        );
        return ExitCode::from(2);
    };
    let Some(output_path) = flag_value(args, "--out") else {
        eprintln!("torcular redact: --out PDF is required");
        return ExitCode::from(2);
    };
    let from_annotations = args.iter().any(|arg| arg == "--annotations");
    let region_specs = flag_values(args, "--region");
    if !from_annotations && region_specs.is_empty() {
        eprintln!("torcular redact: pass --annotations or at least one --region");
        return ExitCode::from(2);
    }

    let mut plan = torcular_write::redact::RedactionPlan {
        from_annotations,
        ..torcular_write::redact::RedactionPlan::default()
    };
    if let Some(fill) = flag_value(args, "--fill") {
        let parts: Vec<&str> = fill.split(',').collect();
        if parts.len() != 3 {
            eprintln!("torcular redact: --fill expects R,G,B");
            return ExitCode::from(2);
        }
        let mut rgb = [0.0f64; 3];
        for (index, part) in parts.iter().enumerate() {
            match part.trim().parse::<f64>() {
                Ok(value) => rgb[index] = value,
                Err(_) => {
                    eprintln!("torcular redact: bad --fill component {part:?}");
                    return ExitCode::from(2);
                }
            }
        }
        plan.fill = rgb;
    }
    for spec in region_specs {
        match parse_redaction_region(spec) {
            Some(region) => plan.regions.push(region),
            None => {
                eprintln!(
                    "torcular redact: bad --region {spec:?} (want PAGE:LEFT,BOTTOM,RIGHT,TOP)"
                );
                return ExitCode::from(2);
            }
        }
    }

    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("torcular redact: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let document = match torcular_engine::Document::open(bytes) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular redact: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let (output, report) = match document.redact(&plan) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("torcular redact: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = std::fs::write(output_path, &output) {
        eprintln!("torcular redact: {output_path}: {error}");
        return ExitCode::from(2);
    }
    if args.iter().any(|arg| arg == "--json") {
        let record = serde_json::json!({
            "pages_touched": report.pages_touched,
            "operations_removed": report.operations_removed,
            "annotations_removed": report.annotations_removed,
            "objects_removed": report.objects_removed,
            "saved_incrementally": report.saved_incrementally,
        });
        match serde_json::to_string_pretty(&record) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("torcular redact: JSON: {error}");
                return ExitCode::from(2);
            }
        }
    } else {
        println!(
            "pages: {}  operations: {}  annotations: {}  objects: {}  save: {}",
            report.pages_touched,
            report.operations_removed,
            report.annotations_removed,
            report.objects_removed,
            if report.saved_incrementally {
                "incremental"
            } else {
                "full"
            }
        );
    }
    ExitCode::SUCCESS
}

#[cfg(feature = "edit")]
pub(crate) fn parse_redaction_region(
    spec: &str,
) -> Option<torcular_write::redact::RedactionRegion> {
    let (page, box_) = spec.split_once(':')?;
    let page = page.trim().parse::<u32>().ok()?;
    let values: Vec<f64> = box_
        .split(',')
        .map(|part| part.trim().parse::<f64>().ok())
        .collect::<Option<Vec<_>>>()?;
    if values.len() != 4 {
        return None;
    }
    Some(torcular_write::redact::RedactionRegion {
        page,
        rect: [values[0], values[1], values[2], values[3]],
    })
}

pub(crate) fn metadata_command(args: &[String]) -> ExitCode {
    let Some(path) = args.get(1) else {
        eprintln!(
            "usage: torcular metadata <file> [--json]\n       \
             torcular metadata <file> --set Key=Value ... --out out.pdf\n       \
             torcular metadata <file> --set-xmp packet.xml --out out.pdf\n       \
             torcular metadata <file> --sync-xmp --out out.pdf"
        );
        return ExitCode::from(2);
    };
    let sets = flag_values(args, "--set");
    let set_xmp_path = flag_value(args, "--set-xmp");
    let sync = args.iter().any(|arg| arg == "--sync-xmp");
    let out = flag_value(args, "--out");
    let json = args.iter().any(|arg| arg == "--json");
    let writing = !sets.is_empty() || set_xmp_path.is_some() || sync;

    let document = match torcular_engine::Document::open_path_with(path, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular metadata: {path}: {error}");
            return ExitCode::from(2);
        }
    };

    if !writing {
        let metadata = match document.metadata() {
            Ok(metadata) => metadata,
            Err(error) => {
                eprintln!("torcular metadata: {path}: {error}");
                return ExitCode::from(2);
            }
        };
        let xmp = match document.xmp_packet() {
            Ok(xmp) => xmp,
            Err(error) => {
                eprintln!("torcular metadata: {path}: {error}");
                return ExitCode::from(2);
            }
        };
        if json {
            let record = serde_json::json!({
                "title": metadata.title,
                "author": metadata.author,
                "subject": metadata.subject,
                "keywords": metadata.keywords,
                "creator": metadata.creator,
                "producer": metadata.producer,
                "creation_date": metadata.creation_date,
                "modification_date": metadata.modification_date,
                "custom": metadata.custom,
                "xmp": xmp,
            });
            match serde_json::to_string_pretty(&record) {
                Ok(text) => println!("{text}"),
                Err(error) => {
                    eprintln!("torcular metadata: JSON: {error}");
                    return ExitCode::from(2);
                }
            }
        } else {
            let mut lines: Vec<String> = Vec::new();
            let fields = [
                ("title", &metadata.title),
                ("author", &metadata.author),
                ("subject", &metadata.subject),
                ("keywords", &metadata.keywords),
                ("creator", &metadata.creator),
                ("producer", &metadata.producer),
                ("creation_date", &metadata.creation_date),
                ("modification_date", &metadata.modification_date),
            ];
            for (name, value) in fields {
                if let Some(value) = value {
                    lines.push(format!("{name}: {value}"));
                }
            }
            for (name, value) in &metadata.custom {
                lines.push(format!("custom:{name}: {value}"));
            }
            if let Some(packet) = &xmp {
                lines.push(format!("xmp: {} bytes", packet.len()));
            }
            for line in lines {
                println!("{line}");
            }
        }
        return ExitCode::SUCCESS;
    }

    #[cfg(not(feature = "edit"))]
    {
        let _ = (&sets, &set_xmp_path, sync, out);
        eprintln!(
            "torcular metadata: writing metadata requires the `edit` feature; built without `edit` feature; rebuild with --features edit"
        );
        ExitCode::from(2)
    }
    #[cfg(feature = "edit")]
    {
        let Some(out) = out else {
            eprintln!("torcular metadata: --out PDF is required when writing");
            return ExitCode::from(2);
        };
        let mut edits = torcular_write::metadata::InfoEdits::default();
        for spec in &sets {
            let Some((key, value)) = spec.split_once('=') else {
                eprintln!("torcular metadata: --set expects Key=Value, got {spec:?}");
                return ExitCode::from(2);
            };
            match key {
                "Title" => edits.title = Some(value.to_string()),
                "Author" => edits.author = Some(value.to_string()),
                "Subject" => edits.subject = Some(value.to_string()),
                "Keywords" => edits.keywords = Some(value.to_string()),
                "Creator" => edits.creator = Some(value.to_string()),
                "Producer" => edits.producer = Some(value.to_string()),
                "CreationDate" => edits.creation_date = Some(value.to_string()),
                "ModDate" | "ModificationDate" => edits.modification_date = Some(value.to_string()),
                _ => {
                    edits.custom.insert(key.to_string(), value.to_string());
                }
            }
        }
        let xmp_text = match set_xmp_path {
            Some(packet_path) => match std::fs::read_to_string(packet_path) {
                Ok(text) => Some(text),
                Err(error) => {
                    eprintln!("torcular metadata: {packet_path}: {error}");
                    return ExitCode::from(2);
                }
            },
            None => None,
        };
        let written = document.apply_metadata(&torcular_engine::MetadataEdit {
            info: &edits,
            xmp: xmp_text.as_deref(),
            sync_xmp: sync,
        });
        match written {
            Ok(bytes) => match std::fs::write(out, bytes) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("torcular metadata: {out}: {error}");
                    ExitCode::from(2)
                }
            },
            Err(error) => {
                eprintln!("torcular metadata: {error}");
                ExitCode::from(2)
            }
        }
    }
}
