//! `weavr teams` and `weavr team …` (`team-1` §4): a surface over the relay's team routes. The
//! rules (roles, invites, last owner) are the relay's; this only says them (WR-ARC-02).

use serde_json::{Value, json};

use crate::TeamAction;
use crate::account::{self, Account};
use crate::commands::{
    EXIT_REFUSED, EXIT_UNREACHABLE, EXIT_USAGE, Failure, Outcome, ask, confirmed, failure,
    interactive, logged_in, print_json, printable, remote_failure, text_field, unexpected,
};
use crate::messages::Messages;
use crate::paths::StatePaths;
use crate::remote::{Method, Remote, RemoteError};

/// The logged-in account and a way to call its relay.
struct Api {
    account: Account,
    credential: String,
    remote: Remote,
}

impl Api {
    fn new(paths: &StatePaths, m: &Messages) -> Result<Api, Failure> {
        let (account, credential) = logged_in(paths, m)?;
        let remote = Remote::new(&account.server);
        Ok(Api {
            account,
            credential,
            remote,
        })
    }

    async fn call(
        &self,
        m: &Messages,
        method: Method,
        path: &str,
        body: Value,
    ) -> Result<Value, Failure> {
        self.remote
            .api(method, path, &self.credential, body)
            .await
            .map_err(|e| team_failure(m, &self.account.server, e))
    }

    /// The account's teams. A relay without team routes answers 404 here, which no team
    /// relay ever does for this list: an older server.
    async fn teams(&self, m: &Messages) -> Result<Vec<Value>, Failure> {
        match self
            .remote
            .api(Method::GET, "/api/teams", &self.credential, Value::Null)
            .await
        {
            Ok(v) => Ok(v.as_array().cloned().unwrap_or_default()),
            Err(RemoteError::Failed(404, _)) => Err(failure(
                EXIT_USAGE,
                m.fmt(
                    "error.server_unsupported",
                    &[("server", &self.account.server)],
                ),
            )),
            Err(e) => Err(team_failure(m, &self.account.server, e)),
        }
    }

    /// The team `wanted` names (name or id), or the active one, or the only one.
    async fn team(&self, m: &Messages, wanted: Option<&str>) -> Result<Value, Failure> {
        let teams = self.teams(m).await?;
        if let Some(wanted) = wanted {
            return pick(m, &teams, wanted);
        }
        if let Some(active) = &self.account.team
            && let Some(t) = teams.iter().find(|t| text_field(t, "id") == *active)
        {
            return Ok(t.clone());
        }
        match teams.as_slice() {
            [one] => Ok(one.clone()),
            [] => Err(failure(EXIT_USAGE, m.get("error.no_team"))),
            _ => Err(failure(EXIT_USAGE, m.get("error.team_choose"))),
        }
    }

    /// A member's account id from their login (`@` optional).
    async fn member(&self, m: &Messages, team: &str, login: &str) -> Result<Value, Failure> {
        let wanted = login.trim_start_matches('@').to_lowercase();
        let members = self
            .call(
                m,
                Method::GET,
                &format!("/api/teams/{team}/members"),
                Value::Null,
            )
            .await?;
        members
            .as_array()
            .and_then(|list| {
                list.iter()
                    .find(|p| text_field(p, "login").to_lowercase() == wanted)
                    .cloned()
            })
            .ok_or_else(|| {
                failure(
                    EXIT_UNREACHABLE,
                    m.fmt("error.member_not_found", &[("login", &printable(login))]),
                )
            })
    }
}

/// The id and name of the team `wanted` names, or of the active or only one.
pub(crate) async fn chosen(
    paths: &StatePaths,
    m: &Messages,
    wanted: Option<&str>,
) -> Result<(String, String), Failure> {
    let team = Api::new(paths, m)?.team(m, wanted).await?;
    Ok((text_field(&team, "id"), text_field(&team, "name")))
}

