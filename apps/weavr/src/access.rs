//! `weavr grant`, `weavr grants`, `weavr revoke` (`policy-1` §8). Making and taking back grants
//! goes through the local service, which owns the sessions and checks that a person asks
//! (OQ-19); listing reads the relay directly.

use serde_json::Value;
use weavr_policy::Capability;

use crate::commands::{
    EXIT_REFUSED, EXIT_UNREACHABLE, EXIT_USAGE, Failure, Outcome, call, confirmed, failure,
    interactive, logged_in, print_json, printable, remote_failure, text_field, unexpected,
};
use crate::ipc::{Connection, Request, Response};
use crate::messages::Messages;
use crate::paths::StatePaths;
use crate::remote::{Method, Remote};

/// Default grant length when none is given (`policy-1` §5).
const DEFAULT_SECS: i64 = 3600;

pub(crate) struct Wanted {
    pub grantee: String,
    pub session: String,
    pub ask: bool,
    pub capabilities: Vec<String>,
    pub duration: Option<String>,
    pub team: Option<String>,
    pub yes: bool,
    pub json: bool,
}

/// The service's refusal codes as this surface says them.
fn service_failure(m: &Messages, target: &str, reply: Response) -> Failure {
    let code = match reply {
        Response::NotFound => {
            return failure(
                EXIT_UNREACHABLE,
                m.fmt("error.not_found", &[("target", target)]),
            );
        }
        Response::Ambiguous { .. } => {
            return failure(EXIT_USAGE, m.fmt("error.ambiguous", &[("target", target)]));
        }
        Response::Error { code } => code,
        other => return unexpected(m, format!("{other:?}")),
    };
    let (exit, key) = match code.as_str() {
        "refused_from_session" => (EXIT_REFUSED, "error.refused_from_session"),
        "caller_unverified" => (EXIT_REFUSED, "error.caller_unverified"),
        "not_logged_in" => (EXIT_USAGE, "error.login_needed"),
        "server:not_teammate" => (EXIT_REFUSED, "error.grant_not_teammate"),
        "server:team_required" => (EXIT_USAGE, "error.grant_team_required"),
        "server:capability_unavailable" => (EXIT_REFUSED, "error.grant_unavailable"),
        "server:team_policy_denied" => (EXIT_REFUSED, "error.grant_team_policy"),
        "server:invalid_duration" => (EXIT_USAGE, "error.grant_duration"),
        "server:not_found" => (EXIT_UNREACHABLE, "error.grant_not_found"),
        "server:unauthenticated" | "server:device_only" => (EXIT_REFUSED, "error.device_removed"),
        "server:unreachable" => (EXIT_UNREACHABLE, "error.grant_unreachable"),
        "server:invalid_request" => (EXIT_USAGE, "error.grant_invalid"),
        _ => return unexpected(m, code),
    };
    failure(exit, m.fmt(key, &[("login", target)]))
}

fn capability_text(m: &Messages, c: Capability) -> String {
    m.get(&format!("capability.{}", c.as_str()))
}

/// What the grant will hold: the `--ask` bundle and/or single capabilities.
fn wanted_capabilities(m: &Messages, w: &Wanted) -> Result<Vec<Capability>, Failure> {
    let mut caps = Vec::new();
    if w.ask {
        caps.extend(weavr_policy::bundle("ask").unwrap_or_default());
    }
    for name in &w.capabilities {
        match Capability::parse(name) {
            Some(c) => caps.push(c),
            None => {
                return Err(failure(
                    EXIT_USAGE,
                    m.fmt("error.capability_unknown", &[("name", &printable(name))]),
                ));
            }
        }
    }
    if caps.is_empty() {
        return Err(failure(EXIT_USAGE, m.get("error.grant_what")));
    }
    Ok(weavr_policy::normalize(&caps))
}

fn human_duration(secs: i64) -> String {
    match secs {
        s if s % 86_400 == 0 => format!("{}d", s / 86_400),
        s if s % 3600 == 0 => format!("{}h", s / 3600),
        s if s % 60 == 0 => format!("{}m", s / 60),
        s => format!("{s}s"),
    }
}

pub async fn grant(conn: &mut Connection, paths: &StatePaths, m: &Messages, w: Wanted) -> Outcome {
    logged_in(paths, m)?;
    let capabilities = wanted_capabilities(m, &w)?;
    let duration_secs = match w.duration.as_deref() {
        None => DEFAULT_SECS,
        Some(text) => crate::team::duration_secs(text).ok_or_else(|| {
            failure(
                EXIT_USAGE,
                m.fmt("error.duration", &[("value", &printable(text))]),
            )
        })?,
    };
    let session = match call(
        conn,
        m,
        Request::Resolve {
            target: w.session.clone(),
        },
    )
    .await?
    {
        Response::Session { session } => session,
        other => return Err(service_failure(m, &w.session, other)),
    };
    let who = format!("@{}", printable(w.grantee.trim_start_matches('@')));
    // The preview says what will and will not be possible before anything is saved (AC-10).
    let preview = weavr_policy::preview(&capabilities);
    let mut lines = vec![m.fmt(
        "grant.preview_can",
        &[("login", &who), ("alias", &printable(&session.alias))],
    )];
    for c in &preview.can {
        lines.push(format!("  ✓ {}", capability_text(m, *c)));
    }
    lines.push(m.get("grant.preview_cannot"));
    for c in &preview.cannot {
        lines.push(format!("  ✗ {}", capability_text(m, *c)));
    }
    lines.push(m.fmt(
        "grant.preview_until",
        &[("duration", &human_duration(duration_secs))],
    ));
    let preview_text = lines.join("\n");
    if !w.yes {
        if !interactive() {
            println!("{preview_text}");
            return Err(failure(EXIT_USAGE, m.get("error.confirm_grant")));
        }
        eprintln!("{preview_text}");
        if !confirmed(&m.get("prompt.grant")) {
            return Err(failure(EXIT_USAGE, m.get("error.cancelled")));
        }
    }
    let request = Request::Grant {
        grantee: w.grantee.trim_start_matches('@').to_owned(),
        target: session.id.clone(),
        capabilities: capabilities.iter().map(|c| c.as_str().to_owned()).collect(),
        duration_secs,
        team: w.team.clone(),
    };
    match call(conn, m, request).await? {
        // Making a grant never answers "not found" on a relay that has grants: an older one.
        Response::Error { code } if code == "server:not_found" => {
            let server = crate::account::load(paths)
                .map(|a| a.server)
                .unwrap_or_default();
            Err(failure(
                EXIT_USAGE,
                m.fmt("error.server_unsupported", &[("server", &server)]),
            ))
        }
        Response::Json { value } => {
            if w.json {
                return print_json(&value, m);
            }
            println!(
                "{}",
                m.fmt(
                    "grant.saved",
                    &[
                        ("login", &who),
                        ("alias", &printable(&session.alias)),
                        ("until", &printable(&text_field(&value, "expires_at"))),
                    ]
                )
            );
            Ok(())
        }
        other => Err(service_failure(m, &who, other)),
    }
}

