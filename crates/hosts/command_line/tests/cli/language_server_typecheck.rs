//! `rsvelte lsp`'s type check, against what `rsvelte typecheck` prints for the same texts.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde_json::{Value, json};

use crate::Scratch;
use crate::language_server::{Client, uri};
use crate::typecheck::typecheck_config;

const TSCONFIG: &str = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler",
"strict":true,"skipLibCheck":true,"noEmit":true,"types":[]},"include":["src"]}"#;

/// A UTF-16 pair before the error, so its column counts code units, not bytes.
const WRONG: &str = "<script lang=\"ts\">\n\tconst s = '😀'; const n: number = s;\n</script>\n\
                     <button>{n}</button>\n";
const RIGHT: &str = "<script lang=\"ts\">\n\tconst s = '😀'; const n: string = s;\n</script>\n\
                     <button>{n}</button>\n";

/// A project that `rsvelte typecheck` checks with the test checker, with `component` saved as
/// `src/App.svelte` and an error in `src/wrong.ts`, which the editor does not open.
pub(crate) fn project(component: &str) -> Scratch {
    let config = typecheck_config(&rsvelte_test_harness::content_mapper());
    Scratch::new(&[
        ("rsvelte.config.json", &config),
        (
            ".oxlintrc.json",
            r#"{ "rules": { "svelte/button-has-type": "error" } }"#,
        ),
        ("tsconfig.json", TSCONFIG),
        ("src/App.svelte", component),
        ("src/wrong.ts", "export const w: string = 1;\n"),
    ])
}

/// `(line, character, code, message)` of each error `rsvelte typecheck` prints for `file`, as the
/// protocol counts them from 0.
fn typechecked(root: &Path, file: &str) -> Vec<(u64, u64, Value, String)> {
    let output = Command::new(env!("CARGO_BIN_EXE_rsvelte"))
        .arg("typecheck")
        .current_dir(root)
        .output()
        .expect("run rsvelte typecheck");
    let report = String::from_utf8_lossy(&output.stdout).into_owned();
    let prefix = format!("{}(", file.replace('/', std::path::MAIN_SEPARATOR_STR));
    (report.lines())
        .filter_map(|line| line.strip_prefix(&prefix))
        .map(|rest| {
            let (at, rest) = rest.split_once("): error TS").expect("a tsc line");
            let (line, column) = at.split_once(',').expect("a line and a column");
            let (code, message) = rest.split_once(": ").expect("a code and a message");
            (
                line.parse::<u64>().expect("a line") - 1,
                column.parse::<u64>().expect("a column") - 1,
                json!(code.parse::<u64>().expect("a code")),
                message.to_owned(),
            )
        })
        .collect()
}

/// The diagnostics of `source` in `diagnostics`, as [`typechecked`] reads errors.
fn of(source: &str, diagnostics: &[Value]) -> Vec<(u64, u64, Value, String)> {
    (diagnostics.iter())
        .filter(|d| d["source"] == source)
        .map(|d| {
            let start = &d["range"]["start"];
            (
                start["line"].as_u64().expect("a line"),
                start["character"].as_u64().expect("a character"),
                d["code"].clone(),
                d["message"].as_str().expect("a message").to_owned(),
            )
        })
        .collect()
}

fn has_type_errors(diagnostics: &[Value]) -> bool {
    diagnostics.iter().any(|d| d["source"] == "ts")
}

/// The diagnostics of the next publication for `uri` that `done` accepts.
pub(crate) fn published(
    client: &mut Client,
    uri: &str,
    done: impl Fn(&[Value]) -> bool,
) -> Vec<Value> {
    loop {
        let parameters = client.notification("textDocument/publishDiagnostics");
        let diagnostics = parameters["diagnostics"].as_array().expect("diagnostics");
        if parameters["uri"] == uri && done(diagnostics) {
            return diagnostics.clone();
        }
    }
}

/// Waits for [`published`], with nothing published for `other` before.
pub(crate) fn published_without(
    client: &mut Client,
    uri: &str,
    other: &str,
    done: impl Fn(&[Value]) -> bool,
) {
    loop {
        let next = client.notification("textDocument/publishDiagnostics");
        assert_ne!(next["uri"], other, "{next}");
        if next["uri"] == uri && done(next["diagnostics"].as_array().expect("diagnostics")) {
            return;
        }
    }
}

