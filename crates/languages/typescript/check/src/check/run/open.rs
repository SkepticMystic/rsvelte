//! The project that a check leaves open, for a quick answer about documents whose texts changed
//! since. What else changed is not in the answer, which stands only until the next check opens the
//! project anew.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use rsvelte_typescript_api::{DiagnosticKind, Layer, Project, Session};

use super::mapped::{Faces, write_store};
use super::{CheckRequest, Report, TemporaryDirectory, path_index, shares};
use crate::check::Tsc;

/// An open project, and what the check that opened it read.
#[derive(Debug)]
pub(super) struct OpenProject {
    pub(super) project: Project,
    /// The content mapper's package and its `store`, which the checker reads while it runs.
    #[expect(dead_code, reason = "it removes the directory when it drops")]
    pub(super) support: TemporaryDirectory,
    pub(super) store: PathBuf,
    pub(super) root: PathBuf,
    /// The files that the checker read over the disk.
    pub(super) texts: BTreeMap<PathBuf, String>,
}

impl OpenProject {
    pub(super) fn new(
        project: Project,
        support: TemporaryDirectory,
        (store, root): (PathBuf, &Path),
        layer: Layer,
    ) -> Self {
        Self {
            project,
            support,
            store,
            root: root.to_owned(),
            texts: layer.files,
        }
    }

    /// What `req`, some documents of the project, finds in it.
    ///
    /// # Errors
    /// The checker fails, or the project with their texts does not load one of them.
    pub(super) fn check(
        &self,
        session: &mut Session,
        tsc: &Tsc,
        req: &CheckRequest<'_>,
    ) -> Result<Report, String> {
        let paths: Vec<PathBuf> = (0..req.files.len())
            .map(|i| req.checked_path(&self.root, i))
            .collect();
        let changed: BTreeMap<PathBuf, String> = (paths.iter().enumerate())
            .map(|(i, path)| (path.clone(), req.text(i).to_owned()))
            .filter(|(path, text)| self.texts.get(path) != Some(text))
            .collect();
        let project = if changed.is_empty() {
            self.project.clone()
        } else {
            let store = rsvelte_typescript_content_mapper::changed_beside(&self.store);
            write_store(req, &self.root, &paths, &Faces::new(), &store)?;
            session.update(&self.project, changed)?
        };
        let program: HashSet<PathBuf> = session.source_file_names(&project)?.into_iter().collect();
        if !paths.iter().all(|path| program.contains(path)) {
            return Err("the project does not load a document any more".to_owned());
        }
        let files: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
        let program = session.diagnostics(&project, DiagnosticKind::Program, None)?;
        let syntactic = session.diagnostics(&project, DiagnosticKind::Syntactic, Some(&files))?;
        let semantic = shares::findings(session, &project, &files)?;
        let unloaded = vec![false; paths.len()];
        let found = [program, syntactic, semantic];
        let diagnostics = tsc.findings(req, found, &path_index(&paths), &unloaded, (&[], false))?;
        Ok(Report {
            diagnostics,
            unloaded,
            root: self.root.clone(),
        })
    }
}
