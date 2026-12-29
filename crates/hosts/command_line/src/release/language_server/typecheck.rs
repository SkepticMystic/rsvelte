//! The type check of `rsvelte typecheck`, run in each workspace folder on the editor's texts.
//! After a change and a pause, the folder's project is checked again, and the editor gets the
//! errors of every file of it, as `rsvelte typecheck` prints them. Each check reads the disk again,
//! so nothing has to notice what changed there; only the checker's process stays. The errors of the
//! open documents come before that, from the project as the last check read it.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use oxc_language_server::uri_utils::{file_path_to_uri, uri_to_file_path};
use rsvelte_kernel::computation::pipeline::DocumentResult;
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::diagnostics::{Diagnostic as Found, Severity};
use rsvelte_kernel::source::document::Document;
use rsvelte_typescript_check::{KeptChecker, KeptCheckers};
use tokio::sync::Notify;
use tokio::time::{Instant, timeout, timeout_at};
use tower_lsp_server::gen_lsp_types::{
    Code, Diagnostic, DiagnosticSeverity, DidChangeTextDocumentParams, DidChangeWatchedFilesParams,
    DidCloseTextDocumentParams, DidOpenTextDocumentParams, DidSaveTextDocumentParams,
    InitializeParams, InitializeResult, InitializedParams, Message, MessageType,
    TextDocumentContentChangeEvent, Uri,
};
use tower_lsp_server::jsonrpc::Result;
use tower_lsp_server::{Client, LanguageServer};

use super::super::TYPECHECK;
use super::folders::{Folder, folders, real};
use super::plugins::{Current, Level, Plugins};
use crate::commands::typecheck::{self, Checked};
use crate::configuration;

/// How long nothing changes before a check, so that typing checks once, not once per key.
const PAUSE: Duration = Duration::from_millis(200);
/// How long nothing changes after the open documents are checked and before the rest of the
/// project is, which takes many times longer.
const REST: Duration = Duration::from_millis(500);
/// How long after the first change a check begins, or goes on, though changes go on.
const LONGEST: Duration = Duration::from_secs(5);

pub(super) struct TypeCheck {
    client: Client,
    state: Arc<State>,
    plugins: Current,
}

#[derive(Default)]
pub(super) struct State {
    folders: Mutex<Vec<Folder>>,
    /// The editor's text of each open document, by the document's real path, with its URI.
    open: Mutex<Open>,
    /// The errors of each file that has any in the editor now.
    shown: Mutex<HashMap<Uri, Vec<Diagnostic>>>,
    changed: Notify,
    /// Whether something changed since the last check read the texts.
    is_old: AtomicBool,
    /// The checks have stopped, with nothing left of them on the disk.
    ended: Notify,
    /// The editor asked the server to shut down, so no check is wanted.
    stopped: AtomicBool,
}

impl State {
    fn change(&self) {
        self.is_old.store(true, Ordering::Relaxed);
        self.changed.notify_one();
    }

    fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
        self.change();
    }

    /// Stops the checks, and waits until nothing of them is left on the disk: the process ends
    /// soon, and with it what removes their files. A checker that hangs, or opens a project, does
    /// not keep the editor waiting.
    pub(super) async fn end(&self) {
        self.stop();
        drop(timeout(PAUSE, self.ended.notified()).await);
    }
}

/// The editor's texts of the open documents by their real paths, each with its URI.
type Open = HashMap<PathBuf, (Uri, String)>;
/// The errors of files by their paths, each with the URI the editor knows it by.
type Errors = HashMap<PathBuf, (Uri, Vec<Diagnostic>)>;

impl TypeCheck {
    pub(super) const fn new(client: Client, plugins: Current, state: Arc<State>) -> Self {
        Self {
            client,
            state,
            plugins,
        }
    }

    /// Has the next check publish every error again: an editor may drop those of a file with a
    /// document that opens or closes, also under another spelling of its URI.
    fn show_again(&self) {
        (lock(&self.state.shown).values_mut()).for_each(Vec::clear);
    }

