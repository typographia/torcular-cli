//! Shared argument parsing, page-range parsing, JSON/colour helpers and open/save options.

use std::io::Write as _;
use std::process::ExitCode;

use crate::*;

pub(crate) fn password(args: &[String]) -> Option<&str> {
    flag_value(args, "--password")
}

/// Password for a password-protected PKCS#12/PFX PubSec key bundle.
pub(crate) fn pubsec_key_password(args: &[String]) -> Option<String> {
    flag_value(args, "--pubsec-key-password")
        .map(str::to_owned)
        .or_else(|| std::env::var("TORCULAR_PUBSEC_KEY_PASSWORD").ok())
}

/// Password for a password-protected external PubSec recipient key bundle.
pub(crate) fn pubsec_recipient_key_password(args: &[String]) -> Option<String> {
    flag_value(args, "--pubsec-recipient-key-password")
        .map(str::to_owned)
        .or_else(|| std::env::var("TORCULAR_PUBSEC_RECIPIENT_KEY_PASSWORD").ok())
}

fn decode_hex_id(text: &str) -> Option<Vec<u8>> {
    let text = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    if text.is_empty() || text.len() % 2 != 0 {
        return None;
    }
    let mut bytes = Vec::with_capacity(text.len() / 2);
    let raw = text.as_bytes();
    let mut index = 0;
    while index < raw.len() {
        let high = (raw[index] as char).to_digit(16)?;
        let low = (raw[index + 1] as char).to_digit(16)?;
        bytes.push((high * 16 + low) as u8);
        index += 2;
    }
    Some(bytes)
}

pub(crate) fn pubsec_recipient_password(args: &[String]) -> Option<String> {
    flag_value(args, "--pubsec-recipient-password")
        .map(str::to_owned)
        .or_else(|| std::env::var("TORCULAR_PUBSEC_RECIPIENT_PASSWORD").ok())
}

/// The facade's open options, so a command that writes through `torcular-engine`
/// still honours `--password` and `--pubsec-key`.
pub(crate) fn engine_options(args: &[String]) -> torcular_engine::OpenOptions {
    let pubsec_key = flag_value(args, "--pubsec-key").and_then(|path| std::fs::read(path).ok());
    let pubsec_recipient_key =
        flag_value(args, "--pubsec-recipient-key").and_then(|path| std::fs::read(path).ok());
    let pubsec_recipient_kek =
        flag_value(args, "--pubsec-recipient-kek").and_then(|path| std::fs::read(path).ok());
    let pubsec_recipient_kek_id =
        flag_value(args, "--pubsec-recipient-kek-id").and_then(decode_hex_id);
    torcular_engine::OpenOptions {
        password: password(args).map(str::to_owned),
        pubsec_pem: None,
        pubsec_key,
        pubsec_key_password: pubsec_key_password(args),
        pubsec_recipient_key,
        pubsec_recipient_key_password: pubsec_recipient_key_password(args),
        pubsec_recipient_kek,
        pubsec_recipient_kek_id,
        pubsec_recipient_password: pubsec_recipient_password(args),
    }
}

/// `Full` unless the caller asked for `--incremental`.
#[cfg(feature = "edit")]
pub(crate) fn save_mode(incremental: bool) -> torcular_engine::SaveMode {
    if incremental {
        torcular_engine::SaveMode::Incremental
    } else {
        torcular_engine::SaveMode::Full
    }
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

pub(crate) fn points(micro: i64) -> f64 {
    micro as f64 / 1_000_000.0
}

pub(crate) fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}
