use super::*;

#[test]
fn a_request_carries_its_parameters_as_they_are() {
    let mut message = Vec::new();
    transport::write(&mut message, 7, "getThing", r#"{"name":"é"}"#).unwrap();
    let body = r#"{"jsonrpc":"2.0","id":7,"method":"getThing","params":{"name":"é"}}"#;
    let expected = format!("Content-Length: {}\r\n\r\n{body}", body.len());
    assert_eq!(String::from_utf8(message).unwrap(), expected);
}

#[test]
fn a_truncated_message_is_an_error() {
    let body = r#"{"jsonrpc":"2.0","id":7,"result":null}"#;
    let mut message = format!("Content-Length: {}\r\n\r\n{body}", body.len());
    transport::read(&mut message.as_bytes()).unwrap();
    message.pop();
    transport::read(&mut message.as_bytes()).unwrap_err();
}

#[cfg(unix)]
fn shell(script: &str) -> Result<Session, String> {
    let arguments = ["-c", script, "sh"].map(str::to_owned);
    Session::start(Path::new("/bin/sh"), &arguments, Path::new("/"))
}

/// A checker that answers `initialize`, then runs `then`.
#[cfg(unix)]
fn started(then: &str) -> Session {
    let answer = r#"{"jsonrpc":"2.0","id":1,"result":null}"#;
    let length = answer.len();
    shell(&format!(
        "printf 'Content-Length: {length}\\r\\n\\r\\n{answer}'; {then}"
    ))
    .unwrap()
}

#[cfg(unix)]
#[test]
fn the_error_holds_what_a_program_without_the_api_prints() {
    let error = shell("echo 'Unknown option --api'; echo Usage; exit 1").unwrap_err();
    assert!(
        error.contains("Unknown option --api") && error.contains("Usage"),
        "{error}"
    );
}

/// The checker lives on, and the message may have been the answer to either request.
#[cfg(unix)]
#[test]
fn a_message_that_cannot_be_read_fails_every_request() {
    for message in ["no message", r"Content-Length: 2\r\n\r\n{}"] {
        let session = started(&format!("sleep 0.2; printf '{message}\\n'; exec sleep 60"));
        std::thread::scope(|scope| {
            for _ in 0..2 {
                let mut session = session.clone();
                scope.spawn(move || session.release(1).unwrap_err());
            }
        });
    }
}

/// The checker reads nothing more, and its stdin holds less than the request.
#[cfg(unix)]
#[test]
fn a_message_that_cannot_be_read_ends_a_request_that_the_checker_does_not_read() {
    let session = started("sleep 0.5; echo no message; exec sleep 5");
    let long = format!("\"{}\"", "a".repeat(1 << 20));
    let fails = || {
        let error = session.request("ask", &long).unwrap_err();
        assert!(error.contains("no message"), "{error}");
    };
    std::thread::scope(|scope| {
        scope.spawn(|| session.request("ask", "null").unwrap_err());
        std::thread::sleep(std::time::Duration::from_millis(100));
        // One request waits for the checker to read when the message comes, one is made after it.
        scope.spawn(fails);
    });
    fails();
}

#[test]
fn chains_flatten_two_spaces_per_level() {
    let link = |text: &str, chain: Vec<Diagnostic>| Diagnostic {
        file_name: None,
        start_position: None,
        end_position: None,
        code: 0,
        category: 1,
        text: text.to_owned(),
        message_chain: chain,
    };
    let d = link(
        "a",
        vec![link("b", vec![link("c", vec![])]), link("d", vec![])],
    );
    assert_eq!(d.flattened_message(), "a\n  b\n    c\n  d");
}

#[test]
fn a_project_is_named_by_its_handle_or_else_its_id() {
    let beta: ProjectResponse =
        serde_json::from_str(r#"{"id": "/p/tsconfig.json", "configFileName": "/p/tsconfig.json"}"#)
            .unwrap();
    assert_eq!(
        (beta.handle, beta.id.as_deref()),
        (None, Some("/p/tsconfig.json"))
    );
    let later: ProjectResponse =
        serde_json::from_str(r#"{"handle": 1, "configFileName": "/p/tsconfig.json"}"#).unwrap();
    assert_eq!(later.handle, Some(1));
}

#[test]
fn relative_path_targets_start_from_the_paths_base() {
    let parsed: ParsedCommandLine = serde_json::from_str(
        r#"{"options": {"paths": {"$lib/*": ["./src/lib/*"]}, "pathsBasePath": "/p"}}"#,
    )
    .unwrap();
    assert_eq!(
        parsed.options.absolute_paths(),
        [("$lib/*".to_owned(), vec![PathBuf::from("/p/./src/lib/*")])]
    );
}

#[test]
fn node_resolution_is_node16_or_nodenext_or_what_module_implies() {
    let resolution = |options: &str| {
        let parsed: ParsedCommandLine =
            serde_json::from_str(&format!(r#"{{"options": {options}}}"#)).unwrap();
        parsed.options.node_resolution()
    };
    assert!(resolution(r#"{"module": 199, "moduleResolution": 99}"#));
    assert!(resolution(r#"{"moduleResolution": 3}"#));
    assert!(resolution(r#"{"module": 100}"#));
    assert!(!resolution(r#"{"module": 199, "moduleResolution": 100}"#));
    assert!(!resolution(r#"{"module": 99}"#));
    assert!(!resolution("{}"));
}
