//! `weavr team computers`, `weavr team compare`, `weavr team confirm`, `weavr devices code` and
//! `weavr devices confirm` (`conversation-10` section 5): whom this computer knows, and what its person may do about it. Which computer may be
//! confirmed, and how, is the service's (WR-ARC-02).

use std::time::{Duration, Instant};

use weavr_client::{
    KnownBy, KnownComputer, KnownPerson, LineCase, PairCode, TalkLine, TalkList, now_ms,
};

use weavr_types::iso8601_utc;

use crate::account::Account;
use crate::commands::{
    EXIT_REFUSED, EXIT_TIMED_OUT, EXIT_UNEXPECTED, EXIT_UNREACHABLE, EXIT_USAGE, Failure, Outcome,
    account_failure, ask, confirm, failure, interactive, print_json, printable, remote_failure,
    unexpected, unknown_to_service,
};
use crate::ipc::{Connection, Request, Response};
use crate::messages::Messages;

/// Asks the service, and says it where this version does not have what is asked for.
async fn call(
    conn: &mut Connection,
    m: &Messages,
    server: &str,
    request: Request,
) -> Result<Response, Failure> {
    match conn.call(request).await.map_err(|e| unexpected(m, e))? {
        reply @ (Response::Error { .. } | Response::RelayRefused { .. }) => {
            Err(refused(m, server, reply))
        }
        reply => Ok(reply),
    }
}

fn refused(m: &Messages, server: &str, reply: Response) -> Failure {
    let known = match &reply {
        Response::Error { code } => match code.as_str() {
            code if unknown_to_service(code) => (EXIT_UNEXPECTED, "error.computers_unavailable"),
            "computer_not_confirmable" => (EXIT_REFUSED, "error.computer_not_confirmable"),
            "computer_not_saved" => (EXIT_UNEXPECTED, "error.computer_not_saved"),
            "list_unreadable" => (EXIT_UNEXPECTED, "error.computers_unreadable"),
            "code_not_accepted" => (EXIT_REFUSED, "error.code_not_accepted"),
            "nobody_to_compare" => (EXIT_REFUSED, "error.nobody_to_compare"),
            "key_unreadable" => (EXIT_UNEXPECTED, "error.key_unreadable"),
            "key_lost" => (EXIT_USAGE, "error.key_lost"),
            "key_not_kept" => (EXIT_UNEXPECTED, "error.key_not_kept"),
            "server_too_old" => (EXIT_UNREACHABLE, "error.computers_server_old"),
            "not_linked" => (EXIT_UNREACHABLE, "error.computers_not_linked"),
            _ => return account_failure(m, server, "", remote_failure, reply),
        },
        _ => return account_failure(m, server, "", remote_failure, reply),
    };
    failure(known.0, m.get(known.1))
}

async fn people(
    conn: &mut Connection,
    m: &Messages,
    server: &str,
    team: Option<String>,
) -> Result<Vec<KnownPerson>, Failure> {
    match call(conn, m, server, Request::Computers { team }).await? {
        Response::Computers { people } => Ok(people),
        other => Err(unexpected(m, format!("{other:?}"))),
    }
}

/// Fails where this version of Weavr does not have it, before anything else is asked.
pub(crate) async fn are_known(conn: &mut Connection, m: &Messages, server: &str) -> Outcome {
    people(conn, m, server, None).await.map(|_| ())
}

fn how(m: &Messages, computer: &KnownComputer) -> String {
    let known = m.get(match computer.known {
        KnownBy::FirstSight => "computers.first_sight",
        KnownBy::Code => "computers.code",
        KnownBy::Introduced => "computers.introduced",
        KnownBy::Press => "computers.press",
        KnownBy::Gone => "computers.gone",
        KnownBy::NotConfirmed => "computers.not_confirmed",
    });
    match computer.has_key || computer.known == KnownBy::Gone {
        true => known,
        false => format!("{known}; {}", m.get("computers.without_key")),
    }
}

/// Its name, with the one under which it was first known here where that is another one.
fn called(m: &Messages, computer: &KnownComputer) -> String {
    let name = printable(&computer.name);
    match &computer.before {
        Some(before) => m.fmt(
            "computers.before",
            &[("name", &name), ("before", &printable(before))],
        ),
        None => name,
    }
}