    fn edited(&self, uri: &Uri, text: Option<String>) {
        let Some(path) = uri_to_file_path(uri).and_then(|path| real(&path)) else {
            return;
        };
        let mut open = lock(&self.state.open);
        match text {
            Some(text) => {
                open.insert(path, (uri.clone(), text));
            }
            None => {
                open.remove(&path);
            }
        }
        drop(open);
        self.state.change();
    }
}

impl LanguageServer for TypeCheck {
    fn initialize(
        &self,
        #[expect(
            deprecated,
            reason = "a client without workspace folders sends only its root"
        )]
        InitializeParams {
            root_uri,
            workspace_folders_initialize_params: folder_parameters,
            ..
        }: InitializeParams,
    ) -> impl Future<Output = Result<InitializeResult>> + Send {
        *lock(&self.state.folders) = folders(
            root_uri.as_ref(),
            folder_parameters.workspace_folders.as_ref(),
        );
        // The router answers the editor with the lint's capabilities.
        std::future::ready(Ok(InitializeResult::default()))
    }

    async fn initialized(&self, _: InitializedParams) {
        let (client, state) = (self.client.clone(), Arc::clone(&self.state));
        let plugins = self.plugins.clone();
        tokio::spawn(async move {
            check_until_stopped(&client, &state, plugins).await;
            state.ended.notify_one();
        });
        self.state.change();
    }

    fn shutdown(&self) -> impl Future<Output = Result<()>> + Send {
        self.state.stop();
        std::future::ready(Ok(()))
    }

    async fn did_open(
        &self,
        DidOpenTextDocumentParams { text_document }: DidOpenTextDocumentParams,
    ) {
        self.show_again();
        self.edited(&text_document.uri, Some(text_document.text));
    }

    fn did_change(
        &self,
        DidChangeTextDocumentParams {
            text_document,
            content_changes,
        }: DidChangeTextDocumentParams,
    ) -> impl Future<Output = ()> + Send {
        // The lint takes the whole text on each change, and so does this check.
        if let Some(TextDocumentContentChangeEvent::TextDocumentContentChangeWholeDocument(
            change,
        )) = content_changes.into_iter().last()
        {
            let uri = &text_document.text_document_identifier.uri;
            self.edited(uri, Some(change.text));
        }
        std::future::ready(())
    }

    async fn did_save(&self, _: DidSaveTextDocumentParams) {
        self.state.change();
    }

    async fn did_close(
        &self,
        DidCloseTextDocumentParams { text_document }: DidCloseTextDocumentParams,
    ) {
        self.show_again();
        // The file's text on the disk counts again.
        self.edited(&text_document.uri, None);
    }

    async fn did_change_watched_files(&self, _: DidChangeWatchedFilesParams) {
        self.state.change();
    }
}

/// Checks each folder after each change of a text or a setting, until the editor asks the server
/// to shut down.
async fn check_until_stopped(client: &Client, state: &Arc<State>, mut plugins: Current) {
    let mut projects = Project::all(state);
    // When the first change came that no check of everything has read.
    let mut first = None;
    loop {
        tokio::select! {
            () = state.changed.notified() => {}
            Ok(()) = plugins.changed() => {}
        }
        if state.stopped.load(Ordering::Relaxed) {
            return;
        }
        // A change in the pause joins this check, and the pause starts again.
        let latest = *first.get_or_insert_with(Instant::now) + LONGEST;
        let typing = async {
            while timeout(PAUSE, state.changed.notified()).await.is_ok() {
                if state.stopped.load(Ordering::Relaxed) {
                    break;
                }
            }
        };
        drop(timeout_at(latest, typing).await);
        if state.stopped.load(Ordering::Relaxed) {
            return;
        }
        let texts = Texts::now(state, &mut plugins);
        let has_answer = run(client, &mut projects, texts, |projects, texts| {
            // Of every folder, so that none waits for the whole of another.
            let answers = projects.iter_mut().map(|project| project.check_open(texts));
            answers.fold(false, std::ops::BitOr::bitor)
        })
        .await;
        let rest = latest.min(Instant::now() + REST);
        if has_answer
            && Instant::now() < rest
            && timeout_at(rest, state.changed.notified()).await.is_ok()
        {
            // For the next check.
            state.changed.notify_one();
            continue;
        }
        if state.stopped.load(Ordering::Relaxed) {
            return;
        }
        // Where nothing answers in the meantime, a check goes on, as it is the only answer.
        let latest = if has_answer { latest } else { Instant::now() };
        let texts = Texts::now(state, &mut plugins);
        let is_done = run(client, &mut projects, texts, move |projects, texts| {
            (projects.iter_mut()).all(|project| project.check(texts, latest))
        })
        .await;
        if is_done {
            first = None;
        }
    }
}

