//! Asks the installed TypeScript 7.1 through its API.

use std::path::Path;

use rsvelte_test_harness::NodePackages;
use rsvelte_typescript_api::{DiagnosticKind, IsUnwanted, Layer, Project, Session};

#[test]
fn reports_semantic_diagnostics_with_their_chains_in_utf16() {
    let directory = std::env::temp_dir().join(format!("rsvelte-api-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let directory = rsvelte_kernel::source::paths::canonicalize(&directory).unwrap();
    let file = directory.join("a.ts");
    std::fs::write(
        &file,
        "const s = 'é';\nlet f: (x: number) => string = (x: string) => 1;\n",
    )
    .unwrap();
    let config = directory.join("tsconfig.json");
    std::fs::write(
        &config,
        r#"{"compilerOptions":{"strict":true,"noEmit":true},"files":["a.ts"]}"#,
    )
    .unwrap();
    let (program, _) = NodePackages::locate().type_checker();
    let mut session = Session::start(&program, &[], &directory).unwrap();
    let project = session
        .open(&[&config], &Layer::default())
        .unwrap()
        .remove(0);
    assert_eq!(project.root_files, std::slice::from_ref(&file));
    let found = session
        .diagnostics(&project, DiagnosticKind::Semantic, Some(&[&file]))
        .unwrap();
    session.release(project.snapshot).unwrap();
    drop(session);
    std::fs::remove_dir_all(&directory).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    let d = &found[0];
    assert_eq!(d.code, 2322);
    assert_eq!(d.file_name.as_deref(), Some(file.as_path()));
    assert_eq!(
        d.flattened_message(),
        "Type '(x: string) => number' is not assignable to type '(x: number) => string'.\
         \n  Types of parameters 'x' and 'x' are incompatible.\
         \n    Type 'number' is not assignable to type 'string'."
    );
    // `é` is one UTF-16 unit and two UTF-8 bytes; a position counts UTF-16 units.
    let (start, end) = (d.start_position.unwrap(), d.end_position.unwrap());
    assert_eq!((start.line, start.character, end.character), (1, 4, 5));
}

#[test]
fn a_layer_supplies_files_the_disk_lacks() {
    let directory = rsvelte_kernel::source::paths::canonicalize(std::env::temp_dir()).unwrap();
    let root = directory.join(format!("rsvelte-api-layer-{}", std::process::id()));
    assert!(!root.exists());
    let (config, file) = (root.join("tsconfig.json"), root.join("a.ts"));
    let layer = Layer {
        files: [
            (
                config.clone(),
                r#"{"compilerOptions":{"strict":true}}"#.to_owned(),
            ),
            (file.clone(), "export const n: number = 's';\n".to_owned()),
        ]
        .into(),
        links: Vec::new(),
    };
    let (program, _) = NodePackages::locate().type_checker();
    let mut session = Session::start(&program, &[], &directory).unwrap();
    let project = session.open(&[&config], &layer).unwrap().remove(0);
    assert_eq!(project.root_files, std::slice::from_ref(&file));
    let found = session
        .diagnostics(&project, DiagnosticKind::Semantic, Some(&[&file]))
        .unwrap();
    assert_eq!(found.iter().map(|d| d.code).collect::<Vec<_>>(), [2322]);
}

#[test]
fn a_syntax_error_in_one_file_keeps_the_type_errors_of_another() {
    let directory = rsvelte_kernel::source::paths::canonicalize(std::env::temp_dir()).unwrap();
    let root = directory.join(format!("rsvelte-api-syntax-{}", std::process::id()));
    let (config, broken, typed) = (
        root.join("tsconfig.json"),
        root.join("broken.ts"),
        root.join("typed.ts"),
    );
    let layer = Layer {
        files: [
            (
                config.clone(),
                r#"{"compilerOptions":{"strict":true}}"#.to_owned(),
            ),
            (broken.clone(), "export const = ;\n".to_owned()),
            (typed.clone(), "export const n: number = 's';\n".to_owned()),
        ]
        .into(),
        links: Vec::new(),
    };
    let (program, _) = NodePackages::locate().type_checker();
    let mut session = Session::start(&program, &[], &directory).unwrap();
    let project = session.open(&[&config], &layer).unwrap().remove(0);
    let files = [broken.as_path(), typed.as_path()];
    let codes = |session: &mut Session, kind| {
        session
            .diagnostics(&project, kind, Some(&files))
            .unwrap()
            .iter()
            .map(|d| (d.file_name.clone().unwrap(), d.code))
            .collect::<Vec<_>>()
    };
    let syntactic = codes(&mut session, DiagnosticKind::Syntactic);
    assert!(
        syntactic.iter().all(|(f, _)| *f == broken) && !syntactic.is_empty(),
        "{syntactic:?}"
    );
    // The tsc command line reports no semantic diagnostic once any file has a syntax error.
    let semantic = codes(&mut session, DiagnosticKind::Semantic);
    assert!(semantic.contains(&(typed, 2322)), "{semantic:?}");
}

#[test]
fn clones_ask_for_two_projects_at_once_and_each_reads_its_own_answers() {
    let directory = rsvelte_kernel::source::paths::canonicalize(std::env::temp_dir()).unwrap();
    let root = directory.join(format!("rsvelte-api-clones-{}", std::process::id()));
    let (one, other) = (root.join("one.json"), root.join("other.json"));
    let (number, text) = (root.join("number.ts"), root.join("text.ts"));
    let config = r#"{"compilerOptions":{"strict":true},"files":["number.ts","text.ts"]}"#;
    let layer = Layer {
        files: [
            (one.clone(), config.to_owned()),
            (other.clone(), config.to_owned()),
            (number.clone(), "export const n: number = 's';\n".to_owned()),
            (text.clone(), "export const s: string = n;\n".to_owned()),
        ]
        .into(),
        links: Vec::new(),
    };
    let (program, _) = NodePackages::locate().type_checker();
    let mut session = Session::start(&program, &[], &directory).unwrap();
    let projects = session.open(&[&one, &other], &layer).unwrap();
    let codes = |project: &Project, file: &Path| {
        let mut session = session.clone();
        for _ in 0..50 {
            let found = session
                .diagnostics(project, DiagnosticKind::Semantic, Some(&[file]))
                .unwrap();
            let found: Vec<u32> = found.iter().map(|d| d.code).collect();
            assert_eq!(found, [if file == number { 2322 } else { 2304 }]);
        }
    };
    std::thread::scope(|scope| {
        scope.spawn(|| codes(&projects[0], &number));
        scope.spawn(|| codes(&projects[1], &text));
    });
}

#[test]
fn an_update_changes_the_texts_it_gives_and_keeps_the_rest() {
    let directory = rsvelte_kernel::source::paths::canonicalize(std::env::temp_dir()).unwrap();
    let root = directory.join(format!("rsvelte-api-update-{}", std::process::id()));
    let (config, a, b) = (
        root.join("tsconfig.json"),
        root.join("a.ts"),
        root.join("b.ts"),
    );
    let layer = Layer {
        files: [
            (config.clone(), r#"{"files":["a.ts"]}"#.to_owned()),
            (
                a.clone(),
                "import { b } from './b'; const n: number = b;".to_owned(),
            ),
            (b.clone(), "export const b = 1;".to_owned()),
        ]
        .into(),
        links: Vec::new(),
    };
    let (program, _) = NodePackages::locate().type_checker();
    let mut session = Session::start(&program, &[], &directory).unwrap();
    let mut project = session.open(&[&config], &layer).unwrap().remove(0);
    for (text, found) in [
        ("export const b = '1';", vec![2322]),
        ("export const c = 1;", vec![2305]),
        ("export const b = 1;", vec![]),
    ] {
        let before = project.snapshot;
        let files = [(b.clone(), text.to_owned())].into();
        project = session.update(&project, files).unwrap();
        session.release(before).unwrap();
        let diagnostics = session
            .diagnostics(&project, DiagnosticKind::Semantic, Some(&[&a]))
            .unwrap();
        let codes: Vec<u32> = diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(codes, found, "{text}");
        assert!(session.source_file_names(&project).unwrap().contains(&b));
    }
}

#[test]
fn a_session_that_stops_frees_its_snapshots() {
    let directory = rsvelte_kernel::source::paths::canonicalize(std::env::temp_dir()).unwrap();
    let root = directory.join(format!("rsvelte-api-stops-{}", std::process::id()));
    let config = root.join("tsconfig.json");
    let layer = Layer {
        files: [
            (config.clone(), r#"{"files":["a.ts"]}"#.to_owned()),
            (root.join("a.ts"), "export const a = 1;".to_owned()),
        ]
        .into(),
        links: Vec::new(),
    };
    let (program, _) = NodePackages::locate().type_checker();
    let mut session = Session::start(&program, &[], &directory).unwrap();
    let project = session.open(&[&config], &layer).unwrap().remove(0);
    session.stop_when(Some(IsUnwanted(std::sync::Arc::new(|| true))));
    session.source_file_names(&project).unwrap_err();
    session.release(project.snapshot).unwrap();
    session.stop_when(None);
    assert!(!session.failed());
    // The checker does not know the snapshot any more.
    session.source_file_names(&project).unwrap_err();
}