/// What to ask before a computer is taken out of the account: under which names it is known here,
/// and since when. `None` where the service does not say it.
pub(crate) async fn before_removing(
    conn: &mut Connection,
    m: &Messages,
    device: &str,
) -> Option<(String, String)> {
    let known = conn.call(Request::Computers { team: None }).await.ok()?;
    let Response::Computers { people } = known else {
        return None;
    };
    known_as(m, &people, device)
}

fn known_as(m: &Messages, people: &[KnownPerson], device: &str) -> Option<(String, String)> {
    let mut all = people.iter().flat_map(|person| &person.computers);
    let its = all.find(|c| c.device == device && c.since_ms > 0)?;
    let day = iso8601_utc(its.since_ms).get(..10)?.to_owned();
    Some((called(m, its), day))
}

/// A row for each computer, and for whoever has none; then what waits for the person here.
fn rows(m: &Messages, me: &str, people: &[KnownPerson]) -> Vec<String> {
    let mut rows = vec![m.get("computers.header")];
    let mut waits = Vec::new();
    for person in people {
        let is_me = person.account == me;
        let login = printable(&person.login);
        let who = match is_me {
            true => m.fmt("computers.you", &[("login", &login)]),
            false => format!("@{login}"),
        };
        if person.computers.is_empty() {
            let none = if is_me {
                "computers.no_other"
            } else {
                "computers.none"
            };
            rows.push(format!("{who}\t-\t{}", m.get(none)));
        }
        for computer in &person.computers {
            let (name, all) = (printable(&computer.name), called(m, computer));
            rows.push(format!("{who}\t{all}\t{}", how(m, computer)));
            let names = [("login", &*login), ("computer", &*name)];
            if computer.by_press {
                let names = [("login", &*login), ("computer", &*all)];
                waits.push(m.fmt("computers.ask_them", &names));
            } else if is_me && computer.known == KnownBy::NotConfirmed && computer.has_key {
                waits.push(m.fmt("computers.ask_code", &names));
            }
        }
    }
    if !waits.is_empty() {
        rows.push(String::new());
    }
    rows.extend(waits);
    rows
}

pub(crate) async fn list(
    conn: &mut Connection,
    m: &Messages,
    account: &Account,
    team: String,
    json: bool,
) -> Outcome {
    let mut all = people(conn, m, &account.server, None).await?;
    let others = people(conn, m, &account.server, Some(team)).await?;
    all.extend(
        others
            .into_iter()
            .filter(|p| p.account != account.account_id),
    );
    if json {
        let all = serde_json::to_value(all).map_err(|e| unexpected(m, e))?;
        return print_json(&all, m);
    }
    for row in rows(m, &account.account_id, &all) {
        println!("{row}");
    }
    Ok(())
}

/// Which computer of `person` waits for a word of whoever sits here; `wanted`: its name or id.
fn waiting<'a>(
    m: &Messages,
    login: &str,
    person: Option<&'a KnownPerson>,
    wanted: Option<&str>,
) -> Result<&'a KnownComputer, Failure> {
    let is_wanted = |c: &&KnownComputer| {
        let names = || [Some(&c.name), c.before.as_ref()].into_iter().flatten();
        wanted.is_none_or(|w| {
            c.device == w || names().any(|name| name.to_lowercase() == w.to_lowercase())
        })
    };
    let computers = person.into_iter().flat_map(|p| &p.computers);
    let waits: Vec<_> = computers.filter(|c| c.by_press).filter(is_wanted).collect();
    match waits.as_slice() {
        [one] => Ok(one),
        [] => {
            let nothing = m.fmt("error.computer_nothing_to_confirm", &[("login", login)]);
            Err(failure(EXIT_REFUSED, nothing))
        }
        several => {
            let names = several
                .iter()
                .map(|c| format!("\"{}\" ({})", called(m, c), printable(&c.device)));
            let names = names.collect::<Vec<_>>().join(", ");
            let names = [("login", login), ("names", &names)];
            Err(failure(EXIT_USAGE, m.fmt("error.computer_which", &names)))
        }
    }
}

