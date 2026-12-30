//! One run of the type checker over a batch of projections: the file layer, the overlay
//! tsconfig and the mapper's store go in, findings located in each document come out.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use base::{BaseProject, base_project, listed_project};
use kept::Lent;
use open::OpenProject;
use overlay::{overlay_roots, tsconfig_json};
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use rsvelte_kernel::performance::measurement;
use rsvelte_kernel::source::paths;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};
use rsvelte_typescript_api::{Layer, Position, Project, Session};
use shares::{Resolving, check_shares, open_copies};
use temporary::TemporaryDirectory;
use untyped::reread::{Rereading, apart};
use untyped::{UntypedDocuments, UntypedImport};

use super::{FileReader, StandIn, Tsc, TypeScriptEnv};
use crate::Import;
use crate::type_checker::{CONTRACT, TypeChecker};

#[derive(Debug)]
pub(crate) struct CheckRequest<'a> {
    /// Each document's path as the user knows it; a relative one is beside the tsconfig.
    pub documents: Vec<String>,
    /// Generated TypeScript, one per document.
    pub files: Vec<&'a str>,
    pub mapped_files: Vec<Option<ContentMappedInput>>,
    /// The extensions of the languages the checker reads through the content mapper, with or
    /// without a document of theirs.
    pub mapped_extensions: BTreeSet<&'static str>,
    /// What the documents' languages add to the project.
    pub env: &'a TypeScriptEnv,
    /// Documents the run does not check, by path, with what an import of each one reads.
    pub stand_ins: Vec<(String, StandIn)>,
    /// Each document's imports.
    pub imports: Vec<Vec<CheckedImport>>,
    /// Whether the text the checker reads of each document is what the disk holds in its file.
    pub on_disk: Vec<bool>,
    /// Whether every document's text came from the disk, not from an editor's unsaved text.
    pub saved: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TypeScriptDiagnostic {
    /// Index into [`CheckRequest::files`].
    pub file: usize,
    pub code: u32,
    /// The message chain, one line per link, indented two spaces per level (as svelte-check and
    /// `ts.flattenDiagnosticMessageText(…, "\n")` render it).
    pub message: String,
    /// Byte range in the input: original for content-mapped files, generated otherwise. `None`
    /// in code a content mapper synthesized, which no source range explains.
    pub span: Option<Span>,
    /// Where a finding in code a content mapper synthesized starts in the text it generated.
    pub synthesized: Option<Position>,
    /// A syntax error, which TypeScript reports before the other findings of a file.
    pub syntactic: bool,
}

/// A run's findings, and the directory of its project.
#[derive(Debug)]
pub(crate) struct Report {
    pub diagnostics: Vec<TypeScriptDiagnostic>,
    /// Whether TypeScript loads no document of this index, so svelte-check does not report it.
    pub unloaded: Vec<bool>,
    /// The tsconfig's directory, or the current one: a real path.
    pub root: PathBuf,
}

/// The directory beside each project root that holds the files rsvelte adds, such as the
/// declarations. It exists only in the checker's file layer.
const OVERLAY: &str = ".rsvelte";
/// The tsconfig the checker checks, which extends the project's. It and every other tsconfig
/// rsvelte adds sit beside the project's, since TypeScript reads `${configDir}` and the default
/// `rootDir` as the directory of the tsconfig it opens.
const OVERLAY_CONFIG: &str = ".rsvelte.tsconfig.json";
const MAPPER_PACKAGE: &str = "rsvelte-content-mapper";

impl Tsc {
    /// # Errors
    ///
    /// A message if the projections cannot be written, the checker cannot run, or it reports a
    /// diagnostic outside every document.
    pub(crate) fn check(&self, req: &CheckRequest<'_>) -> Result<Report, String> {
        if req.env.content_mapper.is_none() && req.mapped_files.iter().any(Option::is_some) {
            return Err("content-mapped inputs require a mapper executable".into());
        }
        if let Some(found) = self.check_part(req) {
            return found;
        }
        // Only what the mapper process reads is on the disk: its package and the projections.
        let listed = (self.listed.lock())
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        self.check_with(TemporaryDirectory::new("rsvelte-tsc")?, req, listed)
    }

