//! Under which login a surface shows somebody, whom a message is meant for, and which login goes to
//! the server (M-3, N-11). The list of known computers says all of it; the server only says who is
//! in a team, and what it calls them now.

use serde_json::{Value, json};
use weavr_client::LineCase;

use super::super::Talk;
use super::super::lines::{self, Noticed};
use super::Sealing;
use crate::account::Account;
use crate::desk::text;
use crate::team_keys::{Known, Person};

fn same(one: &str, other: &str) -> bool {
    one.eq_ignore_ascii_case(other)
}

impl Talk {
    /// Members of a team as the server gives them. Whoever is on the list gets the login that they
    /// have there; what the server calls them otherwise stands in `called`, or, where that is the
    /// login of somebody else, `called_is_another` is `true`. Whoever is not on it gets
    /// `known: false`. As long as nobody is known here the server's word is all there is.
    pub(in crate::talk) fn name_by_list(&self, seal: &Sealing, members: &mut Value) {
        let (Some(me), Some(members)) = (self.account(), members.as_array_mut()) else {
            return;
        };
        let known = seal.keys.known(&me);
        let nobody = known.as_ref().map(|known| seal.is_nobody_known(&me, known));
        if matches!(nobody, Ok(Ok(true))) {
            return;
        }
        let mut others = Vec::new();
        for member in members.iter_mut().filter(|m| m.is_object()) {
            let (account, said) = (text(member, "account_id"), text(member, "login"));
            if account == me.account_id {
                member["login"] = json!(me.login);
                continue;
            }
            let on_list = known.as_ref().ok().and_then(|known| known.person(&account));
            let Some(person) = on_list else {
                member["known"] = json!(false);
                continue;
            };
            member["login"] = json!(person.login);
            if said.is_empty() || same(&said, &person.login) {
                continue;
            }
            let people = known.iter().flat_map(|known| &known.people);
            match same(&said, &me.login) || has_another(people, person, &said) {
                true => member["called_is_another"] = json!(true),
                false => member["called"] = json!(said),
            }
            others.push((account, said));
        }
        for (account, called) in others {
            let new = Noticed {
                of: me.account_id.clone(),
                case: LineCase::OtherLogin,
                room: Some(account.clone()),
                account,
                device: None,
                called: Some(called),
                at_ms: seal.now(),
            };
            self.remember(|remembered| lines::notice(&mut remembered.noticed, new));
        }
    }

    /// Whether `login` says to the server whom a person here means by it: not if it is the login of
    /// somebody whom the server calls something else now, nor if two have it.
    pub(in crate::talk) fn names_one(&self, seal: &Sealing, login: &str) -> bool {
        let known = self.account().and_then(|me| seal.keys.known(&me).ok());
        let Some(known) = known else { return true };
        let was = |p: &Person| same(&p.login, login);
        let is = |p: &Person| p.called.as_deref().map_or(was(p), |now| same(now, login));
        let people = || known.people.iter();
        !people().any(|p| was(p) && !is(p)) && people().filter(|p| is(p)).count() < 2
    }

    /// Everything that somebody here was called, with `login` as one of the names.
    pub(in crate::talk) fn logins_like(&self, seal: &Sealing, login: &str) -> Vec<String> {
        let known = self.account().and_then(|me| seal.keys.known(&me).ok());
        let people = known.iter().flat_map(|known| &known.people);
        let names = people.map(|p| [Some(p.login.clone()), p.called.clone()]);
        let its = names.filter(|all| all.iter().flatten().any(|name| same(name, login)));
        its.flatten().flatten().collect()
    }

    /// Whether a person may write to `to` alone, whose room they saw under the login `seen`.
    pub(in crate::talk) fn may_write_to(
        &self,
        seal: &Sealing,
        me: &Account,
        to: &str,
        seen: Option<&str>,
    ) -> Result<(), &'static str> {
        let not_known = Err("person_not_known");
        let Ok(known) = seal.keys.known(me) else {
            return not_known;
        };
        match known.person(to) {
            Some(person) if is_other(person, seen) => Err("other_person"),
            Some(_) => Ok(()),
            // The server's word is all there is. With a login the message can be stopped later.
            None if seal.is_nobody_known(me, &known).unwrap_or(false) => match seen.is_some() {
                true => Ok(()),
                false if !seal.names_people() => Ok(()),
                false => not_known,
            },
            None => not_known,
        }
    }
}

fn has_another<'a>(
    mut people: impl Iterator<Item = &'a Person>,
    than: &Person,
    login: &str,
) -> bool {
    people.any(|p| p.account != than.account && same(&p.login, login))
}

/// The logins that teammates can have for the person of this computer beside that of the login here:
/// the one that they came with, and what the server calls them now. None that is somebody else's.
pub(super) fn others_of(known: &Known, me: &Account) -> Vec<String> {
    let has = |p: &Person, name: &str| {
        let called = p.called.as_deref();
        same(&p.login, name) || called.is_some_and(|called| same(called, name))
    };
    let mut all: Vec<String> = Vec::new();
    if let Some(own) = known.person(&me.account_id) {
        for name in [Some(&own.login), own.called.as_ref()]
            .into_iter()
            .flatten()
        {
            let others = known.people.iter().filter(|p| p.account != own.account);
            let is_taken = { others }.any(|p| has(p, name));
            if !is_taken && !same(name, &me.login) && !all.contains(name) {
                all.push(name.clone());
            }
        }
    }
    all
}

/// Whether somebody else is meant by the login that a person saw.
pub(super) fn is_other(person: &Person, seen: Option<&str>) -> bool {
    seen.is_some_and(|seen| !same(seen, &person.login))
}

/// The same for the room of a message that has not left yet.
pub(super) fn is_for_another(known: &Known, room: &str, seen: Option<&str>) -> bool {
    known.person(room).is_some_and(|p| is_other(p, seen))
}
