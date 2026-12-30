//! What surfaces get: the lines of the rooms, and what a message may start (M-8, 4.4).

use std::collections::BTreeSet;

use weavr_client::{LineCase, TalkLine, TalkList, TalkSign, TalkState, TalkView, now_ms};

use super::super::lines::{self, Noticed};
use super::super::{Kept, Talk, WAITS_MS, held};
use super::{By, Look, Sealing, Shown, names};
use crate::account::Account;
use crate::ipc::Response;
use crate::team_keys::Known;

/// So long after it was written a message counts as late (`conversation-12` 4.1).
const OVERDUE_MS: i64 = 3 * lines::DAY_MS;

impl Sealing {
    pub fn lines(&self, me: &Account, noticed: &[Noticed], now: i64) -> Vec<TalkLine> {
        let look = self.look(me);
        let mut stuck = held(&self.stuck);
        let case = look.as_ref().err().copied().flatten();
        if stuck.map(|(case, _)| case) != case {
            *stuck = case.map(|case| (case, now));
        }
        match look {
            Ok(look) => lines::all(&look, noticed, self.keys.used_up(), now),
            Err(_) => stuck.iter().map(|s| lines::of_here(s.0, s.1)).collect(),
        }
    }
}

impl Talk {
    /// As [`Talk::list_for`], with what only a service that locks messages can say.
    pub(in crate::talk) fn list_sealed(
        &self,
        seal: &Sealing,
        me: &Account,
        known: Option<u64>,
        sealed: bool,
    ) -> Response {
        let Shown {
            lines,
            permissions,
            signs,
            own_logins,
        } = self.shown_now(seal, me);
        let store = held(&self.store);
        let changed = known != Some(store.revision);
        let mine = store.messages.iter();
        let mine = mine.filter(|k| k.account == me.account_id);
        // One that came since then has none yet, and that is a no.
        let permissions = permissions
            .into_iter()
            .chain(std::iter::repeat(Some(false)));
        let signs = signs.into_iter().chain(std::iter::repeat(None));
        let views = mine
            .zip(permissions)
            .zip(signs)
            .map(|((kept, may_run), sign)| {
                let written_here = is_written_here(kept);
                let is_late = sign == Some(TalkSign::Late);
                let account = kept.lock.author();
                let account = account.or(written_here.then_some(&*me.account_id));
                TalkView {
                    may_run: may_run.filter(|_| !written_here),
                    account: account.map(str::to_owned),
                    sign,
                    tries_until_ms: is_late.then_some(kept.view.at_ms + WAITS_MS),
                    ..kept.view.clone()
                }
            });
        let views = views.filter(|view| sealed || !is_risky(view));
        Response::Talk(Box::new(TalkList {
            revision: store.revision,
            carried: *held(&self.carried),
            messages: changed.then(|| views.collect()),
            commands: changed.then(|| store.commands.shown(Some(&me.account_id))),
            lines: changed.then_some(lines),
            own_logins: own_logins.into_iter().filter(|_| changed).collect(),
        }))
    }

    /// 3.4: a phone has no words for somebody who left. A message that all its readers left has
    /// come to its end there.
    pub(in crate::talk) fn for_a_phone(&self, mut list: Box<TalkList>) -> Box<TalkList> {
        let store = held(&self.store);
        let ended = store.messages.iter().filter(|k| all_left(k));
        let ended: BTreeSet<&str> = ended.map(|k| k.view.id.as_str()).collect();
        for view in list.messages.iter_mut().flatten() {
            if view.mine && ended.contains(view.id.as_str()) {
                view.state = TalkState::GivenUp;
            }
        }
        list
    }

    pub(in crate::talk) fn forget_lines(&self) {
        let now = self.seal.as_ref().map_or_else(now_ms, Sealing::now);
        self.remember(|remembered| {
            let before = remembered.noticed.len();
            // That somebody has another login is said once, so it is remembered that it was.
            let is_name = |n: &Noticed| n.case == LineCase::OtherLogin;
            remembered.noticed.retain(|n| is_name(n) || !n.is_over(now));
            remembered.noticed.len() != before
        });
    }

    /// The lines, for each message whether a command in it may run without a press and how far it
    /// came, and the other logins of this person. The number of the list rises when one of them changed.
    fn shown_now(&self, seal: &Sealing, me: &Account) -> Shown {
        let now = seal.now();
        let known = seal.look(me).ok().map(|look| look.known);
        let noticed: Vec<Noticed> = {
            let store = held(&self.store);
            let its = store.seal.noticed.iter().filter(|n| n.of == me.account_id);
            its.cloned().collect()
        };
        let lines = seal.lines(me, &noticed, now);
        let mut store = held(&self.store);
        let may = |kept: &Kept| may_run(kept, known.as_deref(), &store.seal.pressed);
        let mine = store.messages.iter().filter(|k| k.account == me.account_id);
        let permissions = mine.clone().map(may).collect();
        let signs = mine
            .map(|kept| sign_of(kept, known.as_deref(), now))
            .collect();
        let own_logins = known.map(|known| names::others_of(&known, me));
        let now = Shown {
            lines,
            permissions,
            signs,
            own_logins: own_logins.unwrap_or_default(),
        };
        let mut shown = held(&seal.shown);
        if *shown != now {
            shown.clone_from(&now);
            store.revision += 1;
        }
        now
    }

