//! The servers that its person reaches with their own `ssh` (`session-21`): their names, and what runs
//! there, which is asked for as long as somebody wants to see it.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::Notify;
use weavr_client::{
    ConnectError, Connection, Request, Server, ServerSession, ServerTrouble, ServerView,
    is_server_name, ssh_program, ssh_shows,
};
use weavr_session::{Alias, CommandSpec, SessionId, SessionInfo, SessionState, TermSize};

use super::{DaemonHandler, refusal};
use crate::ipc::Response;
use crate::paths::StatePaths;

const MOST: usize = 20;
/// Nobody looks any more after this long, and the way is closed.
const WANTED: Duration = Duration::from_secs(60);
const LOOK: Duration = Duration::from_secs(3);
/// An answer that takes longer is none.
const ANSWERS: Duration = Duration::from_secs(20);
/// H-6: the pauses before it is tried again; the last one goes on.
const AGAIN: [u64; 4] = [2, 5, 15, 60];

/// One server, and what was seen of it last.
pub(super) struct Line {
    name: String,
    seen: Mutex<Seen>,
    /// Its person wants it tried now.
    now: Notify,
}

#[derive(Default)]
struct Seen {
    view: ServerView,
    wanted: Option<Instant>,
    /// Somebody follows it already.
    followed: bool,
    /// `ssh` was refused or has to ask: nothing but its person changes that, and some servers lock an
    /// address out that comes again and again.
    refused: bool,
    way: Option<Arc<Server>>,
}

impl Line {
    fn new(name: &str) -> Arc<Line> {
        let view = ServerView {
            name: name.to_owned(),
            ..ServerView::default()
        };
        Arc::new(Line {
            name: name.to_owned(),
            seen: Mutex::new(Seen {
                view,
                ..Seen::default()
            }),
            now: Notify::new(),
        })
    }

    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Its person wants it tried, or sees to what `ssh` asks.
    fn again(&self) {
        self.seen().refused = false;
        self.now.notify_one();
    }

    /// Says that somebody wants to see it, and whether it has to be followed for that.
    fn want(&self) -> bool {
        let mut seen = self.seen();
        seen.wanted = Some(Instant::now());
        !std::mem::replace(&mut seen.followed, true)
    }

    /// Whether nobody does any more; then whoever follows it ends, and the next one begins anew.
    fn is_left(&self) -> bool {
        let mut seen = self.seen();
        let left = seen.wanted.is_none_or(|at| at.elapsed() > WANTED);
        if left {
            (seen.followed, seen.way) = (false, None);
            // What was seen then says nothing about later, except that it needs its person.
            if !seen.refused {
                let name = std::mem::take(&mut seen.view.name);
                seen.view = ServerView {
                    name,
                    ..ServerView::default()
                };
            }
        }
        left
    }

    async fn follow(self: Arc<Line>) {
        let mut failed = 0;
        while !self.is_left() {
            if self.seen().refused {
                let _ = tokio::time::timeout(LOOK, self.now.notified()).await;
                continue;
            }
            let looked = match self.reach().await {
                Ok(way) => self.look(&way).await,
                Err(trouble) => Err(trouble),
            };
            let pause = match looked {
                Ok(()) => {
                    failed = 0;
                    LOOK
                }
                Err(trouble) => {
                    let mut seen = self.seen();
                    seen.refused = trouble == ServerTrouble::Asks;
                    seen.view.here = false;
                    seen.view.trouble = Some(trouble.code().to_owned());
                    seen.way = None;
                    failed += 1;
                    Duration::from_secs(AGAIN[(failed - 1).min(AGAIN.len() - 1)])
                }
            };
            let _ = tokio::time::timeout(pause, self.now.notified()).await;
        }
    }

    async fn reach(&self) -> Result<Arc<Server>, ServerTrouble> {
        let way = self.seen().way.clone().filter(|way| !way.is_gone());
        if let Some(way) = way {
            return Ok(way);
        }
        let way = Arc::new(Server::reach(&self.name).await?);
        self.seen().way = Some(Arc::clone(&way));
        Ok(way)
    }

