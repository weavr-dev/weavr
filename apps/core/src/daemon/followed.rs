//! What is known of an agent's background work besides its screen, and of its turn while a view
//! that its owner opened covers that (`adapter-5`, S-10).

use std::path::Path;

use weavr_adapter::{Background, Child, Recorded, Stage, Tasks};
use weavr_session::CommandSpec;
use weavr_types::iso8601_utc;

/// One agent, followed in the record that its tool keeps.
pub(super) struct Followed {
    /// `None` for a tool that keeps none.
    pub record: Option<Box<dyn Tasks>>,
    /// What the screen showed last without the record knowing it.
    unknown: Vec<Child>,
}

impl Followed {
    #[cfg(test)]
    pub fn of(agent: &str) -> Followed {
        Followed {
            record: weavr_adapter::tasks(agent),
            unknown: Vec::new(),
        }
    }

    /// One that runs in a session which was started with `spec`.
    pub fn in_session(agent: &str, home: &Path, spec: Option<&CommandSpec>) -> Followed {
        let line = spec.map(|spec| (spec.program.as_deref(), spec.args.as_slice()));
        Followed {
            record: weavr_adapter::tasks_with(agent, home, line.unwrap_or((None, &[]))),
            unknown: Vec::new(),
        }
    }

    /// The work that the screen shows, by name.
    pub fn named(&mut self, shown: Background, home: &Path, pid: u32) -> Vec<Child> {
        let Some(record) = &mut self.record else {
            return shown.children;
        };
        let named = record.read(home, pid, &shown.children, iso8601_utc);
        let work = shown.named_from(named);
        let unknown = work.iter().filter(|c| c.id.is_none());
        self.unknown = unknown.cloned().collect();
        work
    }

    /// The stage and the work while the screen tells neither.
    pub fn recorded(&mut self, home: &Path, pid: u32) -> (Option<Stage>, Option<Vec<Child>>) {
        let record = self.record.as_mut();
        let told = record.and_then(|r| r.recorded(home, pid, iso8601_utc));
        told.map_or((None, None), |told| together(told, &self.unknown))
    }
}

/// Both as surfaces get them, with the work `unknown` to the record. The end of a turn without
/// any work is told as "finished", so there it has to be certain that nothing runs.
fn together(told: Recorded, unknown: &[Child]) -> (Option<Stage>, Option<Vec<Child>>) {
    let work = [told.work, unknown.to_vec()].concat();
    let known = told.all || !work.is_empty();
    match told.stage {
        Stage::Idle if !known => (None, None),
        stage => (Some(stage), known.then_some(work)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use weavr_adapter::Kind;

    /// `adapter-5` AC-7: that nothing runs is only said when it is certain.
    #[test]
    fn an_end_is_told_only_together_with_the_work_that_still_runs() {
        let known = Child {
            id: Some("b1".into()),
            ..Child::new(Kind::Shell, Some("Wait for the build".into()))
        };
        let unknown = Child::new(Kind::Task, None);
        let told = |stage, work: &[&Child], all, unknown: &[Child]| {
            let work = work.iter().map(|c| (*c).clone()).collect();
            together(Recorded { stage, work, all }, unknown)
        };
        let both = |stage, work: &[&Child]| {
            let work = work.iter().map(|c| (*c).clone()).collect();
            (Some(stage), Some(work))
        };
        let left = std::slice::from_ref(&unknown);
        for stage in [Stage::Idle, Stage::Working] {
            for all in [true, false] {
                assert_eq!(told(stage, &[&known], all, &[]), both(stage, &[&known]));
                // The screen counted something that no record tells of.
                let two = both(stage, &[&known, &unknown]);
                assert_eq!(told(stage, &[&known], all, left), two);
                assert_eq!(told(stage, &[], all, left), both(stage, &[&unknown]));
            }
            assert_eq!(told(stage, &[], true, &[]), both(stage, &[]));
        }
        assert_eq!(told(Stage::Idle, &[], false, &[]), (None, None));
        // Then surfaces keep what they knew of the work.
        let works = (Some(Stage::Working), None);
        assert_eq!(told(Stage::Working, &[], false, &[]), works);
    }
}