    /// The owner gave the message to an agent (M-8). Who wrote it says which one is meant, for ids
    /// are their writer's; where that is not known, nothing else follows from the press.
    pub fn given(&self, message: &str, account: Option<&str>) {
        let (Some(_), Some(me), Some(account)) = (&self.seal, self.account(), account) else {
            return;
        };
        let mut store = held(&self.store);
        let its = |k: &&Kept| k.account == me.account_id && k.view.id == message;
        let by = |k: &&Kept| k.lock.author() == Some(account);
        let kept = store.messages.iter().filter(its).find(by);
        let Some(by) = kept.and_then(|k| k.lock.by.clone()) else {
            return;
        };
        let pressed = (me.account_id, by);
        if !store.seal.pressed.contains(&pressed) {
            store.seal.pressed.push(pressed);
            self.write(&mut store);
        }
    }

    /// N-11: the server gives somebody another login. The list says that, but not since when.
    pub(super) fn note_logins(&self, look: &Look, now: i64) {
        let me = &look.me.account_id;
        self.remember(|remembered| {
            let mut changed = false;
            for person in &look.known.people {
                let account = person.account.as_str();
                let Some(called) = person.called.as_ref().filter(|_| account != me) else {
                    continue;
                };
                let was = |n: &&Noticed| n.case == LineCase::OtherLogin && n.account == account;
                let its = |n: &&Noticed| n.of == *me && was(n);
                let known = remembered.noticed.iter().find(its);
                if known.is_none_or(|n| n.called.as_ref() != Some(called)) {
                    changed |= lines::notice(
                        &mut remembered.noticed,
                        Noticed {
                            of: me.clone(),
                            case: LineCase::OtherLogin,
                            room: Some(account.to_owned()),
                            account: account.to_owned(),
                            device: None,
                            called: Some(called.clone()),
                            at_ms: now,
                        },
                    );
                }
            }
            changed
        });
    }
}

fn is_written_here(kept: &Kept) -> bool {
    kept.view.mine && kept.lock.by.is_none() && !kept.lock.elsewhere
}

/// What stands below one's own message, by the reader who is furthest behind (`conversation-12` 4.1).
/// `None`: it is not from here, or only words can say it.
fn sign_of(kept: &Kept, known: Option<&Known>, now: i64) -> Option<TalkSign> {
    if !is_written_here(kept) || all_left(kept) {
        return None;
    }
    match &kept.view.state {
        TalkState::Refused(_) => None,
        TalkState::GivenUp => Some(TalkSign::GivenUp),
        TalkState::Sent if kept.view.waits_for.is_empty() => Some(match is_read(kept, known) {
            true => TalkSign::Read,
            false => TalkSign::Arrived,
        }),
        TalkState::Sent | TalkState::Sending => {
            let is_late = now - kept.view.at_ms > OVERDUE_MS;
            let mut waiting = kept.view.waits_for.iter();
            Some(match () {
                () if is_late => TalkSign::Late,
                () if kept.view.state == TalkState::Sending => TalkSign::Here,
                () if waiting.all(|a| kept.waits_there(a)) => TalkSign::Server,
                () => TalkSign::Here,
            })
        }
    }
}

/// Whether everybody read it who is still in the team, and somebody did.
fn is_read(kept: &Kept, known: Option<&Known>) -> bool {
    let team = kept.view.team.as_str();
    let is_there = |account: &str| {
        let person = known.map(|known| known.person(account));
        person.is_none_or(|p| p.is_some_and(|p| p.teams.contains_key(team)))
    };
    let has_read = |a: &String| kept.readers.get(a).is_some_and(|r| r.read_ms.is_some());
    kept.lock.readers.as_ref().is_some_and(|all| {
        all.iter().any(has_read) && all.iter().all(|a| has_read(a) || !is_there(a))
    })
}

/// Whether a command in it may run without a press (M-8, `conversation-12` L-3). `None`: it was written here, and stays as
/// it was.
fn may_run(kept: &Kept, known: Option<&Known>, pressed: &[(String, By)]) -> Option<bool> {
    let Some(by) = &kept.lock.by else {
        return (!kept.view.mine || kept.lock.elsewhere).then_some(false);
    };
    let is_pressed = pressed
        .iter()
        .any(|(of, its)| *of == kept.account && its == by);
    let is_known = || {
        let there = known.and_then(|known| known.writer(&by.device));
        there.is_some_and(|there| By::of(&there) == *by)
    };
    Some(is_pressed && !kept.lock.late && is_known())
}

/// Whether a surface that does not go by `may_run` could start something with it.
pub(in crate::talk) fn is_risky(view: &TalkView) -> bool {
    let calls = || view.text.split_whitespace().any(|w| w.starts_with('/'));
    view.may_run == Some(false) && calls()
}

/// Whether everybody it was for has left the team before they had it.
pub(in crate::talk) fn all_left(kept: &Kept) -> bool {
    let readers = kept.lock.readers.as_ref();
    let left = |a: &String| kept.view.left.contains(a);
    readers.is_some_and(|all| !all.is_empty() && all.iter().all(left))
}
