//! `rsvelte lsp`'s type check after the first: the checker keeps running, and yet reports what a
//! server that starts on the same texts and files reports.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::Scratch;
use crate::language_server::{Client, uri};
use crate::language_server_typecheck::change;
use crate::typecheck::typecheck_config;

pub(crate) const TSCONFIG: &str = r#"{"compilerOptions":{"module":"esnext",
"moduleResolution":"bundler","strict":true,"skipLibCheck":true,"noEmit":true,"allowJs":true,
"types":[]},"include":["src"]}"#;

pub(crate) const APP: &str = "<script lang=\"ts\">\n\timport Part from './Part.svelte';\n\
                   </script>\n<Part a={1} />\n";
pub(crate) const PART: &str = "<script lang=\"ts\">\n\timport { two } from './two';\n\
                    \tlet { a }: { a: number } = $props();\n\tconst n: number = two;\n</script>\n\
                    {a}{n}\n";

/// The configuration of the test checker, with its options as `edit` leaves them.
pub(crate) fn configuration(edit: impl FnOnce(&mut Value)) -> String {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let mut config: Value = serde_json::from_str(&config).expect("JSON");
    edit(&mut config["plugins"]["typescript.check"]);
    config.to_string()
}

pub(crate) fn project(config: &str) -> Scratch {
    Scratch::new(&[
        ("rsvelte.config.json", config),
        ("tsconfig.json", TSCONFIG),
        ("src/App.svelte", APP),
        ("src/Part.svelte", PART),
        ("src/two.ts", "export const two = 2;\n"),
        // What only an import adds to the project.
        (
            "outside/Out.svelte",
            "<script lang=\"ts\">\n\tlet o: string = 1;\n</script>\n{o}\n",
        ),
        LAST,
        (
            MARK,
            "<script module lang=\"ts\">export const mark = 0;</script>\n",
        ),
    ])
}

/// A component that is never open, whose error names the number `MARK` exports. Its URI is the
/// last, so that what a check says of every other file is published before that error.
pub(crate) const LAST: (&str, &str) = (
    "src/zz.svelte",
    "<script lang=\"ts\">\n\timport { mark } from './mark.svelte';\n\
     \tconst m: 0 = mark;\n</script>\n{m}\n",
);
pub(crate) const MARK: &str = "src/mark.svelte";

/// A server, the documents it has open, and the type errors it shows.
pub(crate) struct Editor {
    pub(crate) client: Client,
    root: PathBuf,
    open: BTreeMap<PathBuf, String>,
    version: u64,
    checks: u64,
    shown: BTreeMap<String, Vec<String>>,
}

impl Editor {
    pub(crate) fn start(root: &Path) -> Self {
        Self::start_in(&[root])
    }

    /// An editor of several workspace `folders`, whose first holds the mark of a check.
    pub(crate) fn start_in(folders: &[&Path]) -> Self {
        let root = folders[0];
        Self {
            client: Client::start_in(folders, &["--no-typescript"]),
            root: root.to_owned(),
            open: BTreeMap::new(),
            version: 1,
            checks: 0,
            shown: BTreeMap::new(),
        }
    }

    /// Opens the document at `path` with `text`, or changes the one that is open.
    pub(crate) fn write(&mut self, path: &Path, text: &str) {
        if self.open.insert(path.to_owned(), text.to_owned()).is_none() {
            return self.client.open(path, text);
        }
        self.version += 1;
        change(&mut self.client, path, self.version, text);
    }

    fn save(&mut self, path: &Path) {
        std::fs::write(path, &self.open[path]).expect("save");
        let document = json!({ "textDocument": { "uri": uri(path) } });
        self.client.notify("textDocument/didSave", &document);
    }

    fn close(&mut self, path: &Path) {
        self.open.remove(path);
        let document = json!({ "textDocument": { "uri": uri(path) } });
        self.client.notify("textDocument/didClose", &document);
    }

