//! `rsvelte lsp`'s type errors of the open documents, which come before those of the project.

use std::time::Duration;

use serde_json::{Value, json};

use crate::Scratch;
use crate::language_server::{Client, uri};
use crate::language_server_typecheck::published;
use crate::language_server_typecheck_again::{
    APP, Editor, LAST, PART, TSCONFIG, configuration, project,
};
use crate::typecheck::typecheck_config;

/// Errors in the open document and in one that is not open, whose URI is the first.
fn wrong_part() -> String {
    (PART.replace("a: number", "a: string")).replace("n: number", "n: string")
}

#[test]
fn the_errors_of_an_open_document_come_before_those_of_the_project() {
    let root = project(&configuration(|_| ()));
    let mut editor = Editor::start(&root);
    let (app, part) = (root.join("src/App.svelte"), root.join("src/Part.svelte"));
    editor.write(&part, PART);
    editor.errors();
    editor.write(&part, &wrong_part());
    let published = editor.published_until(&uri(&app));
    assert!(published.contains(&(uri(&part), true)), "{published:?}");
    assert_eq!(editor.client.exit(), Some(0));
}

/// The languages of a check come in the order of its first documents.
#[test]
fn an_open_document_comes_first_in_a_project_of_two_languages() {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let mut config: Value = serde_json::from_str(&config).expect("JSON");
    config["plugins"]["vue.check"] = json!({
        "vue": rsvelte_test_harness::NodePackages::locate().package("vue"),
        "contentMapper": rsvelte_test_harness::shipped_content_mapper(),
    });
    let root = project(&config.to_string());
    let view = root.join("src/View.vue");
    let text = |value: &str| {
        format!(
            "<script setup lang=\"ts\">\nimport {{ two }} from './two';\n\
             const v: number = {value};\n</script>\n\n<template>{{{{ v }}}}</template>\n"
        )
    };
    std::fs::write(&view, text("two")).expect("write");
    let mut editor = Editor::start(&root);
    editor.write(&view, &text("two"));
    editor.errors();
    // The check of everything publishes the errors of `last` in the same batch, and before them.
    editor.write(&view, &text("'two'"));
    editor.write_mark("'x'");
    editor.published_until(&uri(&view));
    let answered = std::time::Instant::now();
    editor.published_until(&uri(&root.join(LAST.0)));
    let rest = answered.elapsed();
    assert!(rest > Duration::from_millis(400), "{rest:?}");
    assert_eq!(editor.client.exit(), Some(0));
}

/// An editor may show both spellings of a file's URI in one place, where the last one counts.
#[test]
fn a_document_that_opens_under_another_spelling_keeps_its_errors() {
    let root = project(&configuration(|_| ()));
    let part = root.join("src/Part.svelte");
    std::fs::write(&part, wrong_part()).expect("write");
    let mut editor = Editor::start(&root);
    editor.errors();
    editor.write(&root.join("src/two.ts"), "export const two = 2;\n");
    editor.errors();
    let known = uri(&part);
    let opened = known.replace("Part.svelte", "%50art.svelte");
    let document = json!({ "uri": opened, "languageId": "svelte", "version": 1,
        "text": wrong_part() });
    let open = json!({ "textDocument": document });
    editor.client.notify("textDocument/didOpen", &open);
    let mut shown = None;
    editor.write_mark("'x'");
    for (uri, has_errors) in editor.published_until(&uri(&root.join(LAST.0))) {
        if uri == known || uri == opened {
            shown = Some(has_errors);
        }
    }
    assert_eq!(shown, Some(true));
    assert_eq!(editor.client.exit(), Some(0));
}

#[test]
fn an_open_document_does_not_wait_for_another_folder() {
    let config = configuration(|_| ());
    let (first, second) = (project(&config), project(&config));
    let mut editor = Editor::start_in(&[&first, &second]);
    let parts = [&first, &second].map(|root| root.join("src/Part.svelte"));
    for part in &parts {
        editor.write(part, PART);
    }
    editor.errors();
    // Each edit stops the check of the first folder's project.
    let second = uri(&parts[1]);
    let is_shown = |client: &Client| {
        (client.waiting().iter()).any(|n| {
            let mut errors = n["params"]["diagnostics"].as_array().into_iter().flatten();
            n["params"]["uri"] == second && errors.any(|error| error["source"] == "ts")
        })
    };
    for spaces in 1..6 {
        for part in &parts {
            editor.write(part, &format!("{}{}", wrong_part(), "\n".repeat(spaces)));
        }
        (editor.client).receive_for(Duration::from_millis(400));
    }
    assert!(is_shown(&editor.client));
    assert_eq!(editor.client.exit(), Some(0));
}