/// The relay's stable codes as this surface says them (`team-1`, WR-CODE-17).
fn team_failure(m: &Messages, server: &str, e: RemoteError) -> Failure {
    match e {
        RemoteError::Failed(_, code) => {
            let (exit, key) = match code.as_str() {
                "forbidden" => (EXIT_REFUSED, "error.team_forbidden"),
                "not_found" => (EXIT_UNREACHABLE, "error.team_not_found"),
                "invite_invalid" => (EXIT_REFUSED, "error.invite_invalid"),
                "last_owner" => (EXIT_REFUSED, "error.last_owner"),
                "team_full" => (EXIT_REFUSED, "error.team_full"),
                "too_many_attempts" => (EXIT_REFUSED, "error.too_many_attempts"),
                "confirm_name_mismatch" => (EXIT_USAGE, "error.team_name_mismatch"),
                "invalid_request" => (EXIT_USAGE, "error.team_invalid"),
                _ => return unexpected(m, code),
            };
            failure(exit, m.get(key))
        }
        other => remote_failure(m, server, other),
    }
}

fn pick(m: &Messages, teams: &[Value], wanted: &str) -> Result<Value, Failure> {
    let lower = wanted.to_lowercase();
    let found: Vec<&Value> = teams
        .iter()
        .filter(|t| text_field(t, "id") == wanted || text_field(t, "name").to_lowercase() == lower)
        .collect();
    match found.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(failure(
            EXIT_UNREACHABLE,
            m.fmt("error.team_unknown", &[("team", &printable(wanted))]),
        )),
        _ => Err(failure(
            EXIT_USAGE,
            m.fmt("error.team_ambiguous", &[("team", &printable(wanted))]),
        )),
    }
}

/// `24h`, `7d`, `30m`, `90s` → seconds.
pub(crate) fn duration_secs(text: &str) -> Option<i64> {
    let text = text.trim();
    // Split before the last character, whatever its width (review: "5ö" must not panic).
    let (at, unit) = text.char_indices().last()?;
    let n: i64 = text[..at].parse().ok().filter(|n| *n > 0)?;
    let scale = match unit {
        's' => 1,
        'm' => 60,
        'h' => 3600,
        'd' => 86_400,
        _ => return None,
    };
    n.checked_mul(scale)
}

