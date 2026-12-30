//! A session whose requests stop once nobody waits for the answers.

use crate::Session;

/// Whether nobody waits any more for what a session is asked.
#[derive(Clone)]
pub struct IsUnwanted(pub std::sync::Arc<dyn Fn() -> bool + Send + Sync>);

impl std::fmt::Debug for IsUnwanted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IsUnwanted")
    }
}

impl Session {
    /// Fails each request from now on that `is_unwanted` when it is made, but to free a snapshot;
    /// the session goes on.
    pub fn stop_when(&mut self, is_unwanted: Option<IsUnwanted>) {
        self.is_unwanted = is_unwanted;
    }

    #[must_use]
    pub const fn is_unwanted(&self) -> Option<&IsUnwanted> {
        self.is_unwanted.as_ref()
    }

    /// How many files to ask about at once, so that a session that may stop does so soon.
    #[must_use]
    pub const fn most_files(&self) -> usize {
        if self.is_unwanted.is_some() {
            64
        } else {
            usize::MAX
        }
    }
}
