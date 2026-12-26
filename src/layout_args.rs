//! Argument parsing for `torcular layout detect` (and its `layout-head`
//! alias).  Kept independent of the ONNX runtime so the parser can be tested
//! in a default build.

use std::fmt;
use std::path::Path;

/// Execution providers accepted by `--ep`.  `Vulkan` is parsed so users get a
/// clear CPU-fallback warning instead of an "unknown value" error; the
/// standard ONNX Runtime distribution does not ship a Vulkan EP.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ep {
    Cpu,
    DirectMl,
    Cuda,
    OpenVino,
    XnnPack,
    Vulkan,
}

impl Ep {
    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "cpu" => Some(Self::Cpu),
            "directml" | "dml" => Some(Self::DirectMl),
            "cuda" => Some(Self::Cuda),
            "openvino" => Some(Self::OpenVino),
            "xnnpack" => Some(Self::XnnPack),
            "vulkan" => Some(Self::Vulkan),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawFormat {
    Svg,
    Png,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawTarget {
    pub path: String,
    pub format: DrawFormat,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DetectArgs {
    pub file: String,
    /// Single-page mode only; defaults to 1.
    pub page: u32,
    /// `--pages` switches the JSON output to the multi-page document and
    /// selects the pages to run.
    pub pages: Option<Vec<u32>>,
    pub model: Option<String>,
    pub labels: Option<String>,
    pub dpi: f32,
    pub score: f32,
    pub ep: Ep,
    pub dylib: Option<String>,
    pub threads: Option<usize>,
    pub out: Option<String>,
    /// Optional portable `LayoutAnalysis` JSON for `translate --analysis`.
    pub analysis_out: Option<String>,
    pub draw: Option<DrawTarget>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArgError {
    MissingFile,
    InvalidPage(String),
    MissingFlagValue(String),
    InvalidValue { flag: &'static str, value: String },
    UnknownEp(String),
    UnsupportedDrawExtension(String),
    InvalidPages(String),
}

impl fmt::Display for ArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingFile => f.write_str("missing input file"),
            Self::InvalidPage(value) => write!(f, "bad page {value:?}"),
            Self::MissingFlagValue(flag) => write!(f, "{flag} needs a value"),
            Self::InvalidValue { flag, value } => write!(f, "bad value {value:?} for {flag}"),
            Self::UnknownEp(value) => write!(
                f,
                "unknown --ep {value:?} (expected cpu, directml, cuda, openvino, xnnpack or vulkan)"
            ),
            Self::UnsupportedDrawExtension(value) => {
                write!(f, "--draw {value:?} must end in .svg or .png")
            }
            Self::InvalidPages(message) => write!(f, "--pages: {message}"),
        }
    }
}

impl std::error::Error for ArgError {}

fn flag<'a>(args: &'a [String], name: &str) -> Result<Option<&'a str>, ArgError> {
    match args.iter().position(|arg| arg == name) {
        Some(index) => args
            .get(index + 1)
            .map(String::as_str)
            .ok_or_else(|| ArgError::MissingFlagValue(name.to_string()))
            .map(Some),
        None => Ok(None),
    }
}

/// Parses one CLI invocation, with `args` starting at the file path (the
/// command words `layout detect` / `layout-head` are already removed).
pub fn parse(args: &[String]) -> Result<DetectArgs, ArgError> {
    let file = args.first().cloned().ok_or(ArgError::MissingFile)?;
    let page = match args.get(1).filter(|value| !value.starts_with('-')) {
        Some(value) => value
            .parse::<u32>()
            .ok()
            .filter(|page| *page > 0)
            .ok_or_else(|| ArgError::InvalidPage(value.clone()))?,
        None => 1,
    };

    let model = flag(args, "--model")?.map(str::to_string);
    let labels = flag(args, "--labels")?.map(str::to_string);
    let dylib = flag(args, "--dylib")?.map(str::to_string);
    let out = flag(args, "--out")?.map(str::to_string);
    let analysis_out = flag(args, "--analysis-out")?.map(str::to_string);

    let dpi = match flag(args, "--dpi")? {
        Some(value) => value
            .parse::<f32>()
            .ok()
            .filter(|dpi| *dpi > 0.0)
            .ok_or_else(|| ArgError::InvalidValue {
                flag: "--dpi",
                value: value.to_string(),
            })?,
        None => 150.0,
    };
    let score = match flag(args, "--score")? {
        Some(value) => value
            .parse::<f32>()
            .ok()
            .filter(|score| (0.0..=1.0).contains(score))
            .ok_or_else(|| ArgError::InvalidValue {
                flag: "--score",
                value: value.to_string(),
            })?,
        None => 0.5,
    };
    let threads = match flag(args, "--threads")? {
        Some(value) => Some(
            value
                .parse::<usize>()
                .ok()
                .filter(|threads| *threads > 0)
                .ok_or_else(|| ArgError::InvalidValue {
                    flag: "--threads",
                    value: value.to_string(),
                })?,
        ),
        None => None,
    };

    let ep = match flag(args, "--ep")? {
        Some(value) => Ep::parse(value).ok_or_else(|| ArgError::UnknownEp(value.to_string()))?,
        None => Ep::Cpu,
    };

    let draw = match flag(args, "--draw")? {
        Some(path) => Some(parse_draw(path)?),
        None => None,
    };

    let pages = match flag(args, "--pages")? {
        Some(value) => Some(parse_pages(value)?),
        None => None,
    };

    Ok(DetectArgs {
        file,
        page,
        pages,
        model,
        labels,
        dpi,
        score,
        ep,
        dylib,
        threads,
        out,
        analysis_out,
        draw,
    })
}

