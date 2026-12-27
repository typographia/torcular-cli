//! `torcular xfa` script execution and `/XFA` write-back helpers.

use std::process::ExitCode;

use crate::*;
#[cfg(feature = "js-qjs")]
use torcular_js::JsProvider as _;

struct CliXfaHost {
    #[cfg(feature = "js-qjs")]
    qjs: Option<torcular_js::qjs::QjsProvider>,
    clock: Option<torcular_xfa::XfaFormCalcClock>,
    timezone_offset_minutes: i32,
}

impl CliXfaHost {
    fn new(
        clock: Option<torcular_xfa::XfaFormCalcClock>,
        timezone_offset_minutes: i32,
    ) -> Self {
        Self {
            #[cfg(feature = "js-qjs")]
            qjs: None,
            clock,
            timezone_offset_minutes,
        }
    }
}

impl torcular_xfa::XfaScriptHost for CliXfaHost {
    fn formcalc_clock(&mut self) -> torcular_xfa::XfaFormCalcClock {
        self.clock
            .unwrap_or_else(|| <() as torcular_xfa::XfaScriptHost>::formcalc_clock(&mut ()))
    }

    fn formcalc_timezone_offset_minutes(&mut self) -> i32 {
        self.timezone_offset_minutes
    }

    fn eval(
        &mut self,
        request: &torcular_xfa::XfaScriptRequest<'_>,
    ) -> Result<String, torcular_xfa::XfaScriptError> {
        #[cfg(feature = "js-qjs")]
        {
            if self.qjs.is_none() {
                self.qjs = Some(
                    torcular_js::qjs::QjsProvider::new()
                        .map_err(|error| torcular_xfa::XfaScriptError::Host(error.to_string()))?,
                );
            }
            let provider = self.qjs.as_mut().expect("initialised above");
            let value = provider
                .eval(&torcular_js::JsRequest {
                    code: request.program,
                    action: torcular_js::ActionKind::Xfa,
                    field_name: request.field_path,
                })
                .map_err(|error| torcular_xfa::XfaScriptError::Host(error.to_string()))?;
            match value {
                torcular_js::JsValue::String(text) => Ok(text),
                torcular_js::JsValue::Undefined | torcular_js::JsValue::Null => Err(
                    torcular_xfa::XfaScriptError::Host("script returned no result".to_string()),
                ),
                other => Err(torcular_xfa::XfaScriptError::Host(format!(
                    "script returned a non-string result: {other:?}"
                ))),
            }
        }
        #[cfg(not(feature = "js-qjs"))]
        {
            let _ = request;
            Err(torcular_xfa::XfaScriptError::Host(
                "JavaScript host unavailable (rebuild with js-qjs); FormCalc still runs"
                    .to_string(),
            ))
        }
    }
}

fn xfa_outcome_json(outcome: &torcular_xfa::XfaScriptOutcome) -> serde_json::Value {
    serde_json::json!({
        "updates": outcome.updates.iter().map(|update| serde_json::json!({
            "path": update.path,
            "value": update.value,
        })).collect::<Vec<_>>(),
        "instanceUpdates": outcome.instance_updates.iter().map(|update| serde_json::json!({
            "path": update.path,
            "count": update.count,
        })).collect::<Vec<_>>(),
        "executed": outcome.executed.iter().map(|run| serde_json::json!({
            "activity": run.activity,
            "fieldPath": run.field_path,
            "fieldName": run.field_name,
            "scriptBytes": run.script_bytes,
        })).collect::<Vec<_>>(),
        "skipped": outcome.skipped.iter().map(|skip| serde_json::json!({
            "activity": skip.activity,
            "fieldPath": skip.field_path,
            "reason": skip.reason,
        })).collect::<Vec<_>>(),
        "resetData": outcome.reset_data,
    })
}