async fn fetch(paths: &StatePaths, m: &Messages) -> Result<Value, Failure> {
    let (current, credential) = logged_in(paths, m)?;
    match Remote::new(&current.server)
        .api(Method::GET, "/api/grants", &credential, Value::Null)
        .await
    {
        Ok(v) => Ok(v),
        Err(crate::remote::RemoteError::Failed(404, _)) => Err(failure(
            EXIT_USAGE,
            m.fmt("error.server_unsupported", &[("server", &current.server)]),
        )),
        Err(e) => Err(remote_failure(m, &current.server, e)),
    }
}

fn caps_of(m: &Messages, grant: &Value) -> String {
    grant["capabilities"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c.as_str().and_then(Capability::parse))
        .map(|c| capability_text(m, c))
        .collect::<Vec<_>>()
        .join(", ")
}

pub async fn list(paths: &StatePaths, m: &Messages, json: bool) -> Outcome {
    let grants = fetch(paths, m).await?;
    if json {
        return print_json(&grants, m);
    }
    let given = grants["given"].as_array().cloned().unwrap_or_default();
    let received = grants["received"].as_array().cloned().unwrap_or_default();
    println!("{}", m.get("grants.given"));
    if given.is_empty() {
        println!("  {}", m.get("grants.none"));
    }
    for g in &given {
        println!(
            "  @{}\t{}\t{}\t{}",
            printable(&text_field(g, "grantee")),
            printable(&text_field(g, "session_alias")),
            caps_of(m, g),
            printable(&text_field(g, "expires_at"))
        );
    }
    println!("{}", m.get("grants.received"));
    if received.is_empty() {
        println!("  {}", m.get("grants.none"));
    }
    for g in &received {
        println!(
            "  @{}/{}\t{}\t{}\t{}",
            printable(&text_field(g, "owner")),
            printable(&text_field(g, "session_alias")),
            printable(&text_field(g, "owner_device")),
            caps_of(m, g),
            printable(&text_field(g, "expires_at"))
        );
    }
    Ok(())
}

pub async fn revoke(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    targets: &[String],
    capability: Option<String>,
    all: bool,
) -> Outcome {
    if let Some(c) = capability.as_deref()
        && Capability::parse(c).is_none()
    {
        return Err(failure(
            EXIT_USAGE,
            m.fmt("error.capability_unknown", &[("name", &printable(c))]),
        ));
    }
    match (all, targets) {
        (true, [session]) => {
            match call(
                conn,
                m,
                Request::RevokeSession {
                    target: session.clone(),
                },
            )
            .await?
            {
                Response::Json { .. } => {
                    println!(
                        "{}",
                        m.fmt("revoke.session", &[("alias", &printable(session))])
                    );
                    Ok(())
                }
                other => Err(service_failure(m, session, other)),
            }
        }
        (false, [grantee, session]) => {
            let login = grantee.trim_start_matches('@').to_lowercase();
            let grants = fetch(paths, m).await?;
            let matching: Vec<String> = grants["given"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|g| text_field(g, "grantee").to_lowercase() == login)
                .filter(|g| {
                    text_field(g, "session_alias") == *session
                        || text_field(g, "session_id") == *session
                })
                .map(|g| text_field(g, "id"))
                .collect();
            if matching.is_empty() {
                return Err(failure(EXIT_UNREACHABLE, m.get("error.grant_not_found")));
            }
            for id in matching {
                let request = Request::Revoke {
                    grant_id: id,
                    capability: capability.clone(),
                };
                match call(conn, m, request).await? {
                    Response::Json { .. } => {}
                    other => return Err(service_failure(m, grantee, other)),
                }
            }
            let key = if capability.is_some() {
                "revoke.capability"
            } else {
                "revoke.grant"
            };
            println!(
                "{}",
                m.fmt(
                    key,
                    &[
                        ("login", &format!("@{}", printable(&login))),
                        ("alias", &printable(session)),
                        (
                            "capability",
                            &capability
                                .as_deref()
                                .and_then(Capability::parse)
                                .map(|c| capability_text(m, c))
                                .unwrap_or_default()
                        ),
                    ]
                )
            );
            Ok(())
        }
        _ => Err(failure(EXIT_USAGE, m.get("error.revoke_usage"))),
    }
}