/// "It is elif" (N-4).
pub(crate) async fn confirm_theirs(
    conn: &mut Connection,
    m: &Messages,
    server: &str,
    (team, account, login): (String, String, String),
    wanted: Option<&str>,
    yes: bool,
) -> Outcome {
    let known = people(conn, m, server, Some(team)).await?;
    let login = printable(&login);
    let person = known.iter().find(|p| p.account == account);
    let computer = waiting(m, &login, person, wanted)?;
    let name = called(m, computer);
    let names = [("login", &*login), ("computer", &*name)];
    let texts = ("error.confirm_computer", "prompt.confirm_computer");
    confirm(m, yes, texts, &names)?;
    let device = computer.device.clone();
    call(conn, m, server, Request::ComputerConfirm { device }).await?;
    println!("{}", m.fmt("computers.confirmed", &names));
    Ok(())
}

/// Takes the code that the person's own new computer shows (N-5).
pub(crate) async fn confirm_own(
    conn: &mut Connection,
    m: &Messages,
    server: &str,
    device: String,
    name: &str,
) -> Outcome {
    let name = printable(name);
    let names = [("computer", &*name)];
    let code = typed(m, &m.fmt("prompt.computer_code", &names))?;
    let request = Request::CodeEnter {
        code,
        account: None,
        device: Some(device),
    };
    match call(conn, m, server, request).await? {
        Response::Compared { .. } => {
            println!("{}", m.fmt("devices.confirmed", &names));
            Ok(())
        }
        other => Err(unexpected(m, format!("{other:?}"))),
    }
}

/// What a person types. Not from the command line, where others could read it.
fn typed(m: &Messages, prompt: &str) -> Result<PairCode, Failure> {
    if !interactive() {
        return Err(failure(EXIT_USAGE, m.get("error.computer_code_person")));
    }
    Ok(PairCode(ask(prompt).unwrap_or_default()))
}

/// With whom this computer is compared.
pub(crate) struct Teammate {
    pub account: String,
    pub login: String,
}

/// Takes the code that a teammate reads out (N-6).
pub(crate) async fn enter_theirs(
    conn: &mut Connection,
    m: &Messages,
    server: &str,
    who: &Teammate,
) -> Outcome {
    let login = printable(&who.login);
    let request = Request::CodeEnter {
        code: typed(m, &m.fmt("prompt.compare_code", &[("login", &login)]))?,
        account: Some(who.account.clone()),
        device: None,
    };
    match call(conn, m, server, request).await? {
        Response::Compared { computer, .. } => {
            let name = printable(&computer.name);
            let names = [("login", &*login), ("computer", &*name)];
            println!("{}", m.fmt("computers.compared", &names));
            Ok(())
        }
        other => Err(unexpected(m, format!("{other:?}"))),
    }
}

/// What became of a code that is shown, as far as it is over.
#[derive(Debug, PartialEq, Eq)]
enum Fate {
    /// By this computer.
    Taken(String),
    UsedUp,
}

/// What the service says among its lines of a code that was shown `since` then for `account`.
fn fate(lines: &[TalkLine], account: &str, since: i64) -> Option<Fate> {
    let news = lines.iter().filter(|line| line.at_ms >= since);
    { news }.find_map(|line| match line.case {
        LineCase::Compared if line.account.as_deref() == Some(account) => {
            Some(Fate::Taken(line.computer.clone().unwrap_or_default()))
        }
        LineCase::CodeUsedUp => Some(Fate::UsedUp),
        _ => None,
    })
}