/// The code inside an invite link (`…/join/wvi_…`), or the code itself.
fn invite_code(text: &str) -> String {
    text.trim()
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn role_text(m: &Messages, role: &str) -> String {
    m.get(&format!("team.role.{role}"))
}

pub async fn list(paths: &StatePaths, m: &Messages, json: bool) -> Outcome {
    let api = Api::new(paths, m)?;
    let teams = api.teams(m).await?;
    if json {
        return print_json(&teams, m);
    }
    if teams.is_empty() {
        println!("{}", m.get("teams.none"));
        return Ok(());
    }
    let active = api.team(m, None).await.ok().map(|t| text_field(&t, "id"));
    println!("{}", m.get("teams.header"));
    for t in &teams {
        let mark = if active.as_deref() == Some(text_field(t, "id").as_str()) {
            "*"
        } else {
            " "
        };
        println!(
            "{mark} {}\t{}\t{}",
            printable(&text_field(t, "name")),
            role_text(m, &text_field(t, "role")),
            t.get("members").and_then(Value::as_i64).unwrap_or(0)
        );
    }
    Ok(())
}

/// Team changes are a person's decision (OQ-19, R-3): the local service confirms the caller
/// is not a program started from one of its sessions before anything goes to the relay.
async fn person(paths: &StatePaths, m: &Messages, program: &std::path::Path) -> Outcome {
    let mut conn = crate::client::connect_or_start(paths, program)
        .await
        .map_err(|e| unexpected(m, e))?;
    match crate::commands::call(&mut conn, m, crate::ipc::Request::PersonCheck).await? {
        crate::ipc::Response::Json { .. } => Ok(()),
        crate::ipc::Response::Error { code } if code == "refused_from_session" => {
            Err(failure(EXIT_REFUSED, m.get("error.refused_from_session")))
        }
        _ => Err(failure(EXIT_REFUSED, m.get("error.caller_unverified"))),
    }
}

fn changes_the_team(action: &TeamAction) -> bool {
    !matches!(
        action,
        TeamAction::Members { .. }
            | TeamAction::Invites { .. }
            | TeamAction::Use { .. }
            | TeamAction::Sessions { .. }
    )
}

pub async fn run(
    paths: &StatePaths,
    m: &Messages,
    action: TeamAction,
    program: &std::path::Path,
) -> Outcome {
    let api = Api::new(paths, m)?;
    if changes_the_team(&action) {
        person(paths, m, program).await?;
    }
    match action {
        TeamAction::Create { name, json } => {
            let team = create_team(&api, paths, m, &name).await?;
            if json {
                return print_json(&team, m);
            }
            let name = printable(&text_field(&team, "name"));
            println!("{}", m.fmt("team.created", &[("team", &name)]));
            Ok(())
        }
        TeamAction::Sessions { json } => {
            let list = match api
                .remote
                .api(Method::GET, "/api/sessions", &api.credential, Value::Null)
                .await
            {
                Ok(v) => v,
                Err(RemoteError::Failed(404, _)) => {
                    return Err(failure(
                        EXIT_USAGE,
                        m.fmt(
                            "error.server_unsupported",
                            &[("server", &api.account.server)],
                        ),
                    ));
                }
                Err(e) => return Err(team_failure(m, &api.account.server, e)),
            };
            if json {
                return print_json(&list, m);
            }
            let sessions = list.as_array().cloned().unwrap_or_default();
            if sessions.is_empty() {
                println!("{}", m.get("team.sessions_none"));
                return Ok(());
            }
            println!("{}", m.get("team.sessions_header"));
            for s in &sessions {
                println!(
                    "@{}/{}	{}	{}	{}	{}",
                    printable(&text_field(s, "owner")),
                    printable(&text_field(s, "alias")),
                    printable(&text_field(s, "device")),
                    m.get(&format!("session_state.{}", shown_state(s))),
                    printable(&text_field(s, "provider")),
                    printable(&text_field(s, "description"))
                );
            }
            Ok(())
        }
        TeamAction::Use { team } => {
            let chosen = pick(m, &api.teams(m).await?, &team)?;
            remember(paths, m, &api.account, &text_field(&chosen, "id"))?;
            let name = printable(&text_field(&chosen, "name"));
            println!("{}", m.fmt("team.using", &[("team", &name)]));
            Ok(())
        }
        TeamAction::Members { team, json } => {
            let team = api.team(m, team.as_deref()).await?;
            let id = text_field(&team, "id");
            let members = api
                .call(
                    m,
                    Method::GET,
                    &format!("/api/teams/{id}/members"),
                    Value::Null,
                )
                .await?;
            if json {
                return print_json(&members, m);
            }
            println!("{}", m.get("team.members_header"));
            for p in members.as_array().into_iter().flatten() {
                println!(
                    "@{}\t{}\t{}",
                    printable(&text_field(p, "login")),
                    role_text(m, &text_field(p, "role")),
                    printable(&text_field(p, "joined_at"))
                );
            }
            Ok(())
        }
        TeamAction::Invite {
            login,
            open,
            expires,
            team,
            json,
        } => invite(&api, m, login, open, expires, team, json).await,
        TeamAction::Invites { team, json } => {
            let team = api.team(m, team.as_deref()).await?;
            let id = text_field(&team, "id");
            let list = api
                .call(
                    m,
                    Method::GET,
                    &format!("/api/teams/{id}/invites"),
                    Value::Null,
                )
                .await?;
            if json {
                return print_json(&list, m);
            }
            let invites = list.as_array().cloned().unwrap_or_default();
            if invites.is_empty() {
                println!("{}", m.get("team.invites_none"));
            }
            for i in &invites {
                let to = i.get("login").and_then(Value::as_str).map_or_else(
                    || m.get("team.invite_open"),
                    |l| format!("@{}", printable(l)),
                );
                println!(
                    "{}\t{}\t{}",
                    printable(&text_field(i, "id")),
                    to,
                    printable(&text_field(i, "expires_at"))
                );
            }
            Ok(())
        }
        TeamAction::Uninvite { invite, team } => {
            let team = api.team(m, team.as_deref()).await?;
            let id = text_field(&team, "id");
            api.call(
                m,
                Method::DELETE,
                &format!("/api/teams/{id}/invites/{invite}"),
                Value::Null,
            )
            .await?;
            println!("{}", m.get("team.uninvited"));
            Ok(())
        }
        TeamAction::Join { code } => {
            let joined = join_team(&api, paths, m, &code).await?;
            let name = printable(&text_field(&joined, "team_name"));
            println!("{}", m.fmt("team.joined", &[("team", &name)]));
            Ok(())
        }
        TeamAction::Role { login, role, team } => {
            if role != "admin" && role != "member" {
                return Err(failure(EXIT_USAGE, m.get("error.team_role")));
            }
            let team = api.team(m, team.as_deref()).await?;
            let id = text_field(&team, "id");
            let member = api.member(m, &id, &login).await?;
            let account = text_field(&member, "account_id");
            api.call(
                m,
                Method::PUT,
                &format!("/api/teams/{id}/members/{account}/role"),
                json!({"role": role}),
            )
            .await?;
            let args = [
                ("login", printable(&text_field(&member, "login"))),
                ("role", role_text(m, &role)),
            ];
            println!("{}", fmt_owned(m, "team.role_set", &args));
            Ok(())
        }
        TeamAction::Remove { login, yes, team } => {
            let team = api.team(m, team.as_deref()).await?;
            let id = text_field(&team, "id");
            let member = api.member(m, &id, &login).await?;
            let who = printable(&text_field(&member, "login"));
            let name = printable(&text_field(&team, "name"));
            confirm(
                m,
                yes,
                &fmt_owned(
                    m,
                    "prompt.team_remove",
                    &[("login", who.clone()), ("team", name)],
                ),
            )?;
            let account = text_field(&member, "account_id");
            api.call(
                m,
                Method::DELETE,
                &format!("/api/teams/{id}/members/{account}"),
                Value::Null,
            )
            .await?;
            println!("{}", m.fmt("team.removed", &[("login", &who)]));
            Ok(())
        }
        TeamAction::Leave { yes, team } => {
            let team = api.team(m, team.as_deref()).await?;
            let id = text_field(&team, "id");
            let name = printable(&text_field(&team, "name"));
            confirm(m, yes, &m.fmt("prompt.team_leave", &[("team", &name)]))?;
            api.call(
                m,
                Method::POST,
                &format!("/api/teams/{id}/leave"),
                Value::Null,
            )
            .await?;
            println!("{}", m.fmt("team.left", &[("team", &name)]));
            Ok(())
        }
        TeamAction::Transfer { login, yes, team } => {
            let team = api.team(m, team.as_deref()).await?;
            let id = text_field(&team, "id");
            let member = api.member(m, &id, &login).await?;
            let who = printable(&text_field(&member, "login"));
            let name = printable(&text_field(&team, "name"));
            confirm(
                m,
                yes,
                &fmt_owned(
                    m,
                    "prompt.team_transfer",
                    &[("login", who.clone()), ("team", name)],
                ),
            )?;
            api.call(
                m,
                Method::POST,
                &format!("/api/teams/{id}/transfer"),
                json!({"account_id": text_field(&member, "account_id")}),
            )
            .await?;
            println!("{}", m.fmt("team.transferred", &[("login", &who)]));
            Ok(())
        }
        TeamAction::Rename { name, team } => {
            let team = api.team(m, team.as_deref()).await?;
            let id = text_field(&team, "id");
            api.call(
                m,
                Method::PATCH,
                &format!("/api/teams/{id}"),
                json!({"name": name}),
            )
            .await?;
            println!("{}", m.fmt("team.renamed", &[("team", &printable(&name))]));
            Ok(())
        }
        TeamAction::Delete {
            confirm: typed,
            team,
        } => {
            let team = api.team(m, team.as_deref()).await?;
            let id = text_field(&team, "id");
            let name = text_field(&team, "name");
            let typed = match typed {
                Some(t) => t,
                None if interactive() => {
                    eprintln!("{}", m.get("team.delete_warning"));
                    ask(&m.fmt("prompt.team_delete", &[("team", &printable(&name))]))
                        .unwrap_or_default()
                }
                None => {
                    return Err(failure(
                        EXIT_USAGE,
                        m.fmt("error.confirm_team_delete", &[("team", &printable(&name))]),
                    ));
                }
            };
            api.call(
                m,
                Method::DELETE,
                &format!("/api/teams/{id}"),
                json!({"confirm_name": typed}),
            )
            .await?;
            println!("{}", m.fmt("team.deleted", &[("team", &printable(&name))]));
            Ok(())
        }
    }
}

/// Creates a team and makes it the active one.
async fn create_team(
    api: &Api,
    paths: &StatePaths,
    m: &Messages,
    name: &str,
) -> Result<Value, Failure> {
    // First, so that a relay without teams is named as such.
    api.teams(m).await?;
    let team = api
        .call(m, Method::POST, "/api/teams", json!({"name": name}))
        .await?;
    remember(paths, m, &api.account, &text_field(&team, "id"))?;
    Ok(team)
}

/// Joins the team of an invite `code` (or link) and makes it the active one.
async fn join_team(
    api: &Api,
    paths: &StatePaths,
    m: &Messages,
    code: &str,
) -> Result<Value, Failure> {
    api.teams(m).await?;
    let body = json!({"code": invite_code(code)});
    let joined = api
        .call(m, Method::POST, "/api/invites/accept", body)
        .await?;
    remember(paths, m, &api.account, &text_field(&joined, "team_id"))?;
    Ok(joined)
}

/// Creates an invite for `login`, or an open one, and gives it with its link.
async fn create_invite(
    api: &Api,
    m: &Messages,
    team: &Value,
    login: Option<&str>,
    expires_in_secs: Option<i64>,
) -> Result<(Value, String), Failure> {
    let id = text_field(team, "id");
    let login = login.map(|l| l.trim_start_matches('@'));
    let created = api
        .call(
            m,
            Method::POST,
            &format!("/api/teams/{id}/invites"),
            json!({"login": login, "expires_in_secs": expires_in_secs}),
        )
        .await?;
    let code = text_field(&created, "code");
    let link = format!("{}/join/{code}", api.account.server.trim_end_matches('/'));
    Ok((created, link))
}

/// The account's team as the interface shows it. Names come from the relay and are made safe
/// to print here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Overview {
    /// In no team yet.
    None,
    /// In several, none of them active.
    Choose { teams: Vec<(String, String)> },
    Team {
        id: String,
        name: String,
        /// The person's role lets them invite; the relay has the last word.
        invites: bool,
        /// Login and role of each member.
        members: Vec<(String, String)>,
        /// The person's other teams, by id and name.
        others: Vec<(String, String)>,
    },
}