fn xfa_write_report_json(
    path: &str,
    bytes: usize,
    report: &torcular_xfa::FieldUpdateWrite,
) -> serde_json::Value {
    serde_json::json!({
        "out": path,
        "bytes": bytes,
        "applied": report.applied.iter().map(|value| serde_json::json!({
            "path": value.path,
            "value": value.value,
        })).collect::<Vec<_>>(),
        "datasets": report.datasets.iter().map(|value| serde_json::json!({
            "path": value.path,
            "value": value.value,
        })).collect::<Vec<_>>(),
        "template": report.template.iter().map(|value| serde_json::json!({
            "path": value.path,
            "value": value.value,
        })).collect::<Vec<_>>(),
        "unmatched": report.unmatched,
        "skipped": report.skipped.iter().map(|skip| serde_json::json!({
            "path": skip.path,
            "reason": skip.reason,
        })).collect::<Vec<_>>(),
    })
}

fn merge_xfa_outcome(
    target: &mut torcular_xfa::XfaScriptOutcome,
    next: torcular_xfa::XfaScriptOutcome,
) {
    let mut updates: std::collections::BTreeMap<String, String> = target
        .updates
        .drain(..)
        .map(|update| (update.path, update.value))
        .collect();
    for update in next.updates {
        updates.insert(update.path, update.value);
    }
    target.updates = updates
        .into_iter()
        .map(|(path, value)| torcular_xfa::XfaFieldValue { path, value })
        .collect();
    let mut instances: std::collections::BTreeMap<String, usize> = target
        .instance_updates
        .drain(..)
        .map(|update| (update.path, update.count))
        .collect();
    for update in next.instance_updates {
        instances.insert(update.path, update.count);
    }
    target.instance_updates = instances
        .into_iter()
        .map(|(path, count)| torcular_xfa::XfaInstanceUpdate { path, count })
        .collect();
    target.executed.extend(next.executed);
    target.skipped.extend(next.skipped);
    target.reset_data |= next.reset_data;
}