    async fn look(&self, way: &Server) -> Result<(), ServerTrouble> {
        let asked = async {
            let mut conn = way.connect().await?;
            let sessions = conn.call(Request::ListSessions).await?;
            let workspaces = conn.call(Request::ListWorkspaces).await?;
            let stages = conn.call(Request::Stages).await?;
            Ok::<_, ConnectError>((sessions, workspaces, stages))
        };
        let answers = tokio::time::timeout(ANSWERS, asked).await;
        let (sessions, workspaces, stages) =
            answers.map_err(|_| ServerTrouble::Away)?.map_err(why)?;
        let Response::Sessions { sessions } = sessions else {
            return Err(ServerTrouble::Away);
        };
        let mut stages = match stages {
            Response::Stages { stages } => stages,
            _ => Vec::new(),
        };
        let running = sessions
            .into_iter()
            .filter(|s| s.state == SessionState::Running && !s.chat);
        let sessions = running.map(|session| {
            let at = stages.iter().position(|one| one.session_id == session.id);
            let agent = at.map(|at| stages.swap_remove(at));
            ServerSession {
                id: session.id,
                alias: session.alias,
                workspace: session.home.unwrap_or(session.workspace),
                stage: agent.as_ref().and_then(|agent| agent.stage),
                agent: agent.map(|agent| agent.name),
                view: None,
            }
        });
        let sessions = sessions.collect();
        let workspaces = match workspaces {
            Response::Workspaces { workspaces } => workspaces.into_iter().map(|w| w.path).collect(),
            _ => Vec::new(),
        };
        self.seen().view = ServerView {
            name: self.name.clone(),
            here: true,
            trouble: None,
            workspaces,
            sessions,
        };
        Ok(())
    }
}

fn why(e: ConnectError) -> ServerTrouble {
    match e {
        ConnectError::Incompatible { .. } => ServerTrouble::TooOld,
        _ => ServerTrouble::Away,
    }
}

pub(super) struct Servers {
    file: PathBuf,
    lines: Mutex<Vec<Arc<Line>>>,
}

impl Servers {
    pub fn load(paths: &StatePaths) -> Servers {
        let file = paths.root.join("servers.json");
        let kept = crate::files::read_or_put_aside::<Vec<String>>(&file);
        let kept = kept.ok().flatten().unwrap_or_default();
        // The file may have been written by hand: no other name gets to `ssh`.
        let names = kept.iter().filter(|name| is_server_name(name));
        Servers {
            file,
            lines: Mutex::new(names.take(MOST).map(|name| Line::new(name)).collect()),
        }
    }

    fn lines(&self) -> MutexGuard<'_, Vec<Arc<Line>>> {
        self.lines.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn line(&self, name: &str) -> Option<Arc<Line>> {
        self.lines().iter().find(|line| line.name == name).cloned()
    }

    /// The code of why not.
    pub fn set(&self, name: &str, on: bool) -> Result<(), &'static str> {
        if !is_server_name(name) {
            return Err("server_name_invalid");
        }
        let mut lines = self.lines();
        if let Some(line) = lines.iter().find(|line| on && line.name == name) {
            line.again();
            return Ok(());
        }
        let mut next = lines.clone();
        next.retain(|line| line.name != name);
        if on {
            if next.len() >= MOST {
                return Err("too_many_servers");
            }
            next.push(Line::new(name));
        }
        let names: Vec<&str> = next.iter().map(|line| line.name.as_str()).collect();
        let text = serde_json::to_vec_pretty(&names).map_err(std::io::Error::other);
        if let Err(e) = text.and_then(|text| crate::files::write(&self.file, &text)) {
            tracing::warn!(kind = ?e.kind(), "the list of servers could not be saved");
            return Err("servers_not_saved");
        }
        for gone in lines.iter().filter(|line| line.name == name) {
            gone.seen().wanted = None;
            gone.now.notify_one();
        }
        *lines = next;
        Ok(())
    }
}

impl DaemonHandler {
    /// Every server as it was seen last. Whoever asks wants to see them: from now on they are followed.
    pub(super) fn servers_seen(&self) -> Vec<ServerView> {
        let lines = self.servers.lines().clone();
        let shown = self.registry.list();
        let shown: Vec<_> = shown
            .iter()
            .filter(|s| s.state == SessionState::Running)
            .collect();
        let views = lines.iter().map(|line| {
            if line.want() {
                self.runtime.spawn(Arc::clone(line).follow());
            }
            let mut view = line.seen().view.clone();
            for one in &mut view.sessions {
                let args = SessionId::parse(&one.id).ok();
                let args = args.and_then(|id| ssh_shows(&line.name, Some(&id)));
                let shows = |s: &&&SessionInfo| {
                    let spec = self.registry.spec(&s.id);
                    spec.is_some_and(|spec| Some(&spec.args) == args.as_ref())
                };
                let here = shown.iter().find(shows);
                one.view = here.map(|s| s.id.to_string());
            }
            view
        });
        views.collect()
    }

