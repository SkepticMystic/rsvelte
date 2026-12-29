//! The checker's process, which a check leaves for the next one of a host that checks again and
//! again, such as a language server. Each check opens the project anew, so it reads the disk as it
//! is then; the process only saves parsing the files that stayed the same.

use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use rsvelte_typescript_api::Session;

use crate::TypeChecker;
use crate::check::Tsc;
use crate::type_checker::InstalledFile;

/// The checker of a host's last check, for its next one.
#[derive(Clone, Debug, Default)]
pub struct KeptChecker(Arc<Mutex<Keeping>>);

#[derive(Debug, Default)]
struct Keeping {
    /// What the last check ran in, and how many checks have.
    last: Option<(Started, Session, usize)>,
    /// Whether a process that an earlier check started failed in this one.
    failed: bool,
}

/// What a process was started as.
#[derive(Debug, PartialEq, Eq)]
struct Started {
    checker: TypeChecker,
    files: Vec<InstalledFile>,
    directory: PathBuf,
}

/// How many checks one process runs: a checker may keep a little of each, such as tsrs, which grew
/// by 5 MB a check in a project of 1,300 components.
const MOST_CHECKS: usize = 30;

impl KeptChecker {
    /// Whether a check failed in a process that an earlier one started, which says nothing of the
    /// project: the next check starts another. It tells so once.
    #[must_use]
    pub fn take_failure(&self) -> bool {
        std::mem::take(&mut self.lock().failed)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Keeping> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The session of a check, which goes back to where the next check finds it.
#[derive(Debug)]
pub(crate) struct Lent {
    /// `None` only while it drops.
    session: Option<Session>,
    /// Where it goes, if a host keeps it.
    to: Option<(KeptChecker, Started)>,
    /// How many checks it has run before.
    pub(super) checks: usize,
}

impl Tsc {
    /// A session in `directory`: the kept one where the checker would start the same again.
    pub(super) fn session(&self, directory: &Path) -> Result<Lent, String> {
        let to = self.kept.get().and_then(|kept| {
            let started = Started {
                checker: self.checker.clone(),
                // Read before the process starts, so it is never older than these.
                files: self.checker.installed(directory)?,
                directory: directory.to_owned(),
            };
            Some((kept.clone(), started))
        });
        let last = to.as_ref().and_then(|(kept, started)| {
            let last = kept.lock().last.take();
            last.filter(|(last, _, checks)| last == started && *checks < MOST_CHECKS)
        });
        let (session, checks) = match last {
            Some((_, session, checks)) => (session, checks),
            None => (self.checker.session(directory)?, 0),
        };
        Ok(Lent {
            session: Some(session),
            to,
            checks,
        })
    }
}

impl Deref for Lent {
    type Target = Session;

    fn deref(&self) -> &Session {
        self.session.as_ref().expect("a session until it drops")
    }
}

impl DerefMut for Lent {
    fn deref_mut(&mut self) -> &mut Session {
        self.session.as_mut().expect("a session until it drops")
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        if let (Some((to, started)), Some(mut session)) = (self.to.take(), self.session.take()) {
            let mut keeping = to.lock();
            if session.failed() || session.outdate().is_err() {
                keeping.failed = self.checks > 0;
            } else {
                keeping.last = Some((started, session, self.checks + 1));
            }
        }
    }
}