/// Shows this computer's code, for a teammate or for one's own other computer, and waits until it
/// was taken, used up or over.
pub(crate) async fn show_code(
    conn: &mut Connection,
    m: &Messages,
    here: &Account,
    who: Option<&Teammate>,
) -> Outcome {
    // It can be taken as soon as the service knows it, so before its answer is here.
    let since = now_ms();
    let server = &here.server;
    let account = who.map(|who| who.account.clone());
    let shown = call(conn, m, server, Request::CodeShow { account }).await?;
    let Response::CodeShown {
        code,
        expires_in_secs,
    } = shown
    else {
        return Err(unexpected(m, "no code"));
    };
    let ends = Instant::now() + Duration::from_secs(expires_in_secs.into());
    let login = who.map(|who| printable(&who.login)).unwrap_or_default();
    let (me, name) = (printable(&here.login), printable(&here.device_name));
    let minutes = expires_in_secs.div_ceil(60).to_string();
    let what = match who {
        Some(_) => m.fmt(
            "computers.code_theirs",
            &[("login", &login), ("me", &me), ("minutes", &minutes)],
        ),
        None => m.fmt(
            "computers.code_own",
            &[("computer", &name), ("minutes", &minutes)],
        ),
    };
    println!(
        "\n    {}\n\n{what}\n{}",
        code.0,
        m.get("computers.code_waits")
    );

    let whose = who.map_or(&here.account_id, |who| &who.account);
    let mut known = None;
    while Instant::now() < ends {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let sealed = true;
        let list = match call(conn, m, server, Request::Talk { known, sealed }).await? {
            Response::Talk(list) => list,
            other => return Err(unexpected(m, format!("{other:?}"))),
        };
        let TalkList {
            revision, lines, ..
        } = *list;
        known = Some(revision);
        match fate(&lines.unwrap_or_default(), whose, since) {
            None => {}
            Some(Fate::UsedUp) => {
                return Err(failure(EXIT_REFUSED, m.get("error.code_used_up")));
            }
            Some(Fate::Taken(computer)) => {
                let computer = printable(&computer);
                let names = [("login", &*login), ("computer", &*computer)];
                println!(
                    "{}",
                    match who {
                        Some(_) => m.fmt("computers.compared", &names),
                        None => m.fmt("computers.code_taken", &names[1..]),
                    }
                );
                return Ok(());
            }
        }
    }
    Err(failure(EXIT_TIMED_OUT, m.get("error.code_time_over")))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn computer(name: &str, known: KnownBy, has_key: bool, by_press: bool) -> KnownComputer {
        KnownComputer {
            device: format!("dev_{name}"),
            name: name.into(),
            known,
            has_key,
            by_press,
            before: None,
            since_ms: 0,
        }
    }

    fn person(login: &str, computers: Vec<KnownComputer>) -> KnownPerson {
        KnownPerson {
            account: format!("acc_{login}"),
            login: login.into(),
            computers,
        }
    }

    /// AC-26: the same as the app says, for each way of 3.2 and in both languages.
    #[test]
    fn ac_26_the_list_says_how_each_computer_is_known() {
        use KnownBy::*;
        let ways = [FirstSight, Code, Introduced, Press, Gone, NotConfirmed];
        for language in ["en", "tr"] {
            let m = Messages::for_language(language);
            let its = ways.map(|way| computer("PC", way, true, false)).to_vec();
            let said = rows(&m, "acc_deniz", &[person("elif", its)]);
            let mut words: Vec<_> = said[1..]
                .iter()
                .map(|r| r.split('\t').nth(2).unwrap())
                .collect();
            assert!(words.iter().all(|w| !w.contains("computers.")), "{words:?}");
            words.sort_unstable();
            words.dedup();
            assert_eq!(words.len(), ways.len());
        }
    }

    #[test]
    fn the_list_names_what_waits_for_the_person_here() {
        let m = Messages::for_language("en");
        let all = [
            person(
                "deniz",
                vec![computer("Laptop", KnownBy::NotConfirmed, true, false)],
            ),
            person(
                "elif",
                vec![
                    computer("Desk\u{1b}[2Jtop", KnownBy::NotConfirmed, true, true),
                    computer("Old", KnownBy::FirstSight, false, false),
                ],
            ),
            person("mert", vec![]),
        ];
        let said = rows(&m, "acc_deniz", &all).join("\n");
        assert_eq!(
            said,
            "\
PERSON\tCOMPUTER\tHOW IT IS KNOWN HERE
you, @deniz\tLaptop\tnot confirmed
@elif\tDesk[2Jtop\tnot confirmed
@elif\tOld\tknown since it was first seen here; Weavr is old there, or cannot keep a key
@mert\t-\tno computer is known

\"Laptop\" is new in your account. If it is yours: weavr devices confirm \"Laptop\"
Somebody writes as @elif from \"Desk[2Jtop\". Call @elif and ask, then: weavr team confirm @elif"
        );
        let alone = rows(&m, "acc_deniz", &[person("deniz", vec![])]);
        assert_eq!(alone[1..], ["you, @deniz\t-\tno other computer"]);
    }

    /// N-7: a name is what the server says, so the one from before stands beside it.
    #[test]
    fn n_7_a_computer_with_another_name_is_shown_with_both() {
        for (language, both) in [
            ("en", "Laptop, before: Desktop"),
            ("tr", "Laptop, önceden: Desktop"),
        ] {
            let m = Messages::for_language(language);
            let renamed = KnownComputer {
                before: Some("Desktop".into()),
                since_ms: 1_764_720_000_000,
                ..computer("Laptop", KnownBy::NotConfirmed, true, true)
            };
            let all = [person("elif", vec![renamed])];
            assert!(rows(&m, "acc_deniz", &all)[1].contains(&format!("\t{both}\t")));
            let known = known_as(&m, &all, "dev_Laptop").unwrap();
            assert_eq!(known, (both.to_owned(), "2025-12-03".to_owned()));
            assert_eq!(known_as(&m, &all, "dev_other"), None);
            // By either name: the person knows the one, the server says the other.
            for wanted in ["laptop", "desktop"] {
                assert!(waiting(&m, "elif", Some(&all[0]), Some(wanted)).is_ok());
            }
            let asks = m.fmt(
                "prompt.device_remove_known",
                &[("name", both), ("day", &known.1)],
            );
            assert!(asks.contains(both) && asks.contains("2025-12-03"), "{asks}");
        }
    }

    #[test]
    fn a_press_is_for_one_computer_that_waits_for_it() {
        let m = Messages::for_language("en");
        let elif = person(
            "elif",
            vec![
                computer("Desktop", KnownBy::FirstSight, true, false),
                computer("Laptop", KnownBy::NotConfirmed, true, true),
                computer("Work", KnownBy::NotConfirmed, true, true),
            ],
        );
        let which = |wanted: Option<&str>| {
            let one = waiting(&m, "elif", Some(&elif), wanted);
            one.map(|c| c.name.clone()).map_err(|e| e.message)
        };
        assert_eq!(which(Some("laptop")).unwrap(), "Laptop");
        assert_eq!(which(Some("dev_Work")).unwrap(), "Work");
        assert!(
            which(None)
                .unwrap_err()
                .contains("\"Laptop\" (dev_Laptop), \"Work\" (dev_Work)")
        );
        assert!(
            which(Some("Desktop"))
                .unwrap_err()
                .contains("No computer of @elif waits")
        );
        assert!(waiting(&m, "elif", None, None).is_err());
    }

    /// A line that stood there before, or about somebody else, says nothing of this code.
    #[test]
    fn what_became_of_a_code_is_read_from_the_lines() {
        let line = |case: LineCase, at_ms: i64, account: &str| TalkLine {
            case,
            at_ms,
            room: None,
            account: Some(account.into()),
            login: None,
            device: None,
            computer: Some("Desktop".into()),
            other: None,
        };
        let of = |lines: &[TalkLine]| fate(lines, "acc_elif", 100);
        let taken = Some(Fate::Taken("Desktop".into()));
        assert_eq!(of(&[line(LineCase::Compared, 100, "acc_elif")]), taken);
        assert_eq!(of(&[line(LineCase::Compared, 99, "acc_elif")]), None);
        assert_eq!(of(&[line(LineCase::Compared, 100, "acc_mert")]), None);
        assert_eq!(of(&[line(LineCase::OtherKey, 100, "acc_elif")]), None);
        assert_eq!(
            of(&[line(LineCase::CodeUsedUp, 100, "")]),
            Some(Fate::UsedUp)
        );
        assert_eq!(of(&[line(LineCase::CodeUsedUp, 99, "")]), None);
    }

    /// Each refusal has words of its own, and a service that does not have it is not called old.
    #[test]
    fn every_refusal_is_said_in_both_languages() {
        for language in ["en", "tr"] {
            let m = Messages::for_language(language);
            let codes = [
                "unsupported_request",
                "computer_not_confirmable",
                "computer_not_saved",
                "list_unreadable",
                "code_not_accepted",
                "nobody_to_compare",
                "key_unreadable",
                "key_lost",
                "key_not_kept",
                "server_too_old",
                "not_linked",
                "refused_from_session",
            ];
            let mut said: Vec<_> = codes
                .map(|code| {
                    let code = code.to_owned();
                    refused(&m, "https://weavr.example.org", Response::Error { code }).message
                })
                .to_vec();
            assert!(said.iter().all(|s| !s.contains("error.")), "{said:?}");
            assert!(!said[0].contains("weavr daemon stop"), "{}", said[0]);
            said.sort_unstable();
            said.dedup();
            assert_eq!(said.len(), codes.len());
        }
    }
}
