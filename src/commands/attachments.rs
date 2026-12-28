//! Attachment editing: add/replace and remove embedded files.

use std::process::ExitCode;

use crate::*;
use torcular_engine::{AttachmentEdit, Document};

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|arg| arg == flag)
}

pub(crate) fn edit_attachments(path: &str, args: &[String]) -> ExitCode {
    let Some(output) = flag_value(args, "--out") else {
        eprintln!("torcular attachments: --out PDF is required with --add/--remove");
        return ExitCode::from(2);
    };
    let removes: Vec<String> = flag_values(args, "--remove")
        .into_iter()
        .map(str::to_string)
        .collect();
    let mut adds = Vec::new();
    if let Some(name) = flag_value(args, "--add") {
        let Some(source) = flag_value(args, "--file") else {
            eprintln!("torcular attachments: --file PATH is required with --add");
            return ExitCode::from(2);
        };
        let data = match std::fs::read(source) {
            Ok(data) => data,
            Err(error) => {
                eprintln!("torcular attachments: {source}: {error}");
                return ExitCode::from(1);
            }
        };
        adds.push(AttachmentEdit {
            name: name.to_string(),
            description: flag_value(args, "--description").map(str::to_string),
            mime_type: flag_value(args, "--mime").map(str::to_string),
            created: flag_value(args, "--created").map(str::to_string),
            modified: flag_value(args, "--modified").map(str::to_string),
            af_relationship: flag_value(args, "--af-relationship").map(str::to_string),
            data,
        });
    }
    if adds.is_empty() && removes.is_empty() {
        eprintln!(
            "usage: torcular attachments <in> --add NAME --file PATH [--description TEXT] \
             [--mime TYPE] [--af-relationship VALUE] [--created DATE] [--modified DATE] \
             --out OUT.pdf [--incremental] [--json]\n       \
             torcular attachments <in> --remove NAME [--remove NAME ...] --out OUT.pdf \
             [--incremental] [--json]"
        );
        return ExitCode::from(2);
    }
    let document = match Document::open_path_with(path, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular attachments: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let (bytes, report) =
        match document.edit_attachments(&removes, &adds, has_flag(args, "--incremental")) {
            Ok(result) => result,
            Err(error) => {
                eprintln!("torcular attachments: {path}: {error}");
                return ExitCode::from(1);
            }
        };
    if let Err(error) = std::fs::write(output, &bytes) {
        eprintln!("torcular attachments: {output}: {error}");
        return ExitCode::from(1);
    }
    if has_flag(args, "--json") {
        if let Err(error) = print_json_pretty(&report) {
            eprintln!("torcular attachments: {error}");
            return ExitCode::from(1);
        }
    } else {
        println!(
            "wrote {output} (added {}, removed {}, total {})",
            report.added, report.removed, report.total
        );
    }
    ExitCode::SUCCESS
}