/// Runs `check` on a thread that it may block, and publishes the errors it changes; false where it
/// panics.
async fn run(
    client: &Client,
    projects: &mut Vec<Project>,
    texts: Texts,
    check: impl FnOnce(&mut [Project], &Texts) -> bool + Send + 'static,
) -> bool {
    let state = Arc::clone(&texts.state);
    let mut taken = std::mem::take(projects);
    let checked = tokio::task::spawn_blocking(move || (check(&mut taken, &texts), taken)).await;
    let is_done = match checked {
        Ok((is_done, checked)) => {
            *projects = checked;
            is_done
        }
        Err(panic) => {
            let message = format!("rsvelte typecheck panicked: {panic}");
            client.log_message(MessageType::Error, message).await;
            *projects = Project::all(&state);
            return false;
        }
    };
    let mut now = HashMap::new();
    for project in projects {
        if let Some(error) = project.error.take() {
            let message = format!("rsvelte typecheck: {error}");
            client.log_message(MessageType::Warning, message).await;
        }
        // Of a file in two folders, the errors of the later one count.
        now.extend(project.found.values().cloned());
    }
    publish(client, &state, now).await;
    is_done
}

/// What a check reads of the editor.
struct Texts {
    state: Arc<State>,
    open: Open,
    plugins: Arc<Plugins>,
}

impl Texts {
    fn now(state: &Arc<State>, plugins: &mut Current) -> Self {
        state.is_old.store(false, Ordering::Relaxed);
        Self {
            state: Arc::clone(state),
            open: lock(&state.open).clone(),
            plugins: Arc::clone(&plugins.borrow_and_update()),
        }
    }

    fn of(&self, path: &Path) -> Option<String> {
        self.open.get(&real(path)?).map(|(_, text)| text.clone())
    }

    /// Replaces the errors in `found` of each document of `results`, which is in `folder`.
    fn add(&self, folder: &Folder, results: Vec<(Document, DocumentResult)>, found: &mut Errors) {
        for (document, result) in results {
            let path = document.file_path();
            let component = path.extension().is_some_and(|e| e == "svelte");
            let diagnostics: Vec<_> = (result.outputs.iter())
                .flat_map(|(_, output)| {
                    (output.diagnostics.iter())
                        .chain(output.findings.iter().map(|finding| &finding.diagnostic))
                })
                .filter_map(|d| {
                    let severity = if component {
                        shown_as(d, &self.plugins)?
                    } else {
                        d.severity
                    };
                    Some(diagnostic(&document.text, d, severity))
                })
                .chain(result.panic.as_deref().map(panicked))
                .collect();
            found.remove(path);
            if !diagnostics.is_empty()
                && let Some(uri) = uri_of(path, folder, &self.open)
            {
                found.insert(path.to_owned(), (uri, diagnostics));
            }
        }
    }
}

/// The project of a workspace folder, and what one check leaves for the next.
struct Project {
    folder: Folder,
    checker: KeptChecker,
    /// The last check's configuration, and the files it checked.
    last: Option<(Registry, HashSet<PathBuf>)>,
    /// The errors of each file that has any.
    found: Errors,
    /// Why the last check could not run.
    error: Option<String>,
}