#[test]
fn a_folder_does_not_take_away_what_another_found_in_the_same_file() {
    let config = configuration(|_| ());
    let root = project(&config);
    let inner = root.join("src");
    std::fs::write(inner.join("rsvelte.config.json"), &config).expect("write");
    let loose =
        (TSCONFIG.replace("\"strict\":true", "\"strict\":false")).replace("\"src\"", "\".\"");
    std::fs::write(inner.join("tsconfig.json"), loose).expect("write");
    let mut editor = Editor::start_in(&[&root, &inner]);
    let two = root.join("src/two.ts");
    // Only the outer project is strict.
    let text = "export const two = 2;\nexport function f(p) { return p; }\n";
    editor.write(&two, text);
    assert_eq!(editor.errors().keys().collect::<Vec<_>>(), [&uri(&two)]);
    editor.write(&two, &format!("{text}\n"));
    editor.write_mark("'x'");
    let published = editor.published_until(&uri(&root.join(LAST.0)));
    assert!(!published.contains(&(uri(&two), false)), "{published:?}");
    assert_eq!(editor.client.exit(), Some(0));
}

#[test]
fn a_change_every_moment_does_not_put_the_rest_of_the_project_off_for_ever() {
    let root = project(&configuration(|_| ()));
    let mut editor = Editor::start(&root);
    let part = root.join("src/Part.svelte");
    editor.write(&part, PART);
    editor.errors();
    // The error is in a document that is not open.
    editor.write(&part, &wrong_part());
    let app = uri(&root.join("src/App.svelte"));
    let watched = json!({ "changes": [{ "uri": app, "type": 2 }] });
    let start = std::time::Instant::now();
    let is_shown = |client: &Client| client.waiting().iter().any(|n| n["params"]["uri"] == app);
    while !is_shown(&editor.client) {
        assert!(start.elapsed() < Duration::from_secs(40), "no check");
        editor
            .client
            .notify("workspace/didChangeWatchedFiles", &watched);
        editor.client.receive_for(Duration::from_millis(400));
    }
    assert_eq!(editor.client.exit(), Some(0));
}

/// The open project reads its projections from a temporary directory.
#[cfg(target_os = "linux")]
#[test]
fn a_server_that_ends_leaves_nothing_in_the_temporary_directory() {
    let root = project(&configuration(|_| ()));
    let mut editor = Editor::start(&root);
    editor.write(&root.join("src/App.svelte"), APP);
    editor.errors();
    let names = || {
        let entries = std::fs::read_dir(std::env::temp_dir()).expect("read");
        let names = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
        names.collect::<Vec<_>>()
    };
    // Other tests have directories there too: this one's names the project.
    let own: Vec<_> = (names().into_iter())
        .filter(|name| {
            let store = std::env::temp_dir().join(name).join("projections.json");
            let store = std::fs::read_to_string(store).unwrap_or_default();
            store.contains(&*root.to_string_lossy())
        })
        .collect();
    assert_eq!(own.len(), 1, "{own:?}");
    assert_eq!(editor.client.exit(), Some(0));
    assert!(!names().contains(&own[0]));
}

/// TypeScript reports the depth of a type only where it checks it first.
#[test]
fn the_open_documents_that_come_first_do_not_move_an_error_of_the_project() {
    let root = project(&configuration(|_| ()));
    let write = |file: &str, text: &str| std::fs::write(root.join(file), text).expect("write");
    let uses = |name: &str| {
        format!("import type {{ Deep }} from './deep';\nexport declare const {name}: Deep<900>;\n")
    };
    write(
        "src/deep.ts",
        "export type Deep<N extends number, A extends 0[] = []> =\n\
         \tA['length'] extends N ? A : [0, ...Deep<N, [0, ...A]>];\n",
    );
    write("src/a.ts", &uses("a"));
    write("src/b.ts", &uses("b"));
    let mut editor = Editor::start(&root);
    let before = editor.errors();
    assert_eq!(before.len(), 1, "{before:?}");
    editor.write(&root.join("src/b.ts"), &format!("{}\n", uses("b")));
    assert_eq!(editor.errors(), before);
    assert_eq!(editor.client.exit(), Some(0));
}

