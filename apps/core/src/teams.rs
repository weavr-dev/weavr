//! This account's teams (`team-1`). The rules (roles, invites, last owner) are the relay's;
//! here is which team and member a person means. A change names both by id: a surface asks
//! [`find`] first, and can so say what the change would hit.

use serde_json::{Value, json};

use crate::account::Account;
use crate::credentials;
use crate::desk::{Desk, id_in_url, text};
use crate::devices::not_saved;
use crate::ipc::{Response, refusal};
use crate::paths::StatePaths;
use crate::relay::Method;

type Reply = Result<Response, Response>;

async fn all(desk: &Desk) -> Result<Vec<Value>, Response> {
    let list = desk.list("/api/teams").await?;
    Ok(list.as_array().cloned().unwrap_or_default())
}

/// The team commands act on when none is named: the active one, or the only one.
fn active<'a>(account: &Account, teams: &'a [Value]) -> Option<&'a Value> {
    let chosen = account.team.as_deref();
    let found = teams.iter().find(|t| t["id"].as_str() == chosen);
    match (found.filter(|_| chosen.is_some()), teams) {
        (Some(team), _) => Some(team),
        (None, [one]) => Some(one),
        _ => None,
    }
}

fn pick(account: &Account, teams: &[Value], wanted: Option<&str>) -> Result<Value, Response> {
    let Some(wanted) = wanted else {
        let none = match teams {
            [] => "no_team",
            _ => "team_choose",
        };
        return active(account, teams).cloned().ok_or_else(|| refusal(none));
    };
    let lower = wanted.to_lowercase();
    let mut found = teams
        .iter()
        .filter(|t| text(t, "id") == wanted || text(t, "name").to_lowercase() == lower);
    match (found.next(), found.next()) {
        (Some(one), None) => Ok(one.clone()),
        (None, _) => Err(refusal("team_unknown")),
        _ => Err(refusal("team_ambiguous")),
    }
}

pub async fn list(paths: &StatePaths) -> Reply {
    let desk = Desk::open(paths)?;
    let teams = all(&desk).await?;
    let active = active(&desk.account, &teams).map(|t| text(t, "id"));
    Ok(Response::Teams { teams, active })
}

/// The member whom a person means by `login`: whoever has it on the list of known people, and
/// otherwise whom the relay calls that now (`conversation-10` N-11).
fn member<'a>(members: &'a Value, login: &str) -> Option<&'a Value> {
    let login = login.trim_start_matches('@').to_lowercase();
    let all = || members.as_array().into_iter().flatten();
    let has = |p: &Value, field: &str| text(p, field).to_lowercase() == login;
    let is_known = |p: &&Value| p["known"] != false;
    let known = all().filter(is_known).find(|p| has(p, "login"));
    let called = || all().find(|p| has(p, "called"));
    known
        .or_else(called)
        .or_else(|| all().find(|p| has(p, "login")))
}

/// The team `wanted` names, by name or id, or the active one; and in it the member with a
/// login (`@` optional). `name` puts the logins that are known here into the relay's answer.
pub async fn find(
    paths: &StatePaths,
    wanted: Option<&str>,
    login: Option<&str>,
    name: impl Fn(&mut Value),
) -> Reply {
    let desk = Desk::open(paths)?;
    let team = pick(&desk.account, &all(&desk).await?, wanted)?;
    let member = match login {
        None => None,
        Some(login) => {
            let path = format!("/api/teams/{}/members", id_in_url(&text(&team, "id"))?);
            let mut members = desk.get(&path).await?;
            name(&mut members);
            let found = member(&members, login).cloned();
            Some(found.ok_or_else(|| refusal("member_not_found"))?)
        }
    };
    Ok(Response::TeamFound { team, member })
}

/// Something of one team, by its id.
async fn of(
    paths: &StatePaths,
    team: &str,
    rest: &str,
    method: Method,
    body: Value,
) -> Result<Value, Response> {
    let path = format!("/api/teams/{}{rest}", id_in_url(team)?);
    Desk::open(paths)?.call(method, &path, body).await
}

