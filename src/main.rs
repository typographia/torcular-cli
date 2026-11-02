use std::process::ExitCode;

const USAGE: &str = "\
torcular — a pure-Rust PDF engine

Usage:
  torcular info <file>                 show the header, size and page count (M0)
  torcular layout dump <file> [page]    dump the layout IR as JSON (M1)
  torcular render <file> [page]         rasterise a page (M2)
  torcular write <in> <out>             write a PDF (M3)
  torcular --help

The engine is at M0: only `info` is wired.  The other commands print a
placeholder until their milestone lands.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--help" | "-h") | None => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("info") => match args.get(1) {
            Some(path) => info(path),
            None => {
                eprintln!("torcular info: missing file");
                ExitCode::from(2)
            }
        },
        Some("layout") | Some("render") | Some("write") => {
            eprintln!("torcular: this command is not implemented yet (see docs/04-roadmap.md)");
            ExitCode::from(2)
        }
        Some(other) => {
            eprintln!("torcular: unknown command `{other}`\n");
            print!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn info(path: &str) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("torcular info: {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let file = torcular_syntax::PdfFile::from_bytes(bytes);
    match file.version {
        Some(version) => {
            println!("file:    {path}");
            println!("version: PDF {}.{}", version.major, version.minor);
            println!("bytes:   {}", file.len());
            println!("pages:   not parsed yet (M0)");
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("torcular info: {path}: no %PDF- header");
            ExitCode::from(1)
        }
    }
}