    pub(super) fn servers_shown(&self) -> Response {
        Response::Servers {
            servers: self.servers_seen(),
        }
    }

    /// One of its terminals, or its shell, in a terminal here. One that shows it already is given again.
    pub(super) fn show_server(
        &self,
        name: &str,
        session: Option<&str>,
        cwd: Option<PathBuf>,
        size: TermSize,
    ) -> Response {
        if self.servers.line(name).is_none() {
            return refusal("server_unknown");
        }
        let seen = self
            .servers_seen()
            .into_iter()
            .find(|view| view.name == name);
        let of = |id: &str| {
            seen.iter()
                .flat_map(|v| &v.sessions)
                .find(|s| s.id == id)
                .cloned()
        };
        let (id, alias) = match session.map(|id| (SessionId::parse(id), of(id))) {
            Some((Ok(id), Some(one))) => {
                if let Some(info) = one.view.and_then(|view| self.running(&view).ok()) {
                    return Response::Session {
                        session: Box::new(crate::ipc::view(&info)),
                    };
                }
                (Some(id), one.alias)
            }
            Some(_) => return Response::NotFound,
            None => {
                // There its person answers what `ssh` asks.
                if let Some(line) = self.servers.line(name) {
                    line.again();
                }
                (None, name.to_owned())
            }
        };
        self.show_there(name, id.as_ref(), (&alias, cwd), size)
    }

    fn show_there(
        &self,
        name: &str,
        session: Option<&SessionId>,
        (alias, cwd): (&str, Option<PathBuf>),
        size: TermSize,
    ) -> Response {
        let (Some(program), Some(args)) = (ssh_program(), ssh_shows(name, session)) else {
            return refusal(ServerTrouble::NoSsh.code());
        };
        let spec = CommandSpec {
            program: Some(program.display().to_string()),
            args,
            cwd: cwd.or_else(weavr_client::user_home).unwrap_or_default(),
        };
        self.start_session_as(Alias::from_text(alias), spec, None, size, None)
    }

    /// Starts a terminal there and shows it. Waits for the server.
    pub(super) fn start_on_server(
        &self,
        name: &str,
        (cwd, tool): (PathBuf, Option<String>),
        here: Option<PathBuf>,
        size: TermSize,
    ) -> Response {
        let Some(line) = self.servers.line(name) else {
            return refusal("server_unknown");
        };
        let TermSize { cols, rows } = size;
        let request = match tool {
            Some(tool) => Request::StartAgent {
                tool,
                model: None,
                task: None,
                alias: None,
                cwd,
                cols,
                rows,
            },
            None => Request::StartSession {
                alias: None,
                program: None,
                args: Vec::new(),
                cwd,
                cols,
                rows,
            },
        };
        let started = self.runtime.block_on(async {
            let asked = async {
                let way = line.reach().await?;
                let mut conn: Connection = way.connect().await.map_err(why)?;
                conn.call(request).await.map_err(why)
            };
            let asked = tokio::time::timeout(ANSWERS * 2, asked).await;
            asked.unwrap_or(Err(ServerTrouble::Away))
        });
        line.now.notify_one();
        match started {
            Ok(Response::Session { session }) => match SessionId::parse(&session.id) {
                Ok(id) => self.show_there(name, Some(&id), (&session.alias, here), size),
                Err(_) => refusal("invalid_answer"),
            },
            Ok(Response::Error { code }) => refusal(&code),
            Ok(_) => refusal("invalid_answer"),
            Err(trouble) => refusal(trouble.code()),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn names(servers: &Servers) -> Vec<String> {
        servers
            .lines()
            .iter()
            .map(|line| line.name.clone())
            .collect()
    }

    /// H-1, also for a file that somebody else wrote.
    #[test]
    fn names_are_kept_and_wrong_ones_never_get_in() {
        let home = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(home.path());
        let servers = Servers::load(&paths);
        for name in ["üretim", "elif@web-1", "üretim"] {
            assert_eq!(servers.set(name, true), Ok(()));
        }
        let wrong = servers.set("-oProxyCommand=calc", true);
        assert_eq!(wrong, Err("server_name_invalid"));
        assert_eq!(names(&Servers::load(&paths)), ["üretim", "elif@web-1"]);
        servers.set("üretim", false).unwrap();
        assert_eq!(names(&servers), ["elif@web-1"]);
        std::fs::write(home.path().join("servers.json"), r#"["-oX=y", "web"]"#).unwrap();
        assert_eq!(names(&Servers::load(&paths)), ["web"]);
    }
}