pub async fn members(paths: &StatePaths, team: &str, name: impl Fn(&mut Value)) -> Reply {
    let mut value = of(paths, team, "/members", Method::GET, Value::Null).await?;
    name(&mut value);
    Ok(Response::Json { value })
}

pub async fn invites(paths: &StatePaths, team: &str) -> Reply {
    let value = of(paths, team, "/invites", Method::GET, Value::Null).await?;
    Ok(Response::Json { value })
}

/// The sessions teammates share with this person.
pub async fn sessions(paths: &StatePaths) -> Reply {
    let value = Desk::open(paths)?.list("/api/sessions").await?;
    Ok(Response::Json { value })
}

/// Grants this account gave and got.
pub async fn grants(paths: &StatePaths) -> Reply {
    let value = Desk::open(paths)?.list("/api/grants").await?;
    Ok(Response::Json { value })
}

fn remember(paths: &StatePaths, account: &Account, team: &str) -> Result<(), Response> {
    credentials::change(paths, account, |a| a.team = Some(team.to_owned())).map_err(not_saved)
}

/// Makes a team the one commands act on.
pub fn choose(paths: &StatePaths, team: &str) -> Reply {
    let account = crate::account::load(paths).ok_or_else(|| refusal("not_logged_in"))?;
    remember(paths, &account, id_in_url(team)?)?;
    Ok(Response::Saved)
}

/// Creates a team and makes it the active one.
pub async fn create(paths: &StatePaths, name: &str) -> Reply {
    let desk = Desk::open(paths)?;
    // First, so that a relay without teams is named as such.
    all(&desk).await?;
    let body = json!({"name": name});
    let value = desk.call(Method::POST, "/api/teams", body).await?;
    remember(paths, &desk.account, &text(&value, "id"))?;
    Ok(Response::Json { value })
}

/// The code inside an invite link (`…/join/wvi_…`), or the code itself.
fn invite_code(text: &str) -> &str {
    let text = text.trim().trim_end_matches('/');
    text.rsplit('/').next().unwrap_or_default()
}

/// Joins the team of an invite's code or link and makes it the active one.
pub async fn join(paths: &StatePaths, invite: &str) -> Reply {
    let desk = Desk::open(paths)?;
    all(&desk).await?;
    let body = json!({"code": invite_code(invite)});
    let value = desk.call(Method::POST, "/api/invites/accept", body).await?;
    remember(paths, &desk.account, &text(&value, "team_id"))?;
    Ok(Response::Json { value })
}

/// Creates an invite for `login`, or an open one, and gives it with its link.
pub async fn invite(
    paths: &StatePaths,
    team: &str,
    login: Option<&str>,
    expires_in_secs: Option<i64>,
) -> Reply {
    let desk = Desk::open(paths)?;
    let path = format!("/api/teams/{}/invites", id_in_url(team)?);
    let login = login.map(|l| l.trim_start_matches('@'));
    let body = json!({"login": login, "expires_in_secs": expires_in_secs});
    let invite = desk.call(Method::POST, &path, body).await?;
    let server = desk.account.server.trim_end_matches('/');
    let link = format!("{server}/join/{}", text(&invite, "code"));
    Ok(Response::TeamInvited { invite, link })
}

pub async fn uninvite(paths: &StatePaths, team: &str, invite: &str) -> Reply {
    let rest = format!("/invites/{}", id_in_url(invite)?);
    of(paths, team, &rest, Method::DELETE, Value::Null).await?;
    Ok(Response::Saved)
}

pub async fn role(paths: &StatePaths, team: &str, member: &str, role: &str) -> Reply {
    if role != "admin" && role != "member" {
        return Err(refusal("invalid_role"));
    }
    let rest = format!("/members/{}/role", id_in_url(member)?);
    of(paths, team, &rest, Method::PUT, json!({"role": role})).await?;
    Ok(Response::Saved)
}

