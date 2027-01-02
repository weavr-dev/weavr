//! Keeps this copy of Weavr current (`update-1`, ADR-0017). The service does it for every
//! surface, and goes on with the version it runs until it is started again.

use std::path::Path;
use std::time::Duration;

use weavr_client::{BUILD, StatePaths, UpdateView, now_ms};
use weavr_update::{Outcome, Place, Release, Source, State, Store, UpdateError};

use crate::ipc::{Response, refusal};

/// Not while a person waits for the service they just started.
pub(crate) const FIRST_LOOK: Duration = Duration::from_secs(3 * 60);
/// How often it is asked whether a look is due. Short, for computers that sleep a lot.
pub(crate) const TURN: Duration = Duration::from_secs(10 * 60);
/// So long after a look comes the next one.
const LOOK_MS: i64 = 60 * 60 * 1000;
/// A service that does not start is started again and again; not each time a look.
const CURE_MS: i64 = 10 * 60 * 1000;
/// After these the next turn looks again: a connection comes back, GitHub gets
/// the release, or somebody repairs what differed (`update-3`).
const SOON: [&str; 4] = [
    "update_unreachable",
    "update_github_unreachable",
    "update_not_at_github",
    "update_sources_differ",
];

/// In the order they are replaced; those that are not here stay away.
const PROGRAMS: [&str; 2] = ["weavr-core", "weavr"];
/// The desktop app is released on its own and lies in the same folder, if it is installed.
const APP: (&str, &str) = ("app", "weavr-app");

pub(crate) struct Updates {
    store: Store,
    app: Store,
    /// Where this program was started from. Asked for once: after an update the system may
    /// name the old, moved file.
    place: Option<Place>,
}

impl Updates {
    pub(crate) fn new(paths: &StatePaths) -> Updates {
        let program = std::env::current_exe().ok();
        let store = Store::new(&paths.root);
        if let Err(e) = store.started() {
            tracing::warn!(error = %e, "the state of updates could not be written");
        }
        Updates {
            store,
            app: Store::beside(&paths.root, APP.0),
            place: program.as_deref().and_then(Path::parent).map(place),
        }
    }

    fn place(&self) -> Result<&Place, UpdateError> {
        self.place.as_ref().ok_or(UpdateError::NotARelease)
    }

    /// Installs what is newer if it is time to and nobody turned it off.
    pub(crate) async fn turn(&self) {
        let state = self.store.load();
        if due(&state, now_ms()) {
            self.try_now().await;
        }
        if !state.off && due(&self.app.load(), now_ms()) {
            self.renew_app().await;
        }
    }

    /// The app cannot do it itself: it is often closed. What goes wrong here is no reason to
    /// say that Weavr is not current; only `differs` is said. Returns the build it installed.
    async fn renew_app(&self) -> Option<String> {
        let app = self.app_place().await?;
        let done = match Source::from_env() {
            Ok(source) => weavr_update::update(&source.part(APP.0), &self.app, &app).await,
            Err(e) => Err(e),
        };
        match done {
            Ok(Outcome::Updated(release)) => {
                let new = build(&release);
                tracing::info!(build = %new, "a new version of the app is installed");
                return Some(new);
            }
            Ok(Outcome::UpToDate) => {}
            Err(e) => tracing::warn!(code = e.code(), "no update of the app"),
        }
        None
    }

    /// The app beside this program, if it is there and a released one.
    async fn app_place(&self) -> Option<Place> {
        let ours = self.place().ok()?;
        let app = Place {
            build: weavr_update::build_of(&ours.folder, APP.1).await?,
            built_at: None,
            folder: ours.folder.clone(),
            programs: vec![APP.1.to_owned()],
        };
        app.updates_itself().ok()?;
        Some(app)
    }

    /// A newer build of the app. That it could not be looked up is said nowhere, as above.
    async fn look_for_app(&self) -> Option<String> {
        let app = self.app_place().await?;
        let source = Source::from_env().ok()?.part(APP.0);
        let found = weavr_update::look(&source, &self.app, &app).await;
        found.ok().flatten().map(|r| build(&r))
    }