pub(crate) async fn overview(paths: &StatePaths, m: &Messages) -> Result<Overview, Failure> {
    let api = Api::new(paths, m)?;
    let teams = api.teams(m).await?;
    let named = |t: &Value| (text_field(t, "id"), printable(&text_field(t, "name")));
    let active = match (&api.account.team, teams.as_slice()) {
        (_, []) => return Ok(Overview::None),
        (_, [one]) => Some(one),
        (active, _) => teams
            .iter()
            .find(|t| active.as_deref() == Some(text_field(t, "id").as_str())),
    };
    let Some(team) = active else {
        return Ok(Overview::Choose {
            teams: teams.iter().map(named).collect(),
        });
    };
    let (id, name) = named(team);
    let path = format!("/api/teams/{id}/members");
    let members = api.call(m, Method::GET, &path, Value::Null).await?;
    let others = teams.iter().map(named).filter(|t| t.0 != id).collect();
    Ok(Overview::Team {
        id,
        name,
        invites: matches!(text_field(team, "role").as_str(), "owner" | "admin"),
        members: members
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| {
                (
                    printable(&text_field(p, "login")),
                    printable(&text_field(p, "role")),
                )
            })
            .collect(),
        others,
    })
}

/// A shared session's state as in `session_state.…`. A terminal without an agent has no state
/// to know, and says so.
fn shown_state(session: &Value) -> &'static str {
    let state = text_field(session, "state");
    let known = ["busy", "idle", "blocked", "offline", "hidden"];
    match known.into_iter().find(|k| *k == state) {
        Some(state) => state,
        None if text_field(session, "provider").is_empty() => "no_agent",
        None => "unknown",
    }
}

