//! The checker's process, which a check leaves for the next one of a host that checks again and
//! again, such as a language server. Each check opens the project anew, so it reads the disk as it
//! is then; the process only saves parsing the files that stayed the same. The project stays open
//! too, for a quick answer about some of its documents until the next check.

use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use rsvelte_typescript_api::{IsUnwanted, Session};

use super::open::OpenProject;
use super::{CheckRequest, Report};
use crate::TypeChecker;
use crate::check::Tsc;
use crate::type_checker::InstalledFile;

/// The checker of a host's last check, for its next one.
#[derive(Clone, Debug, Default)]
pub struct KeptChecker(Arc<Mutex<Keeping>>);

#[derive(Debug, Default)]
struct Keeping {
    last: Option<Last>,
    /// Whether a process that an earlier check started failed in this one.
    failed: bool,
    is_unwanted: Option<IsUnwanted>,
    /// Whether the check is of a part of the open project, and whether that answers.
    part: Option<bool>,
}

/// What a check leaves.
#[derive(Debug)]
struct Last {
    started: Started,
    session: Session,
    open: Option<OpenProject>,
    /// How many checks the process has run.
    checks: usize,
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

    /// Fails each check from now on soon after what it finds `is_unwanted`. The project that the
    /// check before it left open stays.
    pub fn stop_when(&self, is_unwanted: impl Fn() -> bool + Send + Sync + 'static) {
        self.lock().is_unwanted = Some(IsUnwanted(Arc::new(is_unwanted)));
    }

    /// What `check` returns, which checks some documents of the project that the last check left
    /// open, as if nothing but their texts had changed since; `None` where they may need another
    /// project, or none is open.
    pub fn part<T>(&self, check: impl FnOnce() -> T) -> Option<T> {
        let mut keeping = self.lock();
        keeping.last.as_ref()?.open.as_ref()?;
        keeping.part = Some(true);
        drop(keeping);
        let checked = check();
        let answers = self.lock().part.take();
        (answers == Some(true)).then_some(checked)
    }

    /// Whether the last check left its project open, which [`Self::part`] needs.
    #[must_use]
    pub fn has_project(&self) -> bool {
        (self.lock().last.as_ref()).is_some_and(|last| last.open.is_some())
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
    /// The project that the check leaves open in it.
    pub(super) open: Option<OpenProject>,
    /// The one that the check before it left, which stays only where this one stops.
    before: Option<OpenProject>,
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
        // Taken also where this check leaves nothing, since the next one would find it.
        let last = self.kept.get().and_then(|kept| {
            let mut keeping = kept.lock();
            // What a part of the project ran into, this check does not.
            keeping.failed = false;
            keeping.last.take()
        });
        let is_same = |last: &Last| {
            to.as_ref()
                .is_some_and(|(_, started)| last.started == *started)
        };
        let last = last.filter(|last| is_same(last) && last.checks < MOST_CHECKS);
        let (mut session, before, checks) = match last {
            Some(last) => (last.session, last.open, last.checks),
            None => (self.checker.session(directory)?, None, 0),
        };
        session.stop_when(
            to.as_ref()
                .and_then(|(kept, _)| kept.lock().is_unwanted.clone()),
        );
        Ok(Lent {
            session: Some(session),
            open: None,
            before,
            to,
            checks,
        })
    }

    /// What `req` finds in the open project, where a host asked for a part of it.
    pub(super) fn check_part(&self, req: &CheckRequest<'_>) -> Option<Result<Report, String>> {
        let kept = self.kept.get()?;
        let mut keeping = kept.lock();
        keeping.part?;
        let Last {
            started,
            session,
            open,
            checks,
        } = keeping.last.take()?;
        drop(keeping);
        let open = open?;
        let mut session = Lent {
            session: Some(session),
            open: None,
            before: None,
            to: Some((kept.clone(), started)),
            // Another check of a few documents does not count.
            checks: checks - 1,
        };
        let found = open.check(&mut session, self, req);
        session.open = Some(open);
        drop(session);
        kept.lock().part = Some(found.is_ok());
        Some(found)
    }
}

impl Lent {
    /// Whether another check may find it again.
    pub(super) const fn is_kept(&self) -> bool {
        self.to.is_some()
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
            // Asked only here: a host drops what a check found once this says that it stopped.
            let is_stopped = || (session.is_unwanted()).is_some_and(|IsUnwanted(is)| is());
            let before = || self.before.take().filter(|_| is_stopped());
            let open = self.open.take().or_else(before);
            session.stop_when(None);
            let snapshot = open.as_ref().map(|open| open.project.snapshot);
            let mut keeping = to.lock();
            if session.failed() || session.outdate(snapshot).is_err() {
                keeping.failed = self.checks > 0;
            } else {
                keeping.last = Some(Last {
                    started,
                    session,
                    open,
                    checks: self.checks + 1,
                });
            }
        }
    }
}
