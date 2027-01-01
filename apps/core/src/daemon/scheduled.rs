//! Starts what is due (`session-20`).

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use weavr_client::{JobCame, JobView, now_ms};
use weavr_session::{IdSource, RandomIds, TermSize, wall_offset};
use weavr_types::Alias;

use super::starting::Wanted;
use super::{DaemonHandler, SessionState, refusal};
use crate::ipc::Response;
use crate::jobs::{Due, Jobs};
use crate::paths::StatePaths;

const LOOK: Duration = Duration::from_secs(5);
/// Until somebody looks at it.
const SIZE: TermSize = TermSize {
    cols: 120,
    rows: 32,
};

pub(super) struct Scheduled(Mutex<Jobs>);

impl Scheduled {
    pub fn load(paths: &StatePaths) -> Scheduled {
        Scheduled(Mutex::new(Jobs::load(paths)))
    }

    fn jobs(&self) -> MutexGuard<'_, Jobs> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn list(&self) -> Response {
        let jobs = self.jobs().list().to_vec();
        Response::Jobs { jobs }
    }

    pub fn set(&self, job: JobView) -> Response {
        let Ok(id) = RandomIds.hex128() else {
            return refusal("jobs_not_saved");
        };
        let set = self.jobs().set(job, id, now_ms(), &wall_offset);
        set.map_or_else(refusal, |()| self.list())
    }

    pub fn delete(&self, id: &str) -> Response {
        let deleted = self.jobs().delete(id);
        deleted.map_or_else(refusal, |()| self.list())
    }
}

impl DaemonHandler {
    pub(super) fn start_what_is_due(&self) {
        let me = self.me.clone();
        self.runtime.spawn(async move {
            loop {
                tokio::time::sleep(LOOK).await;
                let Some(h) = me.upgrade() else { return };
                let turn = tokio::task::spawn_blocking(move || {
                    let due = h.scheduled.jobs().take_due(now_ms(), &wall_offset);
                    due.iter().for_each(|due| h.start_job(due));
                });
                let _ = turn.await;
            }
        });
    }

    /// J-6: now, whenever it is due.
    pub(super) fn run_job(&self, id: &str) -> Response {
        let due = self.scheduled.jobs().now(id);
        let Some(due) = due else {
            return refusal("job_not_found");
        };
        self.start_job(&due);
        self.scheduled.list()
    }

    fn start_job(&self, due: &Due) {
        let job = &due.job;
        let still = due.before.as_ref().is_some_and(|before| {
            let list = self.registry.list();
            let mut running = list.iter().filter(|s| s.state == SessionState::Running);
            running.any(|s| s.id.as_str() == before)
        });
        let came = if still {
            JobCame::StillRan
        } else {
            let wanted = Wanted {
                tool: job.tool.clone(),
                model: job.model.clone(),
                task: Some(job.task.clone()),
                // A terminal's name has no spaces.
                alias: Alias::from_text(&job.name).map(|alias| alias.as_str().to_owned()),
                cwd: job.cwd.clone(),
            };
            match self.start_agent(&wanted, SIZE, None) {
                Response::Session { session } => JobCame::Started {
                    session_id: session.id,
                },
                Response::Error { code } => JobCame::Refused { code },
                _ => JobCame::Unknown,
            }
        };
        self.scheduled.jobs().came(&job.id, now_ms(), came);
    }
}