/// A session a teammate shares with this person, ready to print.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamShare {
    pub owner: String,
    pub alias: String,
    pub device: String,
    /// As in `session_state.…`.
    pub state: String,
}

pub(crate) async fn shared_with_me(
    paths: &StatePaths,
    m: &Messages,
) -> Result<Vec<TeamShare>, Failure> {
    let list = Api::new(paths, m)?
        .call(m, Method::GET, "/api/sessions", Value::Null)
        .await?;
    let share = |s: &Value| {
        let field = |key: &str| printable(&text_field(s, key));
        TeamShare {
            owner: field("owner"),
            alias: field("alias"),
            device: field("device"),
            state: shown_state(s).to_owned(),
        }
    };
    Ok(list.as_array().into_iter().flatten().map(share).collect())
}

/// A change to a team asked for in the interface. The caller has checked that a person asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Create(String),
    Join(String),
    /// For one login, or open to anyone with the code.
    Invite(Option<String>),
    Use(String),
}

/// What a change led to: a sentence for the person, and an invite's link.
pub(crate) async fn change(
    paths: &StatePaths,
    m: &Messages,
    change: Change,
) -> Result<(Option<String>, Option<String>), Failure> {
    let api = Api::new(paths, m)?;
    match change {
        Change::Create(name) => {
            create_team(&api, paths, m, &name).await?;
            Ok((None, None))
        }
        Change::Join(code) => {
            let joined = join_team(&api, paths, m, &code).await?;
            let name = printable(&text_field(&joined, "team_name"));
            Ok((Some(m.fmt("team.joined", &[("team", &name)])), None))
        }
        Change::Invite(login) => {
            let team = api.team(m, None).await?;
            let (_, link) = create_invite(&api, m, &team, login.as_deref(), None).await?;
            Ok((None, Some(printable(&link))))
        }
        Change::Use(id) => {
            remember(paths, m, &api.account, &id)?;
            Ok((None, None))
        }
    }
}

