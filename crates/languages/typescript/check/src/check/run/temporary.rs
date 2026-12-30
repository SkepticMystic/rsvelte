//! The directory of what a check writes on the disk.

use std::hash::{BuildHasher, RandomState};
use std::path::PathBuf;

use rsvelte_kernel::source::paths;

/// A new temporary directory, which is removed on drop. The checker runs what the mapper's package
/// in it names, so no other user can have made it or write in it.
#[derive(Debug)]
pub(super) struct TemporaryDirectory {
    /// Its real path, as the checker names files.
    pub(super) path: PathBuf,
}

impl TemporaryDirectory {
    pub(super) fn new(prefix: &str) -> Result<Self, String> {
        // The keys of a `RandomState` are random.
        let name = RandomState::new().hash_one(std::process::id());
        let parent = std::env::temp_dir();
        // `TMPDIR` may name a directory that nothing has made yet.
        let path = std::fs::create_dir_all(&parent)
            .and_then(|()| paths::canonicalize(&parent))
            .map_err(|e| format!("{}: {e}", parent.display()))?
            .join(format!("{prefix}-{name:016x}"));
        let mut options = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut options, 0o700);
        // Fails where there is one.
        (options.create(&path)).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self { path })
    }
}

impl Drop for TemporaryDirectory {
    fn drop(&mut self) {
        // Best effort: a leftover temporary directory does not affect the result.
        drop(std::fs::remove_dir_all(&self.path));
    }
}

#[cfg(all(test, unix))]
mod tests;