pub async fn remove(paths: &StatePaths, team: &str, member: &str) -> Reply {
    let rest = format!("/members/{}", id_in_url(member)?);
    of(paths, team, &rest, Method::DELETE, Value::Null).await?;
    Ok(Response::Saved)
}

pub async fn leave(paths: &StatePaths, team: &str) -> Reply {
    of(paths, team, "/leave", Method::POST, Value::Null).await?;
    Ok(Response::Saved)
}

pub async fn transfer(paths: &StatePaths, team: &str, member: &str) -> Reply {
    let body = json!({"account_id": member});
    of(paths, team, "/transfer", Method::POST, body).await?;
    Ok(Response::Saved)
}

pub async fn rename(paths: &StatePaths, team: &str, name: &str) -> Reply {
    of(paths, team, "", Method::PATCH, json!({"name": name})).await?;
    Ok(Response::Saved)
}

/// Deletes a team for everyone. The relay compares the name its person typed.
pub async fn delete(paths: &StatePaths, team: &str, confirm_name: &str) -> Reply {
    let body = json!({"confirm_name": confirm_name});
    of(paths, team, "", Method::DELETE, body).await?;
    Ok(Response::Saved)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn invite_links_and_codes() {
        let link = "https://app.weavr.dev/join/wvi_ab12/";
        assert_eq!(invite_code(link), "wvi_ab12");
        assert_eq!(invite_code(" wvi_ab12 "), "wvi_ab12");
    }

    /// `conversation-10` N-11: a name that somebody has here is theirs, whoever else the relay calls
    /// so.
    #[test]
    fn which_member_a_person_means() {
        let members = json!([
            {"account_id": "acc_new", "login": "Deniz", "known": false},
            {"account_id": "acc_mert", "login": "mert", "called": "mert-k"},
            {"account_id": "acc_deniz", "login": "deniz"},
            {"account_id": "acc_can", "login": "can", "called": "elif"},
            {"account_id": "acc_elif", "login": "elif"},
            {"account_id": "acc_ada", "login": "ada", "known": false},
        ]);
        for (login, account) in [
            ("@deniz", Some("acc_deniz")),
            ("mert", Some("acc_mert")),
            ("Mert-K", Some("acc_mert")),
            ("elif", Some("acc_elif")),
            ("ada", Some("acc_ada")),
            ("umut", None),
        ] {
            let found = member(&members, login).map(|p| text(p, "account_id"));
            assert_eq!(found.as_deref(), account, "{login}");
        }
    }

    #[test]
    fn which_team_a_person_means() {
        let account = |team: Option<&str>| Account {
            server: String::new(),
            account_id: String::new(),
            login: "elif".into(),
            device_id: String::new(),
            device_name: String::new(),
            team: team.map(str::to_owned),
        };
        let teams = [
            json!({"id": "team_1", "name": "Site"}),
            json!({"id": "team_2", "name": "Shop"}),
            json!({"id": "team_3", "name": "shop"}),
        ];
        let id = |account: &Account, teams: &[Value], wanted| {
            pick(account, teams, wanted).map(|t| text(&t, "id"))
        };
        let (none, second, gone) = (account(None), account(Some("team_2")), account(Some("x")));
        assert_eq!(id(&second, &teams, None).unwrap(), "team_2");
        assert_eq!(id(&second, &teams, Some("site")).unwrap(), "team_1");
        assert_eq!(id(&none, &teams, Some("team_3")).unwrap(), "team_3");
        assert_eq!(
            id(&gone, &teams[..1], None).unwrap(),
            "team_1",
            "the only one"
        );
        for (account, teams, wanted, code) in [
            (&none, &teams[..0], None, "no_team"),
            (&none, &teams[..], None, "team_choose"),
            (&gone, &teams[..], None, "team_choose"),
            (&none, &teams[..], Some("Shop"), "team_ambiguous"),
            (&none, &teams[..], Some("x"), "team_unknown"),
        ] {
            assert_eq!(id(account, teams, wanted), Err(refusal(code)));
        }
    }
}