    pub(crate) fn write_mark(&mut self, value: &str) {
        let text = format!("<script module lang=\"ts\">export const mark = {value};</script>\n");
        self.write(&self.root.join(MARK), &text);
    }

    /// The type errors of each file that has any, once a check has read every text.
    pub(crate) fn errors(&mut self) -> BTreeMap<String, Vec<String>> {
        self.checks += 1;
        let last = self.root.join(LAST.0);
        self.write_mark(&self.checks.to_string());
        let mark = format!("Type '{}' is not", self.checks);
        loop {
            let published = self.client.notification("textDocument/publishDiagnostics");
            let uri = published["uri"].as_str().expect("a URI").to_owned();
            let found = published["diagnostics"].as_array().expect("diagnostics");
            let mut errors: Vec<String> = (found.iter())
                .filter(|found| found["source"] != "oxc")
                .map(Value::to_string)
                .collect();
            errors.sort();
            let done = errors.iter().any(|error| error.contains(&mark));
            self.shown.insert(uri, errors);
            if done {
                break;
            }
        }
        let last = uri(&last);
        (self.shown.iter())
            .filter(|(uri, errors)| **uri != last && !errors.is_empty())
            .map(|(uri, errors)| (uri.clone(), errors.clone()))
            .collect()
    }

    /// The files, by URI, whose type errors the server publishes until it publishes those of
    /// `last`, each with whether it has any.
    pub(crate) fn published_until(&mut self, last: &str) -> Vec<(String, bool)> {
        let mut published = Vec::new();
        loop {
            let next = self.client.notification("textDocument/publishDiagnostics");
            let uri = next["uri"].as_str().expect("a URI").to_owned();
            let errors = next["diagnostics"].as_array().expect("diagnostics");
            let has_errors = errors.iter().any(|error| error["source"] == "ts");
            published.push((uri, has_errors));
            if published.last() == Some(&(last.to_owned(), true)) {
                return published;
            }
        }
    }
}

/// The type errors of a server that starts on what `editor` shows.
fn fresh(editor: &Editor) -> BTreeMap<String, Vec<String>> {
    let mut fresh = Editor::start(&editor.root);
    for (path, text) in &editor.open {
        fresh.write(path, text);
    }
    let errors = fresh.errors();
    fresh.client.exit();
    errors
}

/// A generator of numbers, the same in each run.
struct Random(u64);

impl Random {
    const fn below(&mut self, end: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) as usize % end
    }

    const fn pick<'a, T: ?Sized>(&mut self, from: &[&'a T]) -> &'a T {
        from[self.below(from.len())]
    }
}

/// What an edit adds to a script: errors, texts that do not parse, and imports of a file that is
/// there, that is not, that only this import adds, and that `imports` of the package names.
const LINES: &[&str] = &[
    "",
    "const z: number = 'x';",
    "const z = ",
    "function z(",
    "export const z: Date = 1;",
    "import { more } from './more'; const z: string = more;",
    "import Out from '../outside/Out.svelte'; const z: number = Out;",
    "import { two as z } from '#two'; const y: string = z;",
    "declare global { interface Window { z: number } }",
];

