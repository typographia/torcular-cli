//! Labels for the layout detector.
//!
//! We deliberately avoid a YAML dependency: PaddleOCR's `inference.yml`
//! carries a top-level `name:` plus a flat `label_list:` block, and that is
//! the whole surface we need.  Both block lists and simple inline lists are
//! accepted; trailing `# comments` are stripped.

use std::fmt;

/// The PP-DocLayoutV4 class list.  Source: PaddleOCR-VL-1.8,
/// `PaddlePaddle/PP-DocLayoutV4` Hugging Face revision
/// `d77d29861881a39d6ca2585a586c34d8e0caffb1` (2026-12-03), `inference.yml`
/// `label_list`.  V3 used the same 25 names; V4 keeps them and changes the
/// geometry/reading-order heads instead of the taxonomy.
const V4_LABELS: [&str; 25] = [
    "abstract",
    "algorithm",
    "aside_text",
    "chart",
    "content",
    "display_formula",
    "doc_title",
    "figure_title",
    "footer",
    "footer_image",
    "footnote",
    "formula_number",
    "header",
    "header_image",
    "image",
    "inline_formula",
    "number",
    "paragraph_title",
    "reference",
    "reference_content",
    "seal",
    "table",
    "text",
    "vertical_text",
    "vision_footnote",
];

pub fn default_labels() -> Vec<String> {
    V4_LABELS.iter().map(|label| (*label).to_string()).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LabelSet {
    pub name: Option<String>,
    pub labels: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LabelError {
    InvalidInlineList(usize),
    UnbalancedQuote(usize),
}

impl fmt::Display for LabelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInlineList(line) => {
                write!(f, "line {line}: label_list inline list needs [ ... ]")
            }
            Self::UnbalancedQuote(line) => write!(f, "line {line}: unbalanced quote"),
        }
    }
}

impl std::error::Error for LabelError {}

/// Parses the small YAML subset used by PaddleOCR's label config.
pub fn parse_yaml(text: &str) -> Result<LabelSet, LabelError> {
    let mut set = LabelSet::default();
    let mut in_list = false;
    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = strip_comment(raw, line_number)?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if in_list {
            if let Some(item) = trimmed.strip_prefix('-') {
                let label = unquote(item.trim());
                if !label.is_empty() {
                    set.labels.push(label);
                }
                continue;
            }
            // A non-list line ends the block; fall through so it is parsed as
            // a top-level key (e.g. PaddleOCR's `Hpi:`).
            in_list = false;
        }

        if let Some(value) = trimmed.strip_prefix("name:") {
            let value = unquote(value.trim());
            if !value.is_empty() {
                set.name = Some(value);
            }
        } else if let Some(value) = trimmed.strip_prefix("label_list:") {
            let value = value.trim();
            if value.is_empty() {
                in_list = true;
            } else if value.starts_with('[') {
                let inner = value
                    .strip_prefix('[')
                    .and_then(|value| value.strip_suffix(']'))
                    .ok_or(LabelError::InvalidInlineList(line_number))?;
                for item in inner.split(',') {
                    let label = unquote(item.trim());
                    if !label.is_empty() {
                        set.labels.push(label);
                    }
                }
            } else {
                // A single bare value is still a valid one-entry list.
                let label = unquote(value);
                if !label.is_empty() {
                    set.labels.push(label);
                }
            }
        }
    }
    Ok(set)
}

fn strip_comment(line: &str, line_number: usize) -> Result<String, LabelError> {
    let mut single = false;
    let mut double = false;
    let mut previous = '\0';
    for (index, character) in line.char_indices() {
        match character {
            '\'' if !double => single = !single,
            '"' if !single => double = !double,
            '#' if !single && !double && (previous == '\0' || previous.is_whitespace()) => {
                return Ok(line[..index].trim_end().to_string());
            }
            _ => {}
        }
        previous = character;
    }
    if single || double {
        return Err(LabelError::UnbalancedQuote(line_number));
    }
    Ok(line.to_string())
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    let bytes = value.as_bytes();
    if bytes.len() >= 2 {
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return value[1..value.len() - 1].to_string();
        }
    }
    value.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_name_list_and_trailing_comments() {
        let yaml = "\
Global:
  model_name: PP-DocLayoutV4
name: PP-DocLayoutV4  # released with PaddleOCR-VL-1.8
label_list:
  - abstract
  - text    # body text
  - 'table'
";
        let set = parse_yaml(yaml).unwrap();
        assert_eq!(set.name.as_deref(), Some("PP-DocLayoutV4"));
        assert_eq!(set.labels, vec!["abstract", "text", "table"]);
    }

    #[test]
    fn parses_without_label_list() {
        let set = parse_yaml("name: PP-DocLayoutV4\nHpi:\n  backend: cpu\n").unwrap();
        assert_eq!(set.name.as_deref(), Some("PP-DocLayoutV4"));
        assert!(set.labels.is_empty());
    }

    #[test]
    fn parses_inline_label_list() {
        let set = parse_yaml("label_list: [text, image, table]\n").unwrap();
        assert_eq!(set.labels, vec!["text", "image", "table"]);
    }

    #[test]
    fn default_is_the_pp_doclayoutv4_taxonomy() {
        let labels = default_labels();
        assert_eq!(labels.len(), 25);
        assert_eq!(labels[0], "abstract");
        assert_eq!(labels[24], "vision_footnote");
    }
}