    /// The tsconfig, and where a document with a relative path is: beside the tsconfig, else in
    /// the current directory, as the command line resolves it. The checker names files by their
    /// real path, such as `/private/var` for `/var`, so both are real paths.
    fn root(&self) -> Result<(Option<PathBuf>, PathBuf), String> {
        let real = |p: &Path| paths::canonicalize(p).map_err(|e| format!("{}: {e}", p.display()));
        match &self.tsconfig {
            Some(config) => {
                let config = real(config)?;
                let root = config.parent().map(Path::to_owned);
                Ok((Some(config), root.ok_or("a tsconfig has a directory")?))
            }
            None => Ok((
                None,
                real(&std::env::current_dir().map_err(|e| e.to_string())?)?,
            )),
        }
    }

    /// The check, which reads of the project what `listed` knows.
    fn check_with(
        &self,
        support: TemporaryDirectory,
        req: &CheckRequest<'_>,
        listed: Option<Listed>,
    ) -> Result<Report, String> {
        let (base, root) = self.root()?;
        let paths: Vec<PathBuf> = (0..req.files.len())
            .map(|i| req.checked_path(&root, i))
            .collect();
        let overlay = root.join(OVERLAY);
        let (mut layer, store, declarations) = layer(req, &support.path, &root, &overlay, &paths)?;
        let failed = |e: String| format!("{e}; rsvelte needs {CONTRACT}");
        let _p = measurement::phase("ts.tsc");
        let javascript = untyped::javascript_documents(req, &root, &paths);
        let (mut session, left, mut own) = self
            .own_project(
                (req, listed),
                (base.as_deref(), &root),
                (&overlay, &store),
                (&javascript, &paths),
                &mut layer,
            )
            .map_err(failed)?;
        let mut documents = UntypedDocuments {
            kind: own.untyped,
            javascript,
            external: std::mem::take(&mut own.selected.external),
        };
        let paths = apart(req, paths, &mut documents, &mut layer);
        let (roots, adds_roots) =
            overlay_roots(req, (&root, &paths), &mut own, declarations, &mut layer);
        let unmapped = |roots: &[PathBuf]| tsconfig_json(base.as_deref(), req, &own, roots, None);
        let rereading = Rereading {
            req,
            root: &root,
            paths: &paths,
            overlay: &overlay,
            probed: (&roots, &req.mapped_extensions),
            config: &unmapped,
        };
        // Where the selection resolved the imports, one check does.
        let resolved = own.modules.as_ref();
        let mut reading =
            (rereading.read(&mut session, &mut layer, resolved, &mut documents)).map_err(failed)?;
        let store = if reading.faces.is_empty() {
            store
        } else {
            rereading.write(&reading.faces, (&store, 1))?
        };
        let config = root.join(OVERLAY_CONFIG);
        let mapped = |store| tsconfig_json(base.as_deref(), req, &own, &roots, Some(store));
        layer.files.insert(config.clone(), mapped(&store));
        let mut files: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
        // Where an import of JavaScript may be untyped, the checker resolves each import.
        let index = path_index(&paths);
        let resolve = (resolved.is_none() && documents.any()).then_some(Resolving {
            req,
            paths: &paths,
            index: &index,
            javascript: &documents.javascript,
        });
        let threads = self.threads(paths.len());
        let left = left.filter(|_| {
            !(adds_roots || own.script_modules || resolve.is_some())
                && reading.faces.is_empty()
                && req.env.paths.is_empty()
                && as_on_disk(req, (&root, &paths), &layer, &config)
        });
        let mut projects =
            open_copies(&mut session, &config, threads, left, &mut layer).map_err(failed)?;
        if own.selected.listed || !reading.faces.is_empty() {
            let program = keep_loaded(&mut session, &projects, &mut files).map_err(failed)?;
            if own.selected.listed
                && !as_listed(req.env, &program, &paths, (&roots, &own.selected.reached))
            {
                drop(session);
                return self.check_with(support, req, None);
            }
        }
        let mut checked = check_shares(&mut session, &projects, &files, resolve).map_err(failed)?;
        if resolve.is_some() {
            let modules = Some(&checked.modules);
            let known = (rereading.read(&mut session, &mut layer, modules, &mut documents))
                .map_err(failed)?;
            // Where the modules change what an import reads, the files are checked again.
            if known.faces != reading.faces {
                let store = rereading.write(&known.faces, (&store, 2))?;
                let again = (config.as_path(), mapped(&store));
                (projects, checked.found) =
                    check_again(&mut session, again, &projects, &mut files, &mut layer)
                        .map_err(failed)?;
            }
            reading = known;
        }
        let unloaded = unloaded(&paths, &files, &documents.external);
        let untyped = (reading.untyped.as_slice(), own.reports_untyped);
        let diagnostics = self.findings(req, checked.found, &index, &unloaded, untyped)?;
        // Where an import may be untyped, a text decides more than what its own file says.
        let is_open = base.is_some() && session.is_kept() && !documents.any();
        let project = is_open.then(|| projects.swap_remove(0));
        session.open = project.map(|p| OpenProject::new(p, support, (store, &root), layer));
        Ok(Report {
            diagnostics,
            unloaded,
            root,
        })
    }