impl Project {
    fn all(state: &State) -> Vec<Self> {
        let new = |folder: &Folder| Self {
            folder: folder.clone(),
            checker: KeptChecker::default(),
            last: None,
            found: Errors::new(),
            error: None,
        };
        lock(&state.folders).iter().map(new).collect()
    }

    /// Checks the open documents in the project as the last check read it; whether that answers.
    fn check_open(&mut self, texts: &Texts) -> bool {
        let Some((reg, files)) = &self.last else {
            return false;
        };
        let open: Vec<PathBuf> = (texts.open.keys())
            .filter(|path| files.contains(*path))
            .cloned()
            .collect();
        if open.is_empty() {
            return false;
        }
        let check = || typecheck::check_files(reg, open, TYPECHECK, &|path| texts.of(path));
        let Some(Ok(results)) = self.checker.part(check) else {
            return false;
        };
        texts.add(&self.folder, results, &mut self.found);
        true
    }

    /// Checks the project as `rsvelte typecheck` run in the folder does; false where a change
    /// before `latest` stopped that.
    fn check(&mut self, texts: &Texts, latest: Instant) -> bool {
        let is_stopped = Arc::<AtomicBool>::default();
        self.checker.stop_when({
            let (state, is_stopped) = (Arc::clone(&texts.state), Arc::clone(&is_stopped));
            move || {
                let is_unwanted = state.stopped.load(Ordering::Relaxed)
                    || state.is_old.load(Ordering::Relaxed) && Instant::now() < latest;
                is_stopped.fetch_or(is_unwanted, Ordering::Relaxed);
                is_unwanted
            }
        });
        let checked = self.read(texts);
        if is_stopped.load(Ordering::Relaxed) {
            return false;
        }
        (self.last, self.found) = match checked {
            Ok((reg, files, found)) => {
                // The listing of a project without files holds the checker until it drops.
                ((!files.is_empty()).then_some((reg, files)), found)
            }
            Err(error) => {
                self.error = Some(error);
                (None, Errors::new())
            }
        };
        true
    }

    /// The configuration as it is now, the files it checks, and the errors of each that has any,
    /// as `rsvelte typecheck` run in the folder finds them in the editor's texts.
    fn read(&self, texts: &Texts) -> std::result::Result<Read, String> {
        let installation = super::super::installation(TYPECHECK);
        let (reg, _) = crate::configured_registry(
            &configuration::Options::default(),
            &[],
            installation,
            &self.folder.given,
        )?;
        for keeps in reg.contributions::<KeptCheckers>() {
            keeps.get_or_init(|| self.checker.clone());
        }
        let run = || typecheck::check(&reg, TYPECHECK, &|path| texts.of(path));
        let checked = run();
        let checked = if self.checker.take_failure() {
            run()
        } else {
            checked
        };
        let mut files = HashSet::new();
        let mut found = Errors::new();
        match checked? {
            Checked::Files(results) => {
                files = (results.iter())
                    .map(|(document, _)| document.file_path().to_owned())
                    .collect();
                texts.add(&self.folder, results, &mut found);
            }
            Checked::Problems(problems) => {
                for (path, problem) in problems {
                    let text = std::fs::read_to_string(&path)
                        .map_err(|e| format!("{}: {e}", path.display()))?;
                    if let Some(uri) = uri_of(&path, &self.folder, &texts.open) {
                        let (_, found) = found.entry(path).or_insert_with(|| (uri, Vec::new()));
                        found.push(diagnostic(&text, &problem, problem.severity));
                    }
                }
            }
        }
        Ok((reg, files, found))
    }
}

type Read = (Registry, HashSet<PathBuf>, Errors);

