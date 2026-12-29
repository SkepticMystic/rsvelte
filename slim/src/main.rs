#![allow(dead_code)]
use std::path::PathBuf;
use std::process::ExitCode;
use rsvelte_plugin_interface::{Extension, NoFunctions, Selection, Settings};
mod commands {
    #[path = "@WT@/crates/hosts/command_line/src/commands/files.rs"]
    pub(crate) mod files;
    #[path = "@WT@/crates/hosts/command_line/src/commands/typecheck.rs"]
    pub(crate) mod typecheck;
    pub(crate) fn print_report((text, errors): (String, usize)) -> std::process::ExitCode {
        use std::io::Write;
        drop(std::io::stdout().lock().write_all(text.as_bytes()));
        if errors > 0 { std::process::ExitCode::FAILURE } else { std::process::ExitCode::SUCCESS }
    }
}
fn usage(msg: &str) -> ExitCode { eprintln!("rsvelte: {msg}"); ExitCode::from(2) }
static EXTENSIONS: &[&Extension] = &[
    &rsvelte_typescript_check::EXTENSION,
    &rsvelte_svelte_typescript_projection::EXTENSION,
    &rsvelte_svelte_check::EXTENSION,
    &rsvelte_vue_check::EXTENSION,
];
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let config = PathBuf::from(args.iter().skip_while(|a| *a != "--config").nth(1).expect("--config"));
    #[derive(Default)] struct S;
    let _ = S;
    let text = std::fs::read_to_string(&config).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let selection = Selection::Named(vec!["ts.check/default".to_owned()]);
    let mut settings = Settings::new(selection, std::sync::Arc::new(NoFunctions));
    settings = settings.with_programs(std::env::current_exe().unwrap().parent().unwrap().to_owned());
    let here = std::env::current_dir().unwrap();
    let raw = |s: String| serde_json::value::RawValue::from_string(s).unwrap();
    settings.set("typescript.check".into(), raw(v["plugins"]["typescript.check"].to_string()), config.parent().unwrap().to_owned());
    settings.set("svelte.check".into(), raw("{}".into()), here.clone());
    settings.set("vue.check".into(), raw("{}".into()), here);
    let mut registry = rsvelte_kernel::computation::registry::Registry::new();
    rsvelte_plugin_interface::install(&mut registry, EXTENSIONS, &mut settings).map_err(|e| e.to_string()).unwrap();
    commands::typecheck::typecheck(&registry, &["ts.check/default"], false)
}