pub(crate) fn run_xfa_actions(
    path: &str,
    args: &[String],
    form: &torcular_xfa::XfaForm,
    document: &torcular_engine::Document,
) -> ExitCode {
    let run_load = args.iter().any(|arg| arg == "--run-load");
    let trigger = flag_value(args, "--trigger").map(str::to_owned);
    let field = flag_value(args, "--field").map(str::to_owned);
    let out_path = flag_value(args, "--out").map(str::to_owned);
    let incremental = args.iter().any(|arg| arg == "--incremental");
    if trigger.is_some() && field.is_none() {
        eprintln!("torcular xfa: --trigger needs --field PATH");
        return ExitCode::from(2);
    }
    let activity = match trigger.as_deref() {
        Some(name) => match torcular_xfa::XfaScriptActivity::from_name(name) {
            Some(activity) => Some(activity),
            None => {
                eprintln!("torcular xfa: unknown trigger activity {name:?}");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let mut explicit_updates = Vec::new();
    for value in flag_values(args, "--update") {
        let Some((update_path, update_value)) = value.split_once('=') else {
            eprintln!("torcular xfa: --update expects PATH=VALUE");
            return ExitCode::from(2);
        };
        if update_path.trim().is_empty() {
            eprintln!("torcular xfa: --update path is empty");
            return ExitCode::from(2);
        }
        explicit_updates.push(torcular_xfa::XfaFieldValue {
            path: update_path.trim().to_string(),
            value: update_value.to_string(),
        });
    }
    let clock = match flag_value(args, "--now") {
        Some(text) => match torcular_xfa::XfaFormCalcClock::from_iso8601(text) {
            Some(clock) => Some(clock),
            None => {
                eprintln!("torcular xfa: --now expects YYYY-MM-DD[THH:MM[:SS[.mmm]][Z]]");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let timezone_offset_minutes = match flag_value(args, "--timezone") {
        Some(text) => match text.parse::<i32>() {
            Ok(offset) if (-840..=840).contains(&offset) => offset,
            _ => {
                eprintln!("torcular xfa: --timezone expects minutes east of UTC in -840..=840");
                return ExitCode::from(2);
            }
        },
        None => 0,
    };
    let mut outcome = torcular_xfa::XfaScriptOutcome::default();
    let mut host = CliXfaHost::new(clock, timezone_offset_minutes);
    if run_load {
        match form.run_load_scripts(&mut host) {
            Ok(result) => merge_xfa_outcome(&mut outcome, result),
            Err(error) => {
                eprintln!("torcular xfa: {path}: {error}");
                return ExitCode::from(1);
            }
        }
    }
    if let (Some(activity), Some(field)) = (activity, field.as_deref()) {
        match form.run_trigger_scripts(activity, field, &mut host) {
            Ok(result) => merge_xfa_outcome(&mut outcome, result),
            Err(error) => {
                eprintln!("torcular xfa: {path}: {error}");
                return ExitCode::from(1);
            }
        }
    }
    let mut merged: std::collections::BTreeMap<String, String> = outcome
        .updates
        .drain(..)
        .map(|update| (update.path, update.value))
        .collect();
    for update in explicit_updates {
        merged.insert(update.path, update.value);
    }
    outcome.updates = merged
        .into_iter()
        .map(|(path, value)| torcular_xfa::XfaFieldValue { path, value })
        .collect();

    let mut write_report: Option<(String, usize, torcular_xfa::FieldUpdateWrite)> = None;
    if let Some(out_path) = out_path.as_deref() {
        if outcome.updates.is_empty() {
            let bytes = match document.bytes() {
                Ok(bytes) => bytes.to_vec(),
                Err(error) => {
                    eprintln!("torcular xfa: {path}: {error}");
                    return ExitCode::from(1);
                }
            };
            if let Err(error) = std::fs::write(out_path, &bytes) {
                eprintln!("torcular xfa: {out_path}: {error}");
                return ExitCode::from(1);
            }
            write_report = Some((out_path.to_string(), bytes.len(), Default::default()));
        } else {
            let source = match std::fs::read(path) {
                Ok(bytes) => torcular_syntax::PdfFile::from_bytes(bytes),
                Err(error) => {
                    eprintln!("torcular xfa: {path}: {error}");
                    return ExitCode::from(1);
                }
            };
            let mode = if incremental {
                torcular_write::WriteMode::Incremental
            } else {
                torcular_write::WriteMode::Full
            };
            match torcular_write::xfa_datasets::write_with_field_updates(
                &source,
                &outcome.updates,
                mode,
            ) {
                Ok(Some((bytes, report))) => {
                    if let Err(error) = std::fs::write(out_path, &bytes) {
                        eprintln!("torcular xfa: {out_path}: {error}");
                        return ExitCode::from(1);
                    }
                    write_report = Some((out_path.to_string(), bytes.len(), report));
                }
                Ok(None) => {
                    eprintln!("torcular xfa: {path}: document has no /XFA entry to write");
                    return ExitCode::from(1);
                }
                Err(error) => {
                    eprintln!("torcular xfa: {path}: {error}");
                    return ExitCode::from(1);
                }
            }
        }
    }

    if args.iter().any(|arg| arg == "--json") {
        let mut object = xfa_outcome_json(&outcome);
        if let Some((out, bytes, report)) = &write_report {
            object["written"] = xfa_write_report_json(out, *bytes, report);
        }
        match serde_json::to_string_pretty(&object) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("torcular xfa: JSON: {error}");
                return ExitCode::from(1);
            }
        }
    } else {
        for update in &outcome.updates {
            println!("{} = {:?}", update.path, update.value);
        }
        for skip in &outcome.skipped {
            eprintln!(
                "skipped {} {}: {}",
                skip.activity, skip.field_path, skip.reason
            );
        }
        if let Some((out, bytes, report)) = &write_report {
            println!(
                "wrote {out} ({bytes} bytes, {} update(s), {} dataset, {} template)",
                report.applied.len(),
                report.datasets.len(),
                report.template.len()
            );
            for skip in &report.skipped {
                eprintln!("skipped {}: {}", skip.path, skip.reason);
            }
            for unmatched in &report.unmatched {
                eprintln!("unmatched {unmatched}");
            }
        }
    }
    ExitCode::SUCCESS
}