pub(crate) fn change(client: &mut Client, path: &Path, version: u64, text: &str) {
    client.notify(
        "textDocument/didChange",
        &json!({
            "textDocument": { "uri": uri(path), "version": version },
            "contentChanges": [{ "text": text }],
        }),
    );
}

#[test]
fn type_errors_are_the_ones_rsvelte_typecheck_prints_for_the_editors_text() {
    let root = project(RIGHT);
    let saved = project(WRONG);
    let (mut client, _) = Client::start(&root, false);
    let app = root.join("src/App.svelte");
    // The unsaved text has the error the disk's has not.
    client.open(&app, WRONG);
    let found = published(&mut client, &uri(&app), has_type_errors);
    let expected = typechecked(&saved, "src/App.svelte");
    assert!(!expected.is_empty(), "the oracle finds the error");
    assert_eq!(of("ts", &found), expected);
    let wrong = published(
        &mut client,
        &uri(&root.join("src/wrong.ts")),
        has_type_errors,
    );
    assert_eq!(of("ts", &wrong), typechecked(&saved, "src/wrong.ts"));
    change(&mut client, &app, 2, RIGHT);
    published(&mut client, &uri(&app), |d| !has_type_errors(d));
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn the_lint_and_the_type_check_of_a_file_are_published_together() {
    let root = project(RIGHT);
    let (mut client, _) = Client::start(&root, false);
    let app = root.join("src/App.svelte");
    client.open(&app, WRONG);
    let sources = |d: &[Value]| {
        let mut sources: Vec<String> = (d.iter())
            .map(|d| d["source"].as_str().expect("a source").to_owned())
            .collect();
        sources.sort();
        sources.dedup();
        sources
    };
    published(&mut client, &uri(&app), |d| sources(d) == ["oxc", "ts"]);
    // The lint's next publication keeps the type check's errors, and the reverse.
    change(&mut client, &app, 2, RIGHT);
    published(&mut client, &uri(&app), |d| sources(d) == ["oxc"]);
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn a_check_publishes_only_the_files_whose_errors_changed() {
    let root = project(RIGHT);
    let (mut client, _) = Client::start(&root, false);
    let (app, wrong) = (root.join("src/App.svelte"), uri(&root.join("src/wrong.ts")));
    client.open(&app, RIGHT);
    published(&mut client, &wrong, has_type_errors);
    // `src/wrong.ts` sorts after `src/App.svelte`, so what a check says of it comes later.
    for (version, text) in [(2, WRONG), (3, RIGHT)] {
        change(&mut client, &app, version, text);
        published_without(&mut client, &uri(&app), &wrong, |d| {
            has_type_errors(d) == (text == WRONG)
        });
    }
    assert_eq!(client.exit(), Some(0));
}

/// Neovim drops the errors of a document that closes, and knows a file by any spelling of its URI.
#[test]
fn the_errors_of_a_document_are_published_again_once_it_opens_or_closes() {
    let root = project(WRONG);
    let (mut client, _) = Client::start(&root, false);
    let app = uri(&root.join("src/App.svelte"));
    published(&mut client, &app, has_type_errors);
    for spelling in ["App.svelte", "%41pp.svelte", "App.svelte"] {
        let opened = app.replace("App.svelte", spelling);
        let document =
            json!({ "uri": opened, "languageId": "svelte", "version": 1, "text": WRONG });
        client.notify("textDocument/didOpen", &json!({ "textDocument": document }));
        published(&mut client, &opened, has_type_errors);
        client.notify(
            "textDocument/didClose",
            &json!({ "textDocument": document }),
        );
        published(&mut client, &app, has_type_errors);
    }
    // A branch switch may take the file away for the moment it closes.
    let file = root.join("src/App.svelte");
    client.open(&file, WRONG);
    published(&mut client, &app, has_type_errors);
    std::fs::remove_file(&file).expect("remove");
    let closed = json!({ "textDocument": { "uri": app } });
    client.notify("textDocument/didClose", &closed);
    std::fs::write(&file, WRONG).expect("write");
    let changed = json!({ "changes": [{ "uri": app, "type": 1 }] });
    client.notify("workspace/didChangeWatchedFiles", &changed);
    published(&mut client, &app, has_type_errors);
    assert_eq!(client.exit(), Some(0));
}

/// An editor drops an error with the text it marks. One that asks for the lint gets no other
/// publication.
#[test]
fn an_error_in_a_text_that_is_typed_again_is_published_again() {
    let root = project(WRONG);
    let (mut client, _) = Client::start(&root, true);
    let (app, wrong) = (root.join("src/App.svelte"), uri(&root.join("src/wrong.ts")));
    client.open(&app, WRONG);
    published(&mut client, &wrong, has_type_errors);
    change(
        &mut client,
        &app,
        2,
        &WRONG.replace("n: number", ": number"),
    );
    change(&mut client, &app, 3, WRONG);
    published_without(&mut client, &uri(&app), &wrong, has_type_errors);
    assert_eq!(client.exit(), Some(0));
}

/// An editor says nothing of the errors it drops when it closes a file that it does not sync.
#[test]
fn every_error_is_published_again_after_anything_but_an_edit() {
    let root = project(RIGHT);
    let (mut client, _) = Client::start(&root, true);
    let (app, wrong) = (root.join("src/App.svelte"), root.join("src/wrong.ts"));
    let saved = json!({ "textDocument": { "uri": uri(&app) } });
    let changed = json!({ "changes": [{ "uri": uri(&app), "type": 2 }] });
    published(&mut client, &uri(&wrong), has_type_errors);
    client.notify("textDocument/didSave", &saved);
    published(&mut client, &uri(&wrong), has_type_errors);
    client.notify("workspace/didChangeWatchedFiles", &changed);
    published(&mut client, &uri(&wrong), has_type_errors);
    assert_eq!(client.exit(), Some(0));
}

/// An editor may show the errors of both URIs of a file in one place, which either of them clears.
#[cfg(unix)]
#[test]
fn a_file_of_two_folders_keeps_the_errors_that_one_of_them_finds() {
    let config = typecheck_config(&rsvelte_test_harness::content_mapper());
    let loose = TSCONFIG.replace("\"strict\":true", "\"strict\":false");
    let root = Scratch::new(&[
        ("repo/rsvelte.config.json", &config),
        ("repo/tsconfig.json", &TSCONFIG.replace("src", "app/src")),
        ("repo/app/rsvelte.config.json", &config),
        ("repo/app/tsconfig.json", &loose),
        // Only the strict project reports `p`, and only the other one checks `y`.
        (
            "repo/app/src/a.ts",
            "import type { T } from './t';\n\
             type Loose<A> = null extends string ? A : unknown;\n\
             export const y: Loose<T> = 's';\nexport function f(p) { return p; }\n",
        ),
        ("repo/app/src/t.ts", ""),
    ]);
    let (repo, link) = (root.join("repo"), root.join("link"));
    std::os::unix::fs::symlink(repo.join("app"), &link).expect("link");
    let mut client = Client::start_in(&[&repo, &link], &["--no-typescript"]);
    let edited = repo.join("app/src/t.ts");
    let [strict, loose] = [&repo.join("app"), &link].map(|app| uri(&app.join("src/a.ts")));
    client.open(&edited, "export type T = number;\n");
    published(&mut client, &loose, has_type_errors);
    published(&mut client, &strict, has_type_errors);
    for (version, text, is_wrong) in [(2, "string", false), (3, "number", true)] {
        change(
            &mut client,
            &edited,
            version,
            &format!("export type T = {text};\n"),
        );
        published(&mut client, &loose, |d| has_type_errors(d) == is_wrong);
        published(&mut client, &strict, has_type_errors);
    }
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn changes_without_a_pause_do_not_put_a_check_off_for_ever() {
    let root = project(RIGHT);
    let (mut client, _) = Client::start_with(&root, false, &["--no-typescript"]);
    let app = root.join("src/App.svelte");
    // Another program writes a file the editor watches, again and again.
    let watched = json!({ "changes": [{ "uri": uri(&app), "type": 2 }] });
    let start = std::time::Instant::now();
    let is_checked = |client: &Client| {
        (client.waiting().iter()).any(|n| n["method"] == "textDocument/publishDiagnostics")
    };
    while !is_checked(&client) {
        assert!(start.elapsed() < Duration::from_secs(30), "no check");
        client.notify("workspace/didChangeWatchedFiles", &watched);
        client.receive_for(Duration::from_millis(100));
    }
    assert_eq!(client.exit(), Some(0));
}