    /// The checker's session, with what listing the project's files left of it, and the
    /// project's own root files, as its tsconfig `base` selects them, components included, which
    /// the overlay keeps.
    fn own_project(
        &self,
        (req, listed): (&CheckRequest<'_>, Option<Listed>),
        (base, root): (Option<&Path>, &Path),
        overlay: (&Path, &Path),
        (javascript, paths): (&HashSet<PathBuf>, &[PathBuf]),
        layer: &mut Layer,
    ) -> Result<(Lent, Option<Project>, BaseProject), String> {
        let (mut session, known) = match listed {
            Some(Listed { session, known }) => (session, known),
            None => (self.session(root)?, None),
        };
        // Where no document is mapped, the listing's project is the tsconfig's own.
        let unmapped = req.mapped_files.iter().all(Option::is_none) && req.stand_ins.is_empty();
        let known = match (known, base) {
            (Some(Known::Base(own, check)), Some(_)) if unmapped => {
                return Ok((session, Some(check), own));
            }
            // An import that the listing did not read may reach a component of a package.
            (Some(Known::Selection(project, started)), Some(base))
                if req.unchanged_since(started, root, base) =>
            {
                let snapshot = project.snapshot;
                let own = listed_project(
                    &mut session,
                    base,
                    req,
                    overlay.0,
                    javascript,
                    project,
                    layer,
                )?;
                session.release(snapshot)?;
                own
            }
            (Some(Known::Base(_, project) | Known::Selection(project, _)), _) => {
                session.release(project.snapshot)?;
                None
            }
            (None, _) => None,
        };
        let own = match known {
            Some(own) => own,
            None => base_project(&mut session, base, req, overlay, javascript, paths, layer)?,
        };
        Ok((session, None, own))
    }

    /// The errors of what a check found, at the lines of the documents `index` names, with what
    /// TypeScript says of each `untyped` import where TS7016 is `reported`, but none in a document
    /// TypeScript does not load.
    fn findings(
        &self,
        req: &CheckRequest<'_>,
        [program, syntactic, semantic]: [shares::Found; 3],
        index: &HashMap<&Path, usize>,
        unloaded: &[bool],
        (untyped, reported): (&[UntypedImport<'_>], bool),
    ) -> Result<Vec<TypeScriptDiagnostic>, String> {
        let lines: Vec<LineIndex> = (0..req.files.len())
            .map(|i| LineIndex::with_breaks(req.text(i), LineBreaks::Ecmascript))
            .collect();
        program
            .into_iter()
            .map(|d| (false, d))
            .chain(syntactic.into_iter().map(|d| (true, d)))
            .chain(semantic.into_iter().map(|d| (false, d)))
            // The command line reports errors only; svelte-check's errors are the oracle. A root
            // TypeScript does not find is a warning of the tsconfig in svelte-check, which checks
            // the rest.
            .filter(|(_, d)| d.is_error() && !(d.file_name.is_none() && d.code == FILE_NOT_FOUND))
            .map(|(syntactic, d)| {
                located(&d, index, &lines, syntactic).ok_or_else(|| unlocated(&self.checker, &d))
            })
            .filter(|found| {
                !found.as_ref().is_ok_and(|found| {
                    unloaded[found.file] || untyped::hides(found, (untyped, reported), req)
                })
            })
            .map(|found| {
                let found = untyped::augmented(found?, untyped);
                Ok(TypeScriptDiagnostic {
                    message: declared::own_paths(found.message),
                    ..found
                })
            })
            .chain(
                untyped
                    .iter()
                    .filter(|import| reported && !unloaded[import.file] && !import.silenced(req))
                    .filter_map(|import| import.finding().map(Ok)),
            )
            .collect()
    }

    /// How many threads share `files` documents: as many as asked, else one per
    /// `FILES_PER_THREAD`, at most `MOST_THREADS` and the CPUs.
    fn threads(&self, files: usize) -> usize {
        // Another copy costs more than it saves where a host checks again and again, as an editor
        // waits only for the open documents.
        if self.kept.get().is_some() {
            return 1;
        }
        let chosen = self.processes.map_or_else(
            || {
                let cpus = std::thread::available_parallelism().map_or(1, usize::from);
                (files.div_ceil(FILES_PER_THREAD))
                    .min(MOST_THREADS)
                    .min(cpus)
            },
            usize::from,
        );
        chosen.clamp(1, files.max(1))
    }
}

/// As many copies of the project that `text` at `config` describes as `first` are, which they
/// replace, and what a check of `files` finds in them; `files` keeps those their program loads.
fn check_again(
    session: &mut Session,
    (config, text): (&Path, String),
    first: &[Project],
    files: &mut Vec<&Path>,
    layer: &mut Layer,
) -> Result<(Vec<Project>, [shares::Found; 3]), String> {
    layer.files.insert(config.to_owned(), text);
    let again = open_copies(session, config, first.len(), None, layer)?;
    // One snapshot holds the copies. It frees its types only after the next one has taken over the
    // parsed files.
    if let Some(first) = first.first() {
        session.release(first.snapshot)?;
    }
    keep_loaded(session, &again, files)?;
    let checked = check_shares(session, &again, files, None)?;
    Ok((again, checked.found))
}

/// Whether the checker reads every file of `layer` but `config` as the disk holds it, as it reads
/// a file the layer does not hold. Only the files that are not documents the host read from the
/// disk are read again.
fn as_on_disk(
    req: &CheckRequest<'_>,
    (root, paths): (&Path, &[PathBuf]),
    layer: &Layer,
    config: &Path,
) -> bool {
    let read: HashSet<&Path> = (0..paths.len())
        .filter(|&i| req.checked_as_on_disk(root, i))
        .map(|i| paths[i].as_path())
        .collect();
    let files: Vec<_> = (layer.files.iter())
        .filter(|(path, _)| *path != config && !read.contains(path.as_path()))
        .collect();
    let same = rsvelte_kernel::performance::parallel::map(&files, |(path, text)| {
        std::fs::read(path).is_ok_and(|disk| disk == text.as_bytes())
    });
    same.into_iter().all(|same| same)
}

/// Each thread adds a copy of the project to the checker, so few documents are not worth one more.
const FILES_PER_THREAD: usize = 100;
/// Each copy holds its own types: on two large projects and four CPUs, four took over 20% more
/// memory than two and were at most 0.1 s faster.
const MOST_THREADS: usize = 2;

/// The files the checker reads over the disk: the documents' texts, the stand-ins, the
/// declarations and the content mapper's package, which serves the store it returns. It also
/// returns the declarations' paths.
fn layer(
    req: &CheckRequest<'_>,
    support: &Path,
    root: &Path,
    overlay: &Path,
    paths: &[PathBuf],
) -> Result<(Layer, PathBuf, Vec<PathBuf>), String> {
    let mut layer = Layer {
        files: req.env.replaced.iter().cloned().collect(),
        links: Vec::new(),
    };
    // A document of a replaced file has the replaced text, as the host reads it.
    for (i, path) in paths.iter().enumerate() {
        layer.files.insert(path.clone(), req.text(i).to_owned());
    }
    layer.files.extend(
        req.stand_ins(root)
            .map(|(path, stand_in)| (path, stand_in.text.clone())),
    );
    let store = support.join("projections.json");
    if let Some(binary) = &req.env.content_mapper {
        let package = mapped::write_mapper(req, binary, support, &store, root, paths)?;
        // The overlay tsconfigs, beside the project's, resolve the package from its directory.
        layer
            .links
            .push((root.join("node_modules").join(MAPPER_PACKAGE), package));
    }
    let declarations: Vec<PathBuf> = req
        .env
        .declarations
        .iter()
        .map(|(name, text)| {
            let path = overlay.join(name);
            layer.files.insert(path.clone(), (*text).to_owned());
            path
        })
        .collect();
    Ok((layer, store, declarations))
}

/// What native TypeScript adds to a finding in code a content mapper synthesized.
pub(super) const VIRTUAL_CODE: &str =
    "This location is in virtual code produced by the content mapper";

/// The modules the file at `path` with this `text` names; `reader` reads a file of a language.
fn imports_in(path: &Path, text: &str, reader: Option<FileReader>) -> Vec<Import> {
    if let Some(reader) = reader {
        return (reader.imports)(text);
    }
    let Ok(source_type) = SourceType::from_path(path) else {
        return Vec::new();
    };
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, text, source_type).parse().program;
    crate::imports(&program, text)
}

/// Each document's index by its path, the first of a path given twice.
fn path_index(paths: &[PathBuf]) -> HashMap<&Path, usize> {
    (paths.iter().enumerate().rev())
        .map(|(file, path)| (path.as_path(), file))
        .collect()
}

/// The document and byte range of a diagnostic in the document `index` names, whose texts
/// `lines` index as TypeScript counts lines.
pub(super) fn located(
    d: &rsvelte_typescript_api::Diagnostic,
    index: &HashMap<&Path, usize>,
    lines: &[LineIndex],
    syntactic: bool,
) -> Option<TypeScriptDiagnostic> {
    let file = *index.get(d.file_name.as_deref()?)?;
    let offset = |p: Option<Position>| {
        let p = p?;
        lines[file].offset(p.line + 1, p.character)
    };
    let message = d.flattened_message();
    // A finding in synthesized code carries its position in the generated text, beside this note.
    let synthesized = message.contains(VIRTUAL_CODE);
    let span = offset(d.start_position)
        .zip(offset(d.end_position))
        .filter(|(start, end)| start <= end && !synthesized)
        .map(|(start, end)| Span::new(start, end));
    Some(TypeScriptDiagnostic {
        file,
        code: d.code,
        message,
        span,
        synthesized: d.start_position.filter(|_| synthesized),
        syntactic,
    })
}

/// Per document at `paths`, whether TypeScript does not load it: the check's program holds
/// `loaded`, and `external` are the ones TypeScript would not load. A document the program does
/// not reach at all is one the run was given, which svelte-check checks as a root.
fn unloaded(paths: &[PathBuf], loaded: &[&Path], external: &HashSet<PathBuf>) -> Vec<bool> {
    let loaded: HashSet<&Path> = loaded.iter().copied().collect();
    (paths.iter())
        .map(|path| external.contains(path) || !loaded.contains(path.as_path()))
        .collect()
}

/// The files of the program of `projects`, which are copies of one. It cuts `files` to those: an
/// untyped projection imports nothing, so what only such a document imports is not loaded.
fn keep_loaded(
    session: &mut Session,
    projects: &[Project],
    files: &mut Vec<&Path>,
) -> Result<HashSet<PathBuf>, String> {
    let project = projects.first().ok_or("the checker opened no project")?;
    let program: HashSet<PathBuf> = session.source_file_names(project)?.into_iter().collect();
    files.retain(|file| program.contains(*file));
    Ok(program)
}

/// Whether the check's `program` holds every document, and no component beyond the `roots` and what
/// the listing `reached`. A file that changed since, or that the check projects otherwise than an
/// editor, can drop an import of a document, which then has to be a root, or add one of a
/// component, which may be untyped.
fn as_listed(
    env: &TypeScriptEnv,
    program: &HashSet<PathBuf>,
    paths: &[PathBuf],
    (roots, reached): (&[PathBuf], &HashSet<PathBuf>),
) -> bool {
    let roots: HashSet<&PathBuf> = roots.iter().collect();
    paths.iter().all(|path| program.contains(path))
        && (program.iter())
            .filter(|file| !reached.contains(*file) && !roots.contains(file))
            .all(|file| env.reader(file).is_none())
}

/// `File '{0}' not found.`
const FILE_NOT_FOUND: u32 = 6053;

/// A diagnostic outside every document, such as one in tsconfig.json, fails the whole check.
fn unlocated(checker: &TypeChecker, d: &rsvelte_typescript_api::Diagnostic) -> String {
    let at = d
        .file_name
        .as_ref()
        .map_or_else(String::new, |f| format!("{}: ", f.display()));
    format!(
        "{checker}: {at}error TS{}: {}",
        d.code,
        d.flattened_message()
    )
}

mod base;
mod declared;
mod kept;
mod mapped;
mod open;
mod overlay;
mod package_imports;
mod project;
mod script_module;
mod selection;
mod shares;
mod temporary;
mod untyped;
pub use kept::KeptChecker;
pub(crate) use mapped::ContentMappedInput;
use project::Known;
pub(crate) use project::Listed;
pub(crate) use untyped::{CheckedImport, checked_imports};

#[cfg(test)]
mod tests;
