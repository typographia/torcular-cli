//! Document-level JavaScript action (`/AA`) and named-script editing.

use std::process::ExitCode;

use crate::*;
use torcular_engine::{Document, DocumentActionEdit, DocumentScriptEdit};

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|arg| arg == flag)
}

pub(crate) fn edit_js(path: &str, args: &[String]) -> ExitCode {
    let set_action = flag_value(args, "--set-action");
    let remove_action = flag_value(args, "--remove-action");
    let set_script = flag_value(args, "--set-script");
    let remove_script = flag_value(args, "--remove-script");
    let operations = [
        set_action.is_some(),
        remove_action.is_some(),
        set_script.is_some(),
        remove_script.is_some(),
    ]
    .into_iter()
    .filter(|present| *present)
    .count();
    if operations != 1 {
        eprintln!(
            "usage: torcular js <in> --set-action TRIGGER --script JS | --remove-action TRIGGER | \
             --set-script NAME --script JS | --remove-script NAME --out OUT.pdf [--incremental]"
        );
        return ExitCode::from(2);
    }
    let Some(output) = flag_value(args, "--out") else {
        eprintln!("torcular js: --out PDF is required when editing JavaScript");
        return ExitCode::from(2);
    };
    let incremental = has_flag(args, "--incremental");
    let document = match Document::open_path_with(path, &engine_options(args)) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("torcular js: {path}: {error}");
            return ExitCode::from(1);
        }
    };
    let bytes = if let Some(trigger) = set_action.or(remove_action) {
        let remove = set_action.is_none();
        let script = if remove {
            String::new()
        } else {
            match flag_value(args, "--script") {
                Some(script) if !script.is_empty() => script.to_string(),
                _ => {
                    eprintln!("torcular js: --set-action needs non-empty --script JS");
                    return ExitCode::from(2);
                }
            }
        };
        document.edit_document_actions(
            &[DocumentActionEdit {
                trigger: trigger.to_string(),
                script,
                remove,
            }],
            incremental,
        )
    } else {
        let Some(name) = set_script.or(remove_script) else {
            unreachable!("one JavaScript edit operation is required")
        };
        let remove = set_script.is_none();
        let script = if remove {
            String::new()
        } else {
            match flag_value(args, "--script") {
                Some(script) if !script.is_empty() => script.to_string(),
                _ => {
                    eprintln!("torcular js: --set-script needs non-empty --script JS");
                    return ExitCode::from(2);
                }
            }
        };
        document.edit_document_scripts(
            &[DocumentScriptEdit {
                name: name.to_string(),
                script,
                remove,
            }],
            incremental,
        )
    };
    match bytes {
        Ok(bytes) => match std::fs::write(output, bytes) {
            Ok(()) => {
                println!("wrote {output}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("torcular js: {output}: {error}");
                ExitCode::from(1)
            }
        },
        Err(error) => {
            eprintln!("torcular js: {path}: {error}");
            ExitCode::from(1)
        }
    }
}