async fn invite(
    api: &Api,
    m: &Messages,
    login: Option<String>,
    open: bool,
    expires: Option<String>,
    team: Option<String>,
    json: bool,
) -> Outcome {
    // A named invite is the default; an open one must be asked for (`team-1` D-3).
    if login.is_some() == open {
        return Err(failure(EXIT_USAGE, m.get("error.invite_who")));
    }
    let expires_in_secs = match expires.as_deref() {
        None => None,
        Some(text) => Some(duration_secs(text).ok_or_else(|| {
            failure(
                EXIT_USAGE,
                m.fmt("error.duration", &[("value", &printable(text))]),
            )
        })?),
    };
    let team = api.team(m, team.as_deref()).await?;
    let (created, link) = create_invite(api, m, &team, login.as_deref(), expires_in_secs).await?;
    let code = text_field(&created, "code");
    if json {
        let mut out = created.clone();
        out["link"] = Value::String(link);
        return print_json(&out, m);
    }
    let to = login.map_or_else(
        || m.get("team.invite_open"),
        |l| format!("@{}", printable(l.trim_start_matches('@'))),
    );
    let args = [
        ("to", to),
        ("team", printable(&text_field(&team, "name"))),
        ("expires", printable(&text_field(&created, "expires_at"))),
        ("code", code),
        ("link", link),
    ];
    println!("{}", fmt_owned(m, "team.invited", &args));
    Ok(())
}

fn fmt_owned(m: &Messages, key: &str, args: &[(&str, String)]) -> String {
    let borrowed: Vec<(&str, &str)> = args.iter().map(|(k, v)| (*k, v.as_str())).collect();
    m.fmt(key, &borrowed)
}

/// Asks before an action others feel; `--yes` skips it, and a script without it is refused.
fn confirm(m: &Messages, yes: bool, prompt: &str) -> Outcome {
    if yes {
        return Ok(());
    }
    if !interactive() {
        return Err(failure(EXIT_USAGE, m.get("error.confirm_team")));
    }
    if confirmed(prompt) {
        Ok(())
    } else {
        Err(failure(EXIT_USAGE, m.get("error.cancelled")))
    }
}

fn remember(paths: &StatePaths, m: &Messages, current: &Account, team: &str) -> Outcome {
    let updated = Account {
        team: Some(team.to_owned()),
        ..current.clone()
    };
    account::save(paths, &updated).map_err(|e| unexpected(m, e))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn durations_and_invite_links() {
        assert_eq!(duration_secs("24h"), Some(86_400));
        assert_eq!(duration_secs("7d"), Some(604_800));
        assert_eq!(duration_secs("90s"), Some(90));
        assert_eq!(duration_secs("0h"), None);
        assert_eq!(duration_secs("h"), None);
        assert_eq!(duration_secs("5w"), None);
        assert_eq!(duration_secs("5ö"), None);
        assert_eq!(duration_secs(""), None);
        assert_eq!(
            invite_code("https://app.weavr.dev/join/wvi_ab12/"),
            "wvi_ab12"
        );
        assert_eq!(invite_code(" wvi_ab12 "), "wvi_ab12");
    }
}
