//! `weavr team computers`, `weavr team confirm` and `weavr devices confirm` (`conversation-10`
//! section 5): whom this computer knows, and what its person may do about it. Which computer may be
//! confirmed, and how, is the service's (WR-ARC-02).

use weavr_client::{KnownBy, KnownComputer, KnownPerson, PairCode};

use crate::account::Account;
use crate::commands::{
    EXIT_REFUSED, EXIT_UNEXPECTED, EXIT_UNREACHABLE, EXIT_USAGE, Failure, Outcome, account_failure,
    ask, confirm, failure, interactive, print_json, printable, remote_failure, unexpected,
    unknown_to_service,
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
            let name = printable(&computer.name);
            rows.push(format!("{who}\t{name}\t{}", how(m, computer)));
            let names = [("login", &*login), ("computer", &*name)];
            if computer.by_press {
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
        wanted.is_none_or(|w| c.device == w || c.name.to_lowercase() == w.to_lowercase())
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
                .map(|c| format!("\"{}\" ({})", printable(&c.name), printable(&c.device)));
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
    let name = printable(&computer.name);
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
    if !interactive() {
        return Err(failure(EXIT_USAGE, m.get("error.computer_code_person")));
    }
    let name = printable(name);
    let names = [("computer", &*name)];
    let typed = ask(&m.fmt("prompt.computer_code", &names)).unwrap_or_default();
    let request = Request::CodeEnter {
        code: PairCode(typed),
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