/// Publishes the errors that there are `now` where the editor does not show them yet.
async fn publish(client: &Client, state: &State, now: HashMap<Uri, Vec<Diagnostic>>) {
    let changes = {
        let mut shown = lock(&state.shown);
        let cleared: Vec<_> = (shown.keys())
            .filter(|uri| !now.contains_key(*uri))
            .map(|uri| (uri.clone(), Vec::new()))
            .collect();
        // The editor still has those that are the same, which are most of a large project's.
        let changed: Vec<_> = (now.iter())
            .filter(|(uri, found)| shown.get(*uri) != Some(found))
            .map(|(uri, found)| (uri.clone(), found.clone()))
            .collect();
        *shown = now;
        drop(shown);
        [cleared, changed]
    };
    // The cleared first, since an editor may show two spellings of a file's URI in one place.
    for mut files in changes {
        // In the same order each time, so an editor's list does not shuffle.
        files.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
        for (uri, diagnostics) in files {
            client.publish_diagnostics(uri, diagnostics, None).await;
        }
    }
}

/// How the editor wants `found` in a component shown, or `None` for not at all.
fn shown_as(found: &Found, plugins: &Plugins) -> Option<Severity> {
    let (enabled, level) = if found.code.starts_with("TS") {
        (plugins.typescript.diagnostics, None)
    } else if found.code.contains('_') {
        // The compiler's codes have words joined by `_`, and the style sheet's have none.
        let level = plugins.svelte.compiler_warnings.get(&*found.code);
        (plugins.svelte.diagnostics, level)
    } else {
        (plugins.stylesheet.diagnostics, None)
    };
    match level {
        _ if !enabled.enable => None,
        Some(Level::Ignore) if found.severity == Severity::Warning => None,
        Some(Level::Error) => Some(Severity::Error),
        _ => Some(found.severity),
    }
}

/// The URI the editor knows `path` by: an open document's, else the path below the folder as the
/// editor names the folder, else the file's own.
fn uri_of(path: &Path, folder: &Folder, open: &Open) -> Option<Uri> {
    let real = real(path);
    if let Some((uri, _)) = real.as_ref().and_then(|real| open.get(real)) {
        return Some(uri.clone());
    }
    let inside = (real
        .as_deref()
        .unwrap_or(path)
        .strip_prefix(&folder.real)
        .ok())
    .map(|below| folder.given.join(below));
    file_path_to_uri(inside.as_deref().unwrap_or(path))
}

/// `found` in `text`, as the editor places it. TypeScript counts positions after a byte order
/// mark, as an editor does, while a span counts it.
fn diagnostic(text: &str, found: &Found, severity: Severity) -> Diagnostic {
    let after_mark = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mark = (text.len() - after_mark.len()) as u32;
    let lines = super::convert::lines(after_mark);
    let at = |offset: u32| offset.saturating_sub(mark);
    let span = rsvelte_kernel::source::positions::Span::new(
        at(found.span.start_offset),
        at(found.span.end_offset),
    );
    let (source, code) = found
        .code
        .strip_prefix("TS")
        .and_then(|n| n.parse().ok())
        .map_or_else(
            || ("rsvelte", Code::String(found.code.to_string())),
            |n| ("ts", Code::Int(n)),
        );
    Diagnostic {
        range: super::convert::range(&lines, span),
        severity: Some(match severity {
            Severity::Error => DiagnosticSeverity::Error,
            Severity::Warning => DiagnosticSeverity::Warning,
        }),
        code: Some(code),
        source: Some(source.to_owned()),
        message: Message::String(found.message.clone()),
        ..Diagnostic::default()
    }
}

/// The report of a check that panicked on a file, as `rsvelte typecheck` prints it.
fn panicked(panic: &str) -> Diagnostic {
    Diagnostic {
        severity: Some(DiagnosticSeverity::Error),
        source: Some("rsvelte".to_owned()),
        message: Message::String(format!("rsvelte panicked: {panic}")),
        ..Diagnostic::default()
    }
}

/// `path` as the checker names it, by its real path, such as `/private/var` for `/var`.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
