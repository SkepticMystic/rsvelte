//! The shipped executable answers the protocol. Being an integration test, it also makes
//! `cargo test --workspace` build the executable that other crates' tests start.

use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn the_executable_answers_initialize_and_ends_with_its_input() {
    let body = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","#,
        r#""params":{"positionEncodings":["utf-8"]}}"#
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_rsvelte-typescript-content-mapper"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the executable starts");
    let mut stdin = child.stdin.take().expect("piped");
    write!(stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("write");
    drop(stdin);
    let output = child.wait_with_output().expect("the executable ends");
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).expect("UTF-8");
    assert!(
        stdout.contains(r#""id":1,"result":{"positionEncoding""#),
        "{stdout}"
    );
}

/// The answers to `transform` of each of `texts` of `/p/A.svelte`, with the store in `directory`.
fn transformed(directory: &std::path::Path, texts: &[&str]) -> Vec<serde_json::Value> {
    let options = serde_json::json!({ "projections": directory.join("projections.json") });
    let mut messages = vec![
        serde_json::json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
            "params": {"positionEncodings": ["utf-8"]}}),
        serde_json::json!({"jsonrpc": "2.0", "id": 0, "method": "openProject",
            "params": {"projectHandle": "p", "options": options}}),
    ];
    messages.extend(texts.iter().map(|text| {
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "transform",
            "params": {"fileName": "/p/A.svelte", "content": text, "projectHandle": "p"}})
    }));
    let mut child = Command::new(env!("CARGO_BIN_EXE_rsvelte-typescript-content-mapper"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the executable starts");
    let mut stdin = child.stdin.take().expect("piped");
    for message in messages {
        let body = message.to_string();
        write!(stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("write");
    }
    drop(stdin);
    let output = child.wait_with_output().expect("the executable ends");
    let stdout = String::from_utf8(output.stdout).expect("UTF-8");
    (stdout.split("Content-Length: ").skip(3))
        .map(|message| {
            let (_, body) = message.split_once("\r\n\r\n").expect("a body");
            serde_json::from_str(body).expect("JSON")
        })
        .collect()
}

#[test]
fn a_text_that_changed_since_the_store_was_written_reads_from_the_store_beside_it() {
    let directory = std::env::temp_dir().join(format!("rsvelte-changed-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    let store = |source: &str| {
        let text = format!("projected {source}");
        let file = serde_json::json!({"source": source, "text": text, "extension": ".ts",
            "mappings": []});
        serde_json::json!({ "files": { "/p/A.svelte": file } }).to_string()
    };
    let first = directory.join("projections.json");
    std::fs::write(&first, store("one")).expect("a store");
    let changed = rsvelte_typescript_content_mapper::changed_beside(&first);
    std::fs::write(changed, store("two")).expect("a store");
    let answers = transformed(&directory, &["one", "two", "three", "one"]);
    std::fs::remove_dir_all(&directory).expect("remove");
    let texts: Vec<_> = answers
        .iter()
        .map(|a| a["result"]["text"].as_str())
        .collect();
    let (one, two) = (Some("projected one"), Some("projected two"));
    assert_eq!(texts, [one, two, None, one]);
    assert!(answers[2]["error"].is_object(), "{}", answers[2]);
}