fn parse_draw(path: &str) -> Result<DrawTarget, ArgError> {
    let extension = Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let format = match extension.as_str() {
        "svg" => DrawFormat::Svg,
        "png" => DrawFormat::Png,
        _ => return Err(ArgError::UnsupportedDrawExtension(path.to_string())),
    };
    Ok(DrawTarget {
        path: path.to_string(),
        format,
    })
}

/// Expands `N`, `N-M`, and comma-separated combinations, keeping first-seen
/// order and dropping duplicates.
fn parse_pages(value: &str) -> Result<Vec<u32>, ArgError> {
    let mut pages = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for part in value.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err(ArgError::InvalidPages("empty range".to_string()));
        }
        let (start, end) = match part.split_once('-') {
            Some((start, end)) => {
                let start = start
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| ArgError::InvalidPages(format!("invalid page {start:?}")))?;
                let end = end
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| ArgError::InvalidPages(format!("invalid page {end:?}")))?;
                (start, end)
            }
            None => {
                let page = part
                    .parse::<u32>()
                    .map_err(|_| ArgError::InvalidPages(format!("invalid page {part:?}")))?;
                (page, page)
            }
        };
        if start == 0 || end < start {
            return Err(ArgError::InvalidPages(format!("invalid range {part:?}")));
        }
        for page in start..=end {
            if seen.insert(page) {
                pages.push(page);
            }
        }
    }
    if pages.is_empty() {
        return Err(ArgError::InvalidPages("empty range".to_string()));
    }
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn unknown_ep_is_an_argument_error() {
        let error = parse(&args(&[
            "in.pdf", "1", "--model", "m.onnx", "--ep", "metal",
        ]))
        .unwrap_err();
        assert_eq!(error, ArgError::UnknownEp("metal".to_string()));
    }

    #[test]
    fn unknown_draw_extension_is_an_argument_error() {
        let error = parse(&args(&[
            "in.pdf", "1", "--model", "m.onnx", "--draw", "out.jpg",
        ]))
        .unwrap_err();
        assert_eq!(
            error,
            ArgError::UnsupportedDrawExtension("out.jpg".to_string())
        );
    }

    #[test]
    fn defaults_are_cpu_150_dpi_and_page_one() {
        let parsed = parse(&args(&["in.pdf", "--model", "m.onnx"])).unwrap();
        assert_eq!(parsed.page, 1);
        assert_eq!(parsed.dpi, 150.0);
        assert_eq!(parsed.score, 0.5);
        assert_eq!(parsed.ep, Ep::Cpu);
        assert!(parsed.pages.is_none());
        assert!(parsed.analysis_out.is_none());
    }

    #[test]
    fn analysis_out_is_parsed() {
        let parsed = parse(&args(&[
            "in.pdf",
            "2",
            "--model",
            "m.onnx",
            "--analysis-out",
            "analysis.json",
        ]))
        .unwrap();
        assert_eq!(parsed.page, 2);
        assert_eq!(parsed.analysis_out.as_deref(), Some("analysis.json"));
    }

    #[test]
    fn pages_are_expanded_in_first_seen_order() {
        let parsed = parse(&args(&[
            "in.pdf", "--model", "m.onnx", "--pages", "3,1-2,3",
        ]))
        .unwrap();
        assert_eq!(parsed.pages, Some(vec![3, 1, 2]));
    }
}
