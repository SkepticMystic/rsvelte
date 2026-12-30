//! The next snapshot of a project whose files change their texts.

use std::collections::BTreeMap;
use std::path::PathBuf;

use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::paths;

use crate::{Layer, Project, Session, Snapshot};

impl Session {
    /// `project` in a snapshot of its own, where the `files` it reads have these texts. The checker
    /// keeps what it built of the others, and does not read the disk again.
    ///
    /// # Errors
    /// The checker fails, or does not say which project it is.
    pub fn update(
        &mut self,
        project: &Project,
        files: BTreeMap<PathBuf, String>,
    ) -> Result<Project, String> {
        let mut w = StructuredDataWriter::new(false);
        w.begin_object()
            .key("snapshot")
            .write_number(project.snapshot)
            .key("changes")
            .begin_object()
            .key("fileNotifications")
            .begin_object()
            .key("changed")
            .begin_array();
        for path in files.keys() {
            w.write_string(&paths::typescript(path));
        }
        w.end_array()
            .end_object()
            .key("fileSystem")
            .begin_object()
            .key("kind")
            .write_string("snapshot")
            .key("snapshot")
            .write_number(project.snapshot)
            .key("files")
            .begin_object()
            .end_object()
            .key("fileSystem");
        let links = Vec::new();
        write_layer(&mut w, &Layer { files, links });
        w.end_object()
            .key("ensurePrograms")
            .write_boolean(true)
            .end_object()
            .end_object();
        let method = "updateSnapshot";
        let response = self.request(method, &w.finish())?;
        let updated: Snapshot = self.decode(method, &response)?;
        // A project that does not change keeps its name.
        let updated_project =
            (updated.projects.iter()).find(|updated| updated.config_file_name == project.config);
        let id = match updated_project {
            None => project.id.clone(),
            Some(updated) => updated.id().ok_or_else(|| {
                let program = &self.process.program;
                format!("{program}: `{method}` named no handle or id")
            })?,
        };
        self.held.push(updated.snapshot);
        Ok(Project {
            snapshot: updated.snapshot,
            id,
            ..project.clone()
        })
    }
}

/// Writes `layer` as the file system of a snapshot.
pub(crate) fn write_layer(w: &mut StructuredDataWriter, layer: &Layer) {
    w.begin_object()
        .key("kind")
        .write_string("layer")
        .key("files")
        .begin_object();
    for (path, text) in &layer.files {
        w.key(&paths::typescript(path)).write_string(text);
    }
    w.end_object().key("symlinks").begin_object();
    for (link, target) in &layer.links {
        w.key(&paths::typescript(link))
            .begin_object()
            .key("target")
            .write_string(&paths::typescript(target))
            .key("host")
            .write_boolean(true)
            .end_object();
    }
    w.end_object().end_object();
}
