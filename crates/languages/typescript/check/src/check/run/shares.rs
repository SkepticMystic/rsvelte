//! The check of a project's files, shared out among threads. A project of the checker's API checks
//! with one thread, so each thread asks the same process for a copy of the project, which shares
//! the parsed files with the others and adds its own types.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rsvelte_typescript_api::{DiagnosticKind, Layer, Project, Session};

use super::declared::source_path;
use super::{CheckRequest, untyped};

pub(super) type Found = Vec<rsvelte_typescript_api::Diagnostic>;
/// The modules each import of a document reads, by document.
pub(super) type Modules = Vec<(usize, Vec<Option<PathBuf>>)>;

/// What the threads found in a project.
pub(super) struct Checked {
    /// The program, syntactic and semantic findings.
    pub(super) found: [Found; 3],
    /// The modules each document's imports read, by document, when asked to resolve them.
    pub(super) modules: Modules,
}

/// The documents whose imports the threads resolve.
#[derive(Clone, Copy)]
pub(super) struct Resolving<'r> {
    pub(super) req: &'r CheckRequest<'r>,
    pub(super) paths: &'r [PathBuf],
    /// The documents by path, of which the files checked are some.
    pub(super) index: &'r HashMap<&'r Path, usize>,
    /// The paths of the JavaScript ones, whose imports cannot be untyped.
    pub(super) javascript: &'r HashSet<PathBuf>,
}

/// The project of `config`, which `layer` holds, once for each of `threads` threads; the first is
/// the one `opened` when given.
pub(super) fn open_copies(
    session: &mut Session,
    config: &Path,
    threads: usize,
    opened: Option<Project>,
    layer: &mut Layer,
) -> Result<Vec<Project>, String> {
    // The checker opens a tsconfig once per snapshot, so each copy has a name of its own, which
    // `own_paths` takes back in a finding.
    let text = layer.files[config].clone();
    let names = std::iter::successors(Some(config.to_owned()), |c| Some(source_path(c)));
    let configs: Vec<PathBuf> = names.take(threads).collect();
    (layer.files).extend(configs.iter().map(|config| (config.clone(), text.clone())));
    let unopened: Vec<&Path> = (configs.iter())
        .skip(usize::from(opened.is_some()))
        .map(PathBuf::as_path)
        .collect();
    let mut projects = Vec::from_iter(opened);
    if !unopened.is_empty() {
        // A snapshot opens several copies in little more time than one.
        projects.extend(session.open(&unopened, layer)?);
    }
    Ok(projects)
}

/// The program, syntactic and semantic findings of `files` in the project `projects` are copies
/// of, and the modules their imports read when `resolve` asks. One thread per copy takes shares of
/// the files from `Shares` until none is left; this one also asks for the program and syntactic
/// findings.
pub(super) fn check_shares(
    session: &mut Session,
    projects: &[Project],
    files: &[&Path],
    resolve: Option<Resolving<'_>>,
) -> Result<Checked, String> {
    let (project, copies) = projects
        .split_first()
        .ok_or("the checker opened no project")?;
    let shares = &Shares::new(files, projects.len(), resolve);
    std::thread::scope(|scope| {
        let threads: Vec<_> = (copies.iter())
            .map(|copy| {
                let mut session = session.clone();
                scope.spawn(move || shares.check(&mut session, copy))
            })
            .collect();
        let program = session.diagnostics(project, DiagnosticKind::Program, None)?;
        let syntactic = session.diagnostics(project, DiagnosticKind::Syntactic, Some(files))?;
        let (mut semantic, mut modules) = shares.check(session, project)?;
        for thread in threads {
            let (found, resolved) = thread
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
            semantic.extend(found);
            modules.extend(resolved);
        }
        Ok(Checked {
            found: [program, syntactic, semantic],
            modules,
        })
    })
}

/// The files no thread has taken yet. A thread takes half of its part of what is left, as in
/// factoring scheduling: early shares are large, so few requests are made, and the last are
/// single files, so the threads finish together however long each file takes.
struct Shares<'a> {
    files: &'a [&'a Path],
    /// The threads that take shares.
    threads: usize,
    taken: Mutex<usize>,
    resolve: Option<Resolving<'a>>,
}

impl<'a> Shares<'a> {
    const fn new(files: &'a [&'a Path], threads: usize, resolve: Option<Resolving<'a>>) -> Self {
        Self {
            files,
            threads,
            taken: Mutex::new(0),
            resolve,
        }
    }

    fn take(&self) -> Option<std::ops::Range<usize>> {
        let mut taken = self
            .taken
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let start = *taken;
        let left = self.files.len() - start;
        *taken += left.div_ceil(2 * self.threads);
        let end = *taken;
        drop(taken);
        (left != 0).then_some(start..end)
    }

    /// The semantic and declaration findings of each share `session` takes, and the modules of its
    /// documents' imports when asked.
    fn check(&self, session: &mut Session, project: &Project) -> Result<(Found, Modules), String> {
        let mut found = Vec::new();
        let mut modules = Vec::new();
        while let Some(share) = self.take() {
            let files = &self.files[share];
            found.extend(findings(session, project, files)?);
            if let Some(Resolving {
                req,
                paths,
                index,
                javascript,
            }) = self.resolve
            {
                for &file in files.iter().filter_map(|file| index.get(file)) {
                    let resolved =
                        untyped::modules(req, session, project, paths, file, Some(javascript))?;
                    if !resolved.is_empty() {
                        modules.push((file, resolved));
                    }
                }
            }
        }
        Ok((found, modules))
    }
}

/// The semantic and declaration findings of `files`.
pub(super) fn findings(
    session: &mut Session,
    project: &Project,
    files: &[&Path],
) -> Result<Found, String> {
    let mut found = Vec::new();
    for files in files.chunks(session.most_files()) {
        found.extend(session.diagnostics(project, DiagnosticKind::Semantic, Some(files))?);
        // As `tsc` and the language service, which add them to the semantic findings.
        if project.emit_declarations {
            let kind = DiagnosticKind::Declaration;
            found.extend(session.diagnostics(project, kind, Some(files))?);
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