    async fn try_now(&self) {
        if self.place().and_then(Place::updates_itself).is_err() {
            return;
        }
        match self.install().await {
            Ok(Outcome::Updated(release)) => {
                tracing::info!(build = %build(&release), "a new version is installed");
            }
            Ok(Outcome::UpToDate) => {}
            Err(e) => tracing::warn!(code = e.code(), "no update"),
        }
    }

    async fn install(&self) -> Result<Outcome, UpdateError> {
        weavr_update::update(&Source::from_env()?, &self.store, self.place()?).await
    }

    async fn look(&self) -> Result<Option<Release>, UpdateError> {
        let place = self.place()?;
        place.updates_itself()?;
        weavr_update::look(&Source::from_env()?, &self.store, place).await
    }

    /// Whether they do not come by themselves.
    pub(crate) fn off(&self) -> bool {
        self.store.load().off
    }

    pub(crate) async fn status(&self, look: bool) -> Response {
        if !look {
            return Response::Update(Box::new(self.view()));
        }
        let found = self.look().await;
        let app_available = self.look_for_app().await;
        let mut view = self.view_after(found.as_ref().err());
        view.available = found.ok().flatten().map(|r| build(&r));
        view.app_available = app_available;
        Response::Update(Box::new(view))
    }

    pub(crate) async fn now(&self) -> Response {
        let done = self.install().await;
        let app = self.renew_app().await;
        let mut view = self.view_after(done.as_ref().err());
        view.app = app;
        Response::Update(Box::new(view))
    }

    pub(crate) fn automatic(&self, on: bool) -> Response {
        match self.store.set_off(!on) {
            Ok(()) => Response::Update(Box::new(self.view())),
            Err(e) => {
                tracing::warn!(error = %e, "the choice about updates could not be written");
                refusal("update_not_saved")
            }
        }
    }

    /// What came of something the person asked for, also what is not written down: that this
    /// copy never updates itself.
    fn view_after(&self, failed: Option<&UpdateError>) -> UpdateView {
        let failed = failed.map(|e| e.code().to_owned());
        UpdateView {
            problem: self.differs().or(failed),
            ..self.view()
        }
    }

    /// The code for weavr.dev and GitHub naming different files, for Weavr or for the app. Every
    /// surface says it before any other problem, until a look ends well (`update-3`).
    fn differs(&self) -> Option<String> {
        let app = self.place().is_ok_and(|ours| is_here(&ours.folder, APP.1));
        let stores = [Some(&self.store), app.then_some(&self.app)];
        let mut states = stores.into_iter().flatten().map(Store::load);
        states.find(State::sources_differ)?.problem
    }

    fn view(&self) -> UpdateView {
        let state = self.store.load();
        let installed = state.installed.filter(|_| state.waiting);
        UpdateView {
            automatic: !state.off,
            running: BUILD.to_owned(),
            installed: installed.map(|i| format!("{}+{}", i.version, i.commit)),
            available: None,
            app_available: None,
            checked_at_ms: state.checked_at_ms,
            problem: self.differs().or(state.problem),
            app: None,
        }
    }
}

/// Looks and installs without a service: `weavr update` when none can be reached.
pub fn update_alone(paths: &StatePaths) -> Option<UpdateView> {
    match on_its_own(async { Updates::new(paths).now().await })? {
        Response::Update(view) => Some(*view),
        _ => None,
    }
}

/// The service could not start. The next release may heal that, but only this program would
/// ever fetch it; so it does that now, unless updates are off.
pub fn look_for_a_cure(paths: &StatePaths) {
    let updates = Updates::new(paths);
    let state = updates.store.load();
    if cure_due(&state, now_ms()) {
        on_its_own(updates.try_now());
    }
}

fn on_its_own<T>(work: impl Future<Output = T>) -> Option<T> {
    let mut runtime = tokio::runtime::Builder::new_current_thread();
    let runtime = runtime.enable_all().build().ok()?;
    Some(runtime.block_on(work))
}

fn cure_due(state: &State, now_ms: i64) -> bool {
    let since = now_ms.saturating_sub(state.checked_at_ms);
    !state.off && !(0..CURE_MS).contains(&since)
}