/// Whether each publication for `uri` in the next seconds, of which there are some, is one that
/// `accepts` takes.
fn all_published(client: &mut Client, uri: &str, accepts: impl Fn(&Value) -> bool) -> bool {
    client.receive_for(Duration::from_secs(4));
    let mut published = (client.waiting().iter())
        .filter(|n| n["method"] == "textDocument/publishDiagnostics" && n["params"]["uri"] == uri)
        .peekable();
    published.peek().is_some() && published.all(|n| accepts(&n["params"]["diagnostics"]))
}

/// Without the svelte package, the project opens beside the one that lists its files.
#[test]
fn an_open_document_comes_first_in_a_project_without_svelte() {
    let mut config: Value = serde_json::from_str(&configuration(|_| ())).expect("JSON");
    let plugins = config["plugins"].as_object_mut().expect("plugins");
    plugins.remove("svelte.check");
    let root = Scratch::new(&[
        ("rsvelte.config.json", &config.to_string()),
        ("tsconfig.json", TSCONFIG),
        (
            "src/a.ts",
            "import { b } from './b';\nexport const a: number = b;\n",
        ),
        ("src/b.ts", "export const b = 1;\n"),
        ("src/c.ts", "export const c: string = 1;\n"),
    ]);
    let mut editor = Editor::start(&root);
    let b = root.join("src/b.ts");
    editor.write(&b, "export const b = 1;\n");
    editor.published_until(&uri(&root.join("src/c.ts")));
    // Where the first check came before the document opened, another one follows.
    (editor.client).receive_for(Duration::from_secs(2));
    editor.write(&b, "export const b = 's';\nexport const n: number = b;\n");
    let published = editor.published_until(&uri(&root.join("src/a.ts")));
    assert!(published.contains(&(uri(&b), true)), "{published:?}");
    assert_eq!(editor.client.exit(), Some(0));
}

#[test]
fn a_check_that_fails_leaves_no_project_of_the_one_before_it() {
    let root = project(&configuration(|_| ()));
    let mut editor = Editor::start(&root);
    let part = root.join("src/Part.svelte");
    editor.write(&part, PART);
    editor.errors();
    // The options contradict each other, which is no error of a document.
    let options = "\"strict\":false,\"exactOptionalPropertyTypes\":true";
    let tsconfig = TSCONFIG.replace("\"strict\":true", options);
    std::fs::write(root.join("tsconfig.json"), tsconfig).expect("write");
    let failed = |found: &Value| found.to_string().contains("check_failed");
    editor.write(&part, &format!("{PART}\n"));
    published(&mut editor.client, &uri(&part), |found| {
        found.iter().any(failed)
    });
    editor.write(&part, &wrong_part());
    assert!(all_published(&mut editor.client, &uri(&part), failed));
    assert_eq!(editor.client.exit(), Some(0));
}

/// No check takes the checker from the listing where the parser rejects every document.
#[test]
fn a_check_of_nothing_leaves_no_older_project() {
    let app = "<script lang=\"ts\">\n\timport { x } from '../x';\n\
               \tconst n: number = x;\n</script>\n{n}\n";
    let root = Scratch::new(&[
        ("rsvelte.config.json", &configuration(|_| ())),
        ("tsconfig.json", TSCONFIG),
        ("x.d.ts", "export declare const x: string;\n"),
        ("src/App.svelte", app),
    ]);
    let mut editor = Editor::start(&root);
    let path = root.join("src/App.svelte");
    editor.write(&path, app);
    editor.published_until(&uri(&path));
    editor.write(&path, &format!("{app}{{#if"));
    (editor.client).receive_for(Duration::from_secs(4));
    std::fs::write(root.join("x.d.ts"), "export declare const x: number;\n").expect("write");
    editor.write(&path, app);
    published(&mut editor.client, &uri(&path), <[_]>::is_empty);
    let before = editor.client.waiting().len();
    editor.write(&path, &format!("{app}\n"));
    (editor.client).receive_for(Duration::from_secs(4));
    let later = &editor.client.waiting()[before..];
    assert!(
        !later
            .iter()
            .any(|n| n.to_string().contains("not assignable")),
        "{later:?}"
    );
    assert_eq!(editor.client.exit(), Some(0));
}