/// One step of a person who works in `editor`, or of another program on its files.
fn step(editor: &mut Editor, random: &mut Random) -> String {
    let path = |file: &str| editor.root.join(file);
    let more = path("src/more.ts");
    let (file, text) = random.pick(&[
        &("src/App.svelte", APP),
        &("src/Part.svelte", PART),
        &("src/two.ts", "export const two = 2;\n"),
    ]);
    let document = path(file);
    let line = random.pick(LINES);
    let text = if let Some((script, markup)) = text.split_once("</script>") {
        format!("{script}{line}\n</script>{markup}")
    } else {
        format!("{text}{line}\n")
    };
    let is_open = editor.open.contains_key(&document);
    let write = |path: &Path, text: &str| std::fs::write(path, text).expect("write");
    match random.below(14) {
        0..6 => editor.write(&document, &text),
        6..8 if is_open => editor.save(&document),
        8 if is_open => editor.close(&document),
        9 if !is_open => write(&document, &text),
        10 => write(&more, "export const more = 1;\n"),
        11 if more.exists() => {
            let renamed = path("src/renamed.ts");
            std::fs::rename(&more, renamed).expect("rename");
        }
        12 => {
            let strict = random.pick(&["true", "false"]);
            let tsconfig = TSCONFIG.replace("\"strict\":true", &format!("\"strict\":{strict}"));
            write(&path("tsconfig.json"), &tsconfig);
        }
        13 => {
            let imports = random.pick(&["{}", r##"{"imports":{"#two":"./src/two.ts"}}"##]);
            write(&path("package.json"), imports);
            let runes = random.pick(&["true", "false"]);
            let config = format!("export default {{ compilerOptions: {{ runes: {runes} }} }};\n");
            write(&path("svelte.config.js"), &config);
        }
        _ => return String::new(),
    }
    format!("{file}: {line}\n")
}

#[test]
fn after_any_edits_the_errors_are_those_of_a_server_that_starts_on_the_same_texts() {
    let root = project(&configuration(|_| ()));
    let mut editor = Editor::start(&root);
    let mut random = Random(5);
    let mut steps = String::new();
    let mut found = 0;
    for _ in 0..16 {
        for _ in 0..3 {
            steps += &step(&mut editor, &mut random);
        }
        let errors = editor.errors();
        found += errors.len();
        assert_eq!(errors, fresh(&editor), "after\n{steps}");
    }
    assert!(found > 16, "the steps make errors: {found}");
    assert_eq!(editor.client.exit(), Some(0));
}

/// [`project`] with a script for a checker, which writes the process of each start to the file
/// returned. Its command names the script from the directory of the tsconfig, where the checker
/// runs and the server does not.
#[cfg(unix)]
fn counted() -> (Scratch, PathBuf) {
    let root = project("{}");
    let starts = root.join("starts.txt");
    std::fs::create_dir_all(root.join("own")).expect("create");
    let tsconfig = TSCONFIG.replace("[\"src\"]", "[\"../src\"]");
    std::fs::write(root.join("own/tsconfig.json"), tsconfig).expect("write");
    let script = root.join("own/checker.sh");
    let config = configuration(|options| {
        let mut command = vec![json!("/bin/sh"), json!("checker.sh")];
        command.append(options["command"].as_array_mut().expect("a command"));
        options["command"] = Value::Array(command);
        options["tsconfig"] = json!("own/tsconfig.json");
    });
    let text = format!("echo $$ >> '{}'; exec \"$@\"\n", starts.display());
    std::fs::write(script, text).expect("write");
    std::fs::write(root.join("rsvelte.config.json"), config).expect("write");
    (root, starts)
}

#[cfg(unix)]
#[test]
fn the_checker_starts_again_only_where_it_is_another_one() {
    let (root, starts) = counted();
    let starts = || {
        std::fs::read_to_string(&starts)
            .expect("read")
            .lines()
            .count()
    };
    let mut editor = Editor::start(&root);
    let (app, part) = (root.join("src/App.svelte"), root.join("src/Part.svelte"));
    assert_eq!(editor.errors().len(), 0);
    let first = starts();
    editor.write(&part, &PART.replace("a: number", "a: string"));
    assert_eq!(editor.errors().keys().collect::<Vec<_>>(), [&uri(&app)]);
    std::fs::write(root.join("src/two.ts"), "export const two = '2';\n").expect("write");
    let found = editor.errors();
    assert_eq!(found.keys().collect::<Vec<_>>(), [&uri(&app), &uri(&part)]);
    assert_eq!(starts(), first);
    // The same text, as a package manager installs a script again.
    let script = root.join("own/checker.sh");
    let text = std::fs::read(&script).expect("read");
    std::fs::rename(&script, root.join("old.sh")).expect("rename");
    std::fs::write(&script, text).expect("write");
    assert_eq!(editor.errors(), found);
    assert!(starts() > first);
    assert_eq!(editor.client.exit(), Some(0));
}

#[cfg(unix)]
#[test]
fn a_kept_checker_that_ends_is_replaced_in_the_same_check() {
    let (root, starts) = counted();
    let mut editor = Editor::start(&root);
    let app = root.join("src/App.svelte");
    editor.write(&app, APP);
    assert_eq!(editor.errors().len(), 0);
    let started = std::fs::read_to_string(&starts).expect("read");
    let end_after = |wait| {
        std::thread::sleep(Duration::from_millis(wait));
        for process in started.lines() {
            // Those that checked beside the first have ended.
            let kill = std::process::Command::new("kill")
                .args(["-9", process])
                .output();
            kill.expect("run kill");
        }
    };
    editor.write(&app, &APP.replace("{1}", "'1'"));
    let errors = std::thread::scope(|scope| {
        // While the project is checked, most likely.
        scope.spawn(|| end_after(1000));
        editor.errors()
    });
    assert_eq!(
        errors.keys().collect::<Vec<_>>(),
        [&uri(&app)],
        "{errors:?}"
    );
    assert_eq!(editor.client.exit(), Some(0));
}

/// A checker holds its whole program, and an editor may have many folders.
#[cfg(unix)]
#[test]
fn the_checker_ends_where_no_document_is_open() {
    let (root, starts) = counted();
    let is_running = || {
        let started = std::fs::read_to_string(&starts).expect("read");
        started.lines().any(|process| {
            let mut kill = std::process::Command::new("kill");
            let asked = kill.args(["-0", process]).output().expect("run kill");
            asked.status.success()
        })
    };
    let mut editor = Editor::start(&root);
    // It is in the folder, but not in the project.
    let other = root.join("other.ts");
    std::fs::write(&other, "").expect("write");
    editor.write(&other, "");
    editor.errors();
    editor.close(&root.join(MARK));
    editor.write(&other, "\n");
    std::thread::sleep(Duration::from_secs(4));
    assert!(is_running());
    editor.close(&other);
    let closed = std::time::Instant::now();
    while is_running() {
        assert!(closed.elapsed() < Duration::from_secs(30), "it stays");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(editor.client.exit(), Some(0));
}

/// A project in `app` of a workspace whose component has `script`, and `files` beside it. Its
/// tsconfig is the workspace's, which extends `base.json`.
fn workspace(script: &str, files: &[(&str, &str)]) -> Scratch {
    let config = configuration(|options| options["tsconfig"] = json!("../tsconfig.json"));
    let base = TSCONFIG.replace(",\"include\":[\"src\"]", "");
    let app = format!("<script lang=\"ts\">\n{script}\n</script>\n");
    let last = format!("app/{}", LAST.0);
    let mark = format!("app/{MARK}");
    let own = [
        ("base.json", base.as_str()),
        (
            "tsconfig.json",
            r#"{"extends":"./base.json","include":["app/src"]}"#,
        ),
        ("app/rsvelte.config.json", &config),
        ("app/src/App.svelte", &app),
        (&last, LAST.1),
        (&mark, ""),
    ];
    Scratch::new(&[&own, files].concat())
}

/// Nothing tells the server what changes on the disk, and no list says where to look.
#[test]
fn each_check_reads_what_changed_anywhere_on_the_disk() {
    type Files<'a> = &'a [(&'a str, &'a str)];
    const DIST: (&str, &str) = (
        "app/node_modules/lib/dist/index.js",
        "export const x = 1;\n",
    );
    const TYPED: (&str, &str) = (
        "app/node_modules/lib/package.json",
        r#"{"name":"lib","types":"dist/index.d.ts"}"#,
    );
    const NUMBER: &str = "export declare const x: number;\n";
    let library = "import { x } from 'lib'; const n: number = x;";
    let cases: [(&str, &str, Files<'_>, (&str, &str)); 7] = [
        (
            "a package is built",
            library,
            &[TYPED, DIST],
            ("app/node_modules/lib/dist/index.d.ts", NUMBER),
        ),
        (
            "the manifest of a package names its types",
            library,
            &[
                (TYPED.0, r#"{"name":"lib","main":"dist/index.js"}"#),
                DIST,
                ("app/node_modules/lib/types.d.ts", NUMBER),
            ],
            (TYPED.0, r#"{"name":"lib","types":"types.d.ts"}"#),
        ),
        (
            "a package that a package names is built",
            library,
            &[
                TYPED,
                (
                    "app/node_modules/lib/dist/index.d.ts",
                    "export * from 'core';\n",
                ),
            ],
            ("app/node_modules/core/index.d.ts", NUMBER),
        ),
        (
            "a file right above the folder",
            "import { env } from '../../env'; env;",
            &[],
            ("env.ts", "export const env = 1;\n"),
        ),
        (
            "a file below the directory of the tsconfig",
            "import { api } from '../../generated/api'; api;",
            &[],
            ("generated/api.ts", "export const api = 1;\n"),
        ),
        (
            "what the tsconfig extends",
            "function f(p) { p; } f;",
            &[],
            (
                "base.json",
                r#"{"compilerOptions":{"strict":false,"module":"esnext",
"moduleResolution":"bundler"}}"#,
            ),
        ),
        (
            "a file with the size and the time it had",
            "import { x } from './x'; const n: number = x;",
            &[("app/src/x.ts", "export const x = '1';\n")],
            ("app/src/x.ts", "export const x = 123;\n"),
        ),
    ];
    let mut stale = Vec::new();
    for (what, script, files, (path, text)) in cases {
        let root = workspace(script, files);
        let mut editor = Editor::start(&root.join("app"));
        let app = uri(&root.join("app/src/App.svelte"));
        assert_eq!(editor.errors().keys().collect::<Vec<_>>(), [&app], "{what}");
        let changed = root.join(path);
        let time = std::fs::metadata(&changed).and_then(|before| before.modified());
        std::fs::create_dir_all(changed.parent().expect("a directory")).expect("create");
        std::fs::write(&changed, text).expect("write");
        if let Ok(time) = time {
            let file = std::fs::File::options().write(true).open(&changed);
            file.and_then(|file| file.set_modified(time)).expect("time");
        }
        if !editor.errors().is_empty() {
            stale.push(what);
        }
        assert_eq!(editor.client.exit(), Some(0));
    }
    assert_eq!(stale, [""; 0]);
}

#[cfg(unix)]
#[test]
fn the_configuration_above_the_link_a_folder_is_opened_through_is_read_again() {
    let loose = TSCONFIG.replace("\"strict\":true", "\"strict\":false");
    let root = Scratch::new(&[
        ("app/tsconfig.json", TSCONFIG),
        ("app/loose.json", &loose),
        ("app/src/Part.svelte", PART),
        ("app/src/two.ts", "export const two = 2;\n"),
        (&format!("app/{}", LAST.0), LAST.1),
        (&format!("app/{MARK}"), ""),
        ("links/rsvelte.config.json", ""),
    ]);
    let config = |tsconfig: &str| {
        let tsconfig = json!(root.join("app").join(tsconfig));
        let config = configuration(|options| options["tsconfig"] = tsconfig);
        std::fs::write(root.join("links/rsvelte.config.json"), config).expect("write");
    };
    std::os::unix::fs::symlink(root.join("app"), root.join("links/app")).expect("link");
    let app = APP.replace("</script>", "\tfunction f(p) { p; } f;\n</script>");
    std::fs::write(root.join("app/src/App.svelte"), app).expect("write");
    config("tsconfig.json");
    let mut editor = Editor::start(&root.join("links/app"));
    assert_eq!(editor.errors().len(), 1);
    config("loose.json");
    assert_eq!(editor.errors(), BTreeMap::new());
    assert_eq!(editor.client.exit(), Some(0));
}