fn is_here(folder: &Path, program: &str) -> bool {
    let file = format!("{program}{}", std::env::consts::EXE_SUFFIX);
    folder.join(file).is_file()
}

fn place(folder: &Path) -> Place {
    Place {
        build: BUILD.to_owned(),
        built_at: weavr_client::built_at(),
        folder: folder.to_owned(),
        programs: PROGRAMS
            .iter()
            .filter(|n| is_here(folder, n))
            .map(|n| (*n).to_owned())
            .collect(),
    }
}

fn build(release: &Release) -> String {
    format!("{}+{}", release.version, release.commit)
}

/// Every hour, and after a problem in `SOON` the next turn. A clock that was set back does not
/// put it off.
fn due(state: &State, now_ms: i64) -> bool {
    let since = now_ms.saturating_sub(state.checked_at_ms);
    let soon = (state.problem.as_deref()).is_some_and(|problem| SOON.contains(&problem));
    !state.off && (soon || !(0..LOOK_MS).contains(&since))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn it_looks_every_hour_unless_turned_off() {
        let looks = |state: State, passed: i64| {
            let state = State {
                checked_at_ms: 1_000_000,
                ..state
            };
            due(&state, 1_000_000 + passed)
        };
        let failed = |code: &str| State {
            problem: Some(code.into()),
            ..State::default()
        };
        assert!(due(&State::default(), 1_800_000_000_000), "never looked");
        assert!(!looks(State::default(), 60 * 60 * 1000 - 1));
        assert!(looks(State::default(), 60 * 60 * 1000));
        assert!(looks(State::default(), -5), "the clock was set back");
        // update-3 AC-2: what GitHub did not confirm is asked again, like what was not reached.
        for code in [
            "update_unreachable",
            "update_github_unreachable",
            "update_not_at_github",
            "update_sources_differ",
        ] {
            assert!(looks(failed(code), 1), "{code}");
        }
        assert!(!looks(failed("update_checksum"), 1));
        let off = State {
            off: true,
            ..failed("update_unreachable")
        };
        assert!(!looks(off, LOOK_MS * 9));
    }

    #[test]
    fn a_service_that_does_not_start_looks_now_and_then() {
        let checked = |off: bool| State {
            checked_at_ms: 1_000_000,
            off,
            ..State::default()
        };
        assert!(cure_due(&State::default(), 1_800_000_000_000));
        assert!(!cure_due(&checked(false), 1_000_000 + CURE_MS - 1));
        assert!(cure_due(&checked(false), 1_000_000 + CURE_MS));
        assert!(!cure_due(&checked(true), 1_000_000 + LOOK_MS));
    }

    /// update-3 AC-4: the app's other failures are only logged, this one is said everywhere.
    #[test]
    fn that_the_two_places_differ_is_said_for_the_app_too() {
        let dir = tempfile::tempdir().unwrap();
        let updates = Updates {
            store: Store::new(dir.path()),
            app: Store::beside(dir.path(), APP.0),
            place: Some(place(dir.path())),
        };
        let app_failed = |code: &str| {
            let state = format!(r#"{{"problem":"{code}"}}"#);
            std::fs::write(dir.path().join("update-app.json"), state).unwrap();
        };
        let problems = || {
            let after = updates.view_after(Some(&UpdateError::Busy)).problem;
            [updates.view().problem, after]
        };
        let differ = Some("update_sources_differ".to_owned());
        let busy = Some("update_busy".to_owned());
        app_failed("update_sources_differ");
        assert_eq!(problems(), [None, busy.clone()], "there is no app here");
        let app = format!("{}{}", APP.1, std::env::consts::EXE_SUFFIX);
        std::fs::write(dir.path().join(app), "").unwrap();
        assert_eq!(problems(), [differ.clone(), differ]);
        app_failed("update_checksum");
        assert_eq!(problems(), [None, busy]);
    }

    #[test]
    fn only_programs_that_are_here_are_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| {
            dir.path()
                .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
        };
        std::fs::write(file("weavr-core"), "").unwrap();
        assert_eq!(place(dir.path()).programs, ["weavr-core"]);
        std::fs::write(file("weavr"), "").unwrap();
        assert_eq!(place(dir.path()).programs, ["weavr-core", "weavr"]);
    }
}
