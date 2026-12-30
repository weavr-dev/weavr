//! What the owner's own phone is told of the messages of their teams (`conversation-9` §4), made
//! from what this computer's windows are told. Pure: it neither asks the service nor sends.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use weavr_client::{LineCase, ShownCommands, TalkList, TalkSign, TalkState, TalkView};
use weavr_protocol::remote::{
    Carried, MAX_CONTROL_DOWN, MAX_PAGE, MAX_PEOPLE, MAX_ROOMS, MessageSign, MessageState,
    RemoteError, RoomsBody, TalkMessage, TalkPerson, TalkRoom, ToBrowser,
};
use weavr_types::{iso8601_utc, shown_text};

/// Stands before the text of a message that came or went without a lock, and behind the name of a
/// room to which one would go so (`conversation-10` 3.5). The phone has no words for it, and the
/// service has no language, so it is a sign.
const NOT_LOCKED: &str = "\u{1F513}";

/// A person of a team, without the owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub account: String,
    pub login: String,
}

/// The teams of the owner as the relay said last, the active one first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Teams {
    /// By id, with the name.
    pub teams: Vec<(String, String)>,
    /// Those of the first team, which the list of rooms has one by one.
    pub people: Vec<Person>,
}

/// What a look at this computer found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    /// Without `messages`: they are what they were.
    pub list: TalkList,
    pub teams: Arc<Teams>,
}

#[derive(Debug)]
struct Numbered {
    n: u32,
    view: TalkView,
}

/// The messages of one stream, for as long as it wants them.
#[derive(Debug, Default)]
pub struct Messages {
    /// The number of each message: an id is its writer's, so the login belongs to it.
    numbers: HashMap<(String, String), u32>,
    last: u32,
    /// The numbers of the messages that this stream was sent, of whatever room.
    shown: HashSet<u32>,
    /// In the order they stand in.
    all: Vec<Numbered>,
    carried: Option<bool>,
    commands: Vec<ShownCommands>,
    /// The rooms to which something goes without a lock now; `None` among them: to all.
    not_locked: BTreeSet<Option<String>>,
    teams: Arc<Teams>,
    open: Option<Open>,
}

/// The room whose changes are told.
#[derive(Debug)]
struct Open {
    room: String,
    /// What the phone has, by its number.
    sent: HashMap<u32, TalkMessage>,
    /// It has the oldest one, too.
    whole: bool,
}

impl Messages {
    /// Nothing is here any more. A number that was given is not given again.
    pub fn forget(&mut self) {
        *self = Messages {
            numbers: std::mem::take(&mut self.numbers),
            last: self.last,
            shown: std::mem::take(&mut self.shown),
            ..Messages::default()
        };
    }

    pub fn commands(&self) -> &[ShownCommands] {
        &self.commands
    }

    pub fn look(&mut self, look: Look) {
        self.carried = look.list.carried;
        self.teams = look.teams;
        self.commands = look
            .list
            .commands
            .unwrap_or(std::mem::take(&mut self.commands));
        if let Some(lines) = look.list.lines {
            let cases = [
                LineCase::NotLocked,
                LineCase::NotLockedHere,
                LineCase::NotLockedYet,
            ];
            let its = lines.into_iter().filter(|l| cases.contains(&l.case));
            self.not_locked = its.map(|line| line.room).collect();
        }
        let Some(views) = look.list.messages else {
            return;
        };
        let numbers = &mut self.numbers;
        let last = &mut self.last;
        let number = |view: TalkView| {
            let next = |last: &mut u32| {
                *last += 1;
                *last
            };
            let key = (view.id.clone(), view.login.clone());
            let n = *numbers.entry(key).or_insert_with(|| next(last));
            Numbered { n, view }
        };
        self.all = views.into_iter().map(number).collect();
        // Those that are no longer kept.
        let there: HashSet<u32> = self.all.iter().map(|m| m.n).collect();
        self.numbers.retain(|_, n| there.contains(n));
        self.shown.retain(|n| there.contains(n));
    }

    fn of_room<'a>(&'a self, room: &'a str) -> impl DoubleEndedIterator<Item = &'a Numbered> {
        self.all.iter().filter(move |m| m.view.room == room)
    }

    /// The rooms as the desktop app lists them: each team, the active one first, then each person
    /// by name; and whoever wrote and is in no team any more.
    pub fn rooms(&self) -> RoomsBody {
        let room = |id: &str, team: &str, name: &str| {
            let unread = self.of_room(id).filter(|m| m.view.unread).count();
            let last = self.of_room(id).next_back();
            let mut name = shown_text(name);
            let rooms = [None, Some(id.to_owned())];
            if rooms.iter().any(|room| self.not_locked.contains(room)) {
                name = format!("{name} {NOT_LOCKED}");
            }
            TalkRoom {
                room: id.to_owned(),
                team: team.to_owned(),
                name,
                to_all: id == team,
                unread: u32::try_from(unread).unwrap_or(u32::MAX),
                last_at: last.map(|m| iso8601_utc(m.view.at_ms)),
            }
        };
        let teams = self.teams.teams.iter();
        let mut rooms: Vec<TalkRoom> = teams.map(|(id, name)| room(id, id, name)).collect();
        let first = self.teams.teams.first().map_or("", |(id, _)| id);
        let people = self.teams.people.iter();
        let mut two: Vec<TalkRoom> = people.map(|p| room(&p.account, first, &p.login)).collect();
        let mut listed: HashSet<&str> = self.teams.people.iter().map(|p| &*p.account).collect();
        for Numbered { view, .. } in self.all.iter().rev() {
            if view.room != view.team && !view.mine && listed.insert(&view.room) {
                two.push(room(&view.room, &view.team, &view.login));
            }
        }
        two.sort_by_key(|room| room.name.to_lowercase());
        rooms.append(&mut two);
        let all = rooms.len();
        rooms.truncate(MAX_ROOMS);
        let mut body = RoomsBody {
            allowed: true,
            carried: match self.carried {
                Some(true) => Carried::Yes,
                Some(false) => Carried::No,
                None => Carried::Unknown,
            },
            truncated: all > MAX_ROOMS,
            rooms,
        };
        while size(&ToBrowser::Talk(body.clone())) > MAX_CONTROL_DOWN {
            body.rooms.pop();
            body.truncated = true;
        }
        body
    }

    /// The newest messages of a room, which is the open one from now on, or those before `before`.
    pub fn page(
        &mut self,
        id: u32,
        room: &str,
        before: Option<u32>,
    ) -> Result<ToBrowser, RemoteError> {
        let stand: Vec<&Numbered> = self.of_room(room).collect();
        let end = match before {
            None => stand.len(),
            Some(n) => {
                let at = stand.iter().position(|m| m.n == n);
                at.ok_or(RemoteError::NotFound)?
            }
        };
        let items: Vec<TalkMessage> = {
            let logins = self.logins();
            let newest_first = stand[..end].iter().rev().take(MAX_PAGE);
            let mut items = fitting(newest_first.map(|m| item(m, &logins)));
            items.reverse();
            items
        };
        let more = items.len() < end;
        self.shown.extend(items.iter().map(|m| m.n));
        if before.is_none() {
            self.open = Some(Open {
                room: room.to_owned(),
                sent: HashMap::new(),
                whole: false,
            });
        }
        if let Some(open) = self.open.as_mut().filter(|open| open.room == room) {
            open.sent.extend(items.iter().map(|m| (m.n, m.clone())));
            open.whole |= !more;
        }
        Ok(ToBrowser::TalkPage {
            id,
            room: room.to_owned(),
            messages: items,
            more,
        })
    }

    /// What the phone does not have yet of the open room, as much as goes into one message: new
    /// ones, and changed ones of those it has. One that stands before all it has comes with its
    /// page.
    pub fn change(&mut self) -> Option<ToBrowser> {
        let logins = self.logins();
        let open = self.open.as_ref()?;
        let mut has_begun = open.whole;
        let mut changed = Vec::new();
        for message in self.of_room(&open.room) {
            let had = open.sent.get(&message.n);
            has_begun |= had.is_some();
            if !has_begun {
                continue;
            }
            let item = item(message, &logins);
            if had != Some(&item) {
                changed.push(item);
                if changed.len() == MAX_PAGE {
                    break;
                }
            }
        }
        let changed = fitting(changed.into_iter());
        if changed.is_empty() {
            return None;
        }
        self.shown.extend(changed.iter().map(|m| m.n));
        let open = self.open.as_mut()?;
        open.sent.extend(changed.iter().map(|m| (m.n, m.clone())));
        Some(ToBrowser::TalkChange {
            room: open.room.clone(),
            messages: changed,
        })
    }

    /// What is unread in a room of the messages up to this number that this stream was sent, by
    /// their ids and writers: older ones that the phone never asked for were not read. Numbers
    /// rise as messages come: one that came later stands above it, too, if it was written earlier.
    pub fn unread_up_to(&self, room: &str, n: u32) -> Vec<(String, String)> {
        let sent = |m: &&Numbered| m.n <= n && self.shown.contains(&m.n);
        let unread = self.of_room(room).filter(|m| m.view.unread).filter(sent);
        let named = |m: &Numbered| (m.view.id.clone(), m.view.login.clone());
        unread.map(named).collect()
    }

    /// The names that are known of accounts.
    fn logins(&self) -> HashMap<String, String> {
        let wrote = self.all.iter().map(|m| &m.view);
        let wrote = wrote.filter(|v| v.room != v.team && !v.mine);
        let wrote = wrote.map(|v| (v.room.clone(), v.login.clone()));
        let people = self.teams.people.iter();
        let people = people.map(|p| (p.account.clone(), p.login.clone()));
        wrote.chain(people).collect()
    }
}

fn item(message: &Numbered, logins: &HashMap<String, String>) -> TalkMessage {
    let view = &message.view;
    let state = match &view.state {
        TalkState::Sending => MessageState::Sending,
        TalkState::Sent if !view.waits_for.is_empty() => MessageState::Waiting,
        TalkState::Sent => MessageState::Arrived,
        TalkState::GivenUp => MessageState::GivenUp,
        TalkState::Refused(_) => MessageState::Refused,
    };
    let why = match &view.state {
        TalkState::Refused(code) => Some(code.clone()),
        _ => None,
    };
    let waits = view.waits_for.iter().filter_map(|a| logins.get(a));
    let mut waits: Vec<String> = waits.map(|login| shown_text(login)).collect();
    waits.truncate(MAX_PEOPLE);
    let mine = view.mine;
    TalkMessage {
        n: message.n,
        from: shown_text(&view.login),
        mine,
        text: match view.locked {
            Some(false) => format!("{NOT_LOCKED} {}", view.text),
            _ => view.text.clone(),
        },
        at: iso8601_utc(view.at_ms),
        unread: view.unread,
        message_id: mine.then(|| view.id.clone()),
        state: mine.then_some(state),
        sign: view.sign.filter(|_| mine).and_then(sign),
        waits_for: match state {
            MessageState::Waiting if mine => waits,
            _ => Vec::new(),
        },
        why: why.filter(|_| mine),
        written_on: view.written_on.as_deref().filter(|_| mine).map(shown_text),
    }
}

fn sign(of: TalkSign) -> Option<MessageSign> {
    Some(match of {
        TalkSign::Here => MessageSign::Here,
        TalkSign::Server => MessageSign::Server,
        TalkSign::Arrived => MessageSign::Arrived,
        TalkSign::Read => MessageSign::Read,
        TalkSign::Late => MessageSign::Late,
        TalkSign::GivenUp => MessageSign::GivenUp,
        TalkSign::Unknown => return None,
    })
}

/// The people of a team with the commands they show, as many as fit, and all `own` commands of
/// their reader.
pub fn people(
    id: u32,
    team: &str,
    people: Vec<Person>,
    commands: &[ShownCommands],
    own: Vec<String>,
) -> ToBrowser {
    let shows = |account: &str| {
        let theirs = commands.iter().find(|c| c.account == account);
        theirs.map(|c| c.names.clone()).unwrap_or_default()
    };
    let mut people: Vec<TalkPerson> = people
        .into_iter()
        .map(|p| TalkPerson {
            commands: shows(&p.account),
            login: shown_text(&p.login),
            account: p.account,
        })
        .collect();
    people.sort_by_key(|p| p.login.to_lowercase());
    people.truncate(MAX_PEOPLE);
    let answer = |people: &[TalkPerson]| ToBrowser::TalkPeople {
        id,
        team: team.to_owned(),
        people: people.to_vec(),
        own: own.clone(),
    };
    // Rather a name without its commands than nobody. One's own are few and stay.
    let mut last = people.len();
    while size(&answer(&people)) > MAX_CONTROL_DOWN && last > 0 {
        last -= 1;
        people[last].commands.clear();
    }
    answer(&people)
}

/// The first ones that go into one message, whole. One alone always does.
fn fitting(items: impl Iterator<Item = TalkMessage>) -> Vec<TalkMessage> {
    // What stands around them.
    let mut left = MAX_CONTROL_DOWN - 1024;
    let mut out = Vec::new();
    for item in items {
        let length = serde_json::to_vec(&item).map_or(usize::MAX, |json| json.len() + 1);
        if length > left {
            break;
        }
        left -= length;
        out.push(item);
    }
    out
}

fn size(message: &ToBrowser) -> usize {
    serde_json::to_vec(message).map_or(0, |json| json.len())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    const TEAM: &str = "team_1";
    /// 2027-01-01T09:00:00Z.
    const NOON: i64 = 1_798_794_000_000;

    fn view(id: &str, room: &str, second: i64) -> TalkView {
        TalkView {
            id: format!("msg_{id}"),
            team: TEAM.into(),
            room: room.into(),
            login: "elif".into(),
            mine: false,
            text: format!("text {id}"),
            at_ms: NOON + second * 1000,
            unread: false,
            state: TalkState::Sent,
            waits_for: Vec::new(),
            written_on: None,
            account: None,
            locked: None,
            may_run: None,
            left: Vec::new(),
            sign: None,
            tries_until_ms: None,
        }
    }

    fn teams() -> Arc<Teams> {
        let person = |login: &str| Person {
            account: format!("acc_{login}"),
            login: login.into(),
        };
        Arc::new(Teams {
            teams: vec![
                (TEAM.into(), "Shop".into()),
                ("team_2".into(), "Lab".into()),
            ],
            people: vec![person("elif"), person("Deniz")],
        })
    }

    fn look(views: &[TalkView]) -> Look {
        let list = TalkList {
            revision: 1,
            carried: Some(true),
            messages: Some(views.to_vec()),
            commands: Some(Vec::new()),
            lines: None,
            own_logins: Vec::new(),
        };
        Look {
            list,
            teams: teams(),
        }
    }

    fn with(views: &[TalkView]) -> Messages {
        let mut messages = Messages::default();
        messages.look(look(views));
        messages
    }

    /// The numbers and texts of a page or a change, and whether there is more.
    fn told(message: &ToBrowser) -> (Vec<(u32, String)>, bool) {
        let (ToBrowser::TalkPage { messages, .. } | ToBrowser::TalkChange { messages, .. }) =
            message
        else {
            panic!("{message:?}");
        };
        let more = matches!(message, ToBrowser::TalkPage { more: true, .. });
        let one = |m: &TalkMessage| (m.n, m.text.clone());
        (messages.iter().map(one).collect(), more)
    }

    fn many(count: usize) -> Vec<TalkView> {
        let one = |n: usize| view(&n.to_string(), TEAM, n as i64);
        (0..count).map(one).collect()
    }

    #[test]
    fn rooms_are_teams_then_people_with_what_is_unread() {
        let mut views = vec![
            view("1", "acc_elif", 1),
            view("2", "acc_arda", 2),
            view("3", TEAM, 3),
        ];
        views[1].login = "arda".into();
        views[0].unread = true;
        views[1].unread = true;
        let body = with(&views).rooms();
        let short = |r: &TalkRoom| (r.name.clone(), r.to_all, r.unread, r.last_at.clone());
        let at = |second: u8| Some(format!("2027-01-01T09:00:0{second}Z"));
        let expected = [
            ("Shop".into(), true, 0, at(3)),
            ("Lab".into(), true, 0, None),
            // Whoever left the team stays with what they wrote.
            ("arda".into(), false, 1, at(2)),
            ("Deniz".into(), false, 0, None),
            ("elif".into(), false, 1, at(1)),
        ];
        assert_eq!(body.rooms.iter().map(short).collect::<Vec<_>>(), expected);
        assert!(body.rooms.iter().all(|r| r.team == TEAM || r.name == "Lab"));
        assert!(body.allowed && !body.truncated && body.carried == Carried::Yes);
        assert!(
            !serde_json::to_string(&body).unwrap().contains("text"),
            "M-1"
        );
    }

    /// AC-3: also while messages come, and one that waited stands where it was written.
    #[test]
    fn ac_3_pages_join_without_a_gap_or_a_double() {
        for late in [None, Some(3), Some(60), Some(100)] {
            let mut views = many(120);
            let mut messages = with(&views);
            let (newest, more) = told(&messages.page(1, TEAM, None).unwrap());
            assert!(more && newest.len() == MAX_PAGE);
            assert_eq!(newest[0].1, "text 70");
            // Now one comes, and perhaps another that was written long ago.
            views.push(view("new", TEAM, 200));
            if let Some(second) = late {
                views.insert(second + 1, view("late", TEAM, second as i64));
            }
            messages.look(look(&views));
            let mut have = newest;
            while let Some(change) = messages.change() {
                have.extend(told(&change).0);
            }
            let mut oldest = have[0].0;
            loop {
                let (older, more) = told(&messages.page(2, TEAM, Some(oldest)).unwrap());
                oldest = older[0].0;
                have.extend(older);
                if !more {
                    break;
                }
            }
            let mut texts: Vec<String> = have.iter().map(|(_, text)| text.clone()).collect();
            let mut expected: Vec<String> = views.iter().map(|v| v.text.clone()).collect();
            texts.sort();
            expected.sort();
            assert_eq!(texts, expected, "{late:?}");
            assert_eq!(messages.change(), None);
        }
    }

    /// By the second of `at` and then by `n`, as the contract says, they stand as they do here.
    #[test]
    fn numbers_keep_the_order_and_belong_to_the_writer() {
        let mut views = vec![view("1", TEAM, 5), view("2", TEAM, 7)];
        let mut messages = with(&views);
        messages.page(1, TEAM, None).unwrap();
        views.insert(1, view("3", TEAM, 5));
        // The same id of somebody else is another message.
        let mut same = view("2", TEAM, 7);
        same.login = "deniz".into();
        same.text = "text 4".into();
        views.push(same);
        messages.look(look(&views));
        let (changed, _) = told(&messages.change().unwrap());
        let texts: Vec<&str> = changed.iter().map(|(_, text)| &**text).collect();
        assert_eq!(texts, ["text 3", "text 4"]);
        let page = messages.page(2, TEAM, None).unwrap();
        let ToBrowser::TalkPage { messages: page, .. } = &page else {
            panic!("{page:?}");
        };
        let mut by_contract = page.clone();
        by_contract.sort_by_key(|m| (m.at.clone(), m.n));
        assert_eq!(&by_contract, page);
    }

    /// AC-4: also one that came late and stands above what was shown.
    #[test]
    fn ac_4_what_came_since_was_not_read() {
        let mut views = vec![
            view("1", TEAM, 1),
            view("2", TEAM, 5),
            view("3", "acc_elif", 5),
        ];
        views.iter_mut().for_each(|v| v.unread = true);
        let mut messages = with(&views);
        let shown = told(&messages.page(1, TEAM, None).unwrap()).0;
        let mut late = view("late", TEAM, 3);
        late.unread = true;
        views.insert(1, late);
        messages.look(look(&views));
        let read = |n| {
            let read = messages.unread_up_to(TEAM, n);
            read.into_iter().map(|(id, _)| id).collect::<Vec<_>>()
        };
        assert_eq!(read(shown[1].0), ["msg_1", "msg_2"]);
        assert_eq!(read(shown[0].0), ["msg_1"]);
        assert_eq!(read(0), [""; 0]);
    }

    /// What is unread, all of it, in the order of the messages.
    fn unread(count: usize) -> Vec<TalkView> {
        let mut views = many(count);
        views.iter_mut().for_each(|v| v.unread = true);
        views
    }

    /// How many are read when the phone names the highest number it can.
    fn read(messages: &Messages, room: &str) -> usize {
        messages.unread_up_to(room, u32::MAX).len()
    }

    /// M-3, AC-4: what the phone was never sent was not read, whatever number it names.
    #[test]
    fn ac_4_only_what_was_sent_can_have_been_read() {
        let mut messages = with(&unread(120));
        assert_eq!(read(&messages, TEAM), 0, "nothing was sent yet");
        let newest = told(&messages.page(1, TEAM, None).unwrap()).0;
        assert_eq!(read(&messages, TEAM), MAX_PAGE);
        let first = messages.unread_up_to(TEAM, u32::MAX).remove(0).0;
        assert_eq!(first, "msg_70", "the newest page");
        // The older ones once their page was sent, and still when the room is opened anew.
        messages.page(2, TEAM, Some(newest[0].0)).unwrap();
        assert_eq!(read(&messages, TEAM), 2 * MAX_PAGE);
        messages.page(3, TEAM, None).unwrap();
        assert_eq!(read(&messages, TEAM), 2 * MAX_PAGE);
        // Another room has nothing to do with it, and one that was left keeps what was shown.
        assert_eq!(read(&messages, "acc_elif"), 0);
        messages.page(4, "acc_elif", None).unwrap();
        assert_eq!(read(&messages, TEAM), 2 * MAX_PAGE);
    }

    #[test]
    fn ac_4_a_page_that_was_cut_short_counts_as_long_as_it_was() {
        let mut views = unread(MAX_PAGE);
        // Each of these signs takes two bytes in the message.
        views
            .iter_mut()
            .for_each(|v| v.text = "\"".repeat(8 * 1024));
        let mut messages = with(&views);
        let (items, more) = told(&messages.page(1, TEAM, None).unwrap());
        assert!(more && items.len() < MAX_PAGE);
        assert_eq!(read(&messages, TEAM), items.len());
    }

    #[test]
    fn ac_4_changes_count_batch_by_batch_and_late_ones_when_they_were_sent() {
        let mut views = unread(MAX_PAGE + 1);
        let mut messages = with(&views[..1]);
        messages.page(1, TEAM, None).unwrap();
        let mut late = view("late", TEAM, 0);
        late.unread = true;
        views.insert(1, late);
        messages.look(look(&views));
        assert_eq!(read(&messages, TEAM), 1);
        assert_eq!(told(&messages.change().unwrap()).0.len(), MAX_PAGE);
        assert_eq!(read(&messages, TEAM), 1 + MAX_PAGE);
        messages.change().unwrap();
        assert_eq!(read(&messages, TEAM), views.len());

        // One that stands before all the phone has comes only with its page.
        let mut views = unread(120);
        let mut messages = with(&views);
        let newest = told(&messages.page(1, TEAM, None).unwrap()).0;
        let mut late = view("late", TEAM, 3);
        late.unread = true;
        views.insert(4, late);
        messages.look(look(&views));
        assert_eq!(messages.change(), None);
        assert_eq!(read(&messages, TEAM), MAX_PAGE);
        messages.page(2, TEAM, Some(newest[0].0)).unwrap();
        messages
            .page(3, TEAM, Some(newest[0].0 - MAX_PAGE as u32))
            .unwrap();
        assert_eq!(read(&messages, TEAM), views.len());
    }

    #[test]
    fn a_change_has_what_the_phone_has_and_what_is_new() {
        let mut views = many(120);
        views.push(view("two", "acc_elif", 130));
        let mut messages = with(&views);
        assert_eq!(messages.change(), None, "no room is open");
        messages.page(1, TEAM, None).unwrap();
        messages.look(look(&views));
        assert_eq!(messages.change(), None, "nothing changed");
        views[10].unread = true;
        views[90].unread = true;
        views[120].unread = true;
        messages.look(look(&views));
        let (changed, _) = told(&messages.change().unwrap());
        assert_eq!(changed.len(), 1, "one it has, and none of another room");
        assert_eq!(changed[0].1, "text 90");
        assert_eq!(messages.change(), None, "once");
        // Another room is open now.
        messages.page(2, "acc_elif", None).unwrap();
        views[91].unread = true;
        messages.look(look(&views));
        assert_eq!(messages.change(), None);
        // An empty room hears of its first message.
        messages.page(3, "acc_Deniz", None).unwrap();
        views.push(view("first", "acc_Deniz", 140));
        messages.look(look(&views));
        assert_eq!(told(&messages.change().unwrap()).0[0].1, "text first");
    }

    /// S-3: turned off, nothing is left to tell, and a number never means two messages.
    #[test]
    fn what_is_forgotten_is_not_told_and_keeps_its_numbers() {
        let mut views = many(2);
        let mut messages = with(&views);
        let (before, _) = told(&messages.page(1, TEAM, None).unwrap());
        messages.forget();
        assert_eq!(messages.change(), None);
        assert!(messages.rooms().rooms.is_empty());
        views.push(view("new", TEAM, 9));
        messages.look(look(&views));
        let (after, _) = told(&messages.page(2, TEAM, None).unwrap());
        assert_eq!(after[..2], before);
        assert!(after[2].0 > before[1].0);
    }

    /// AC-7: at the limit and one above it.
    #[test]
    fn ac_7_no_page_is_longer_than_it_may_be() {
        for (count, more) in [(0, false), (MAX_PAGE, false), (MAX_PAGE + 1, true)] {
            let page = with(&many(count)).page(1, TEAM, None).unwrap();
            let (items, says_more) = told(&page);
            assert_eq!((items.len(), says_more), (count.min(MAX_PAGE), more));
        }
        // Each of these signs takes two bytes in the message.
        let mut views = many(MAX_PAGE);
        for one in &mut views {
            one.text = "\"".repeat(8 * 1024);
        }
        let mut messages = with(&views);
        let page = messages.page(1, TEAM, None).unwrap();
        assert!(size(&page) <= MAX_CONTROL_DOWN);
        let (items, more) = told(&page);
        assert!(more && (1..MAX_PAGE).contains(&items.len()));
        let gone = messages.page(2, TEAM, Some(999));
        assert_eq!(gone, Err(RemoteError::NotFound));
        // Changes too: the others follow.
        let mut messages = with(&[]);
        messages.page(1, TEAM, None).unwrap();
        messages.look(look(&many(MAX_PAGE * 2 + 1)));
        let mut counts = Vec::new();
        while let Some(change) = messages.change() {
            counts.push(told(&change).0.len());
        }
        assert_eq!(counts, [MAX_PAGE, MAX_PAGE, 1]);
    }

    #[test]
    fn ac_7_more_rooms_than_fit_are_said_to_be_there() {
        for (count, cut) in [(MAX_ROOMS, false), (MAX_ROOMS + 1, true)] {
            let teams = (0..count).map(|n| (format!("team_{n}"), "Shop".to_owned()));
            let teams = Arc::new(Teams {
                teams: teams.collect(),
                people: Vec::new(),
            });
            let mut messages = Messages::default();
            messages.look(Look { teams, ..look(&[]) });
            let body = messages.rooms();
            assert_eq!((body.rooms.len(), body.truncated), (MAX_ROOMS, cut));
        }
    }

    /// AC-6 of M-4: each state by its name, and never "arrived" while somebody is waited for.
    /// `conversation-10` 3.4: the phone has no words for it. What the service does not say, and what
    /// was locked, has no sign.
    #[test]
    fn what_goes_without_a_lock_has_its_sign_before_and_after() {
        let mut views = [view("a", TEAM, 1), view("b", TEAM, 2), view("c", TEAM, 3)];
        (views[0].locked, views[1].locked) = (Some(false), Some(true));
        let line = |case, room: Option<&str>| {
            let line = serde_json::json!({"case": case, "at_ms": 1, "room": room});
            serde_json::from_value::<weavr_client::TalkLine>(line).unwrap()
        };
        let mut look = look(&views);
        look.list.lines = Some(vec![
            line("not_locked", Some("acc_elif")),
            line("not_locked", Some(TEAM)),
            line("new_person", Some("team_2")),
        ]);
        let mut messages = Messages::default();
        messages.look(look.clone());
        let page = messages.page(1, TEAM, None).unwrap();
        let texts: Vec<String> = told(&page).0.into_iter().map(|(_, text)| text).collect();
        assert_eq!(texts, ["\u{1F513} text a", "text b", "text c"]);
        let names = |messages: &Messages| -> Vec<String> {
            let rooms = messages.rooms().rooms.into_iter();
            rooms.map(|room| room.name).collect()
        };
        let signed = ["Shop \u{1F513}", "Lab", "Deniz", "elif \u{1F513}"];
        assert_eq!(names(&messages), signed);
        // As long as nothing is said about them, they are as they were.
        (look.list.messages, look.list.lines) = (None, None);
        messages.look(look.clone());
        assert_eq!(names(&messages), signed);
        for case in ["not_locked_here", "not_locked_yet"] {
            look.list.lines = Some(vec![line(case, None)]);
            messages.look(look.clone());
            let names = names(&messages);
            assert!(names.iter().all(|n| n.ends_with('\u{1F513}')), "{case}");
        }
        look.list.lines = Some(Vec::new());
        messages.look(look);
        assert_eq!(names(&messages), ["Shop", "Lab", "Deniz", "elif"]);
    }

    /// `conversation-12` 4.7: beside the state, which stays for older phones.
    #[test]
    fn the_sign_of_ones_own_message_is_told() {
        let signs = [Some(TalkSign::Here), Some(TalkSign::Late), None];
        for (sign, mine) in signs.into_iter().flat_map(|s| [(s, true), (s, false)]) {
            let mut one = view("1", TEAM, 1);
            (one.mine, one.sign) = (mine, sign);
            let page = with(&[one]).page(1, TEAM, None).unwrap();
            let ToBrowser::TalkPage { messages, .. } = page else {
                panic!("{page:?}");
            };
            let told = sign.filter(|_| mine).map(|sign| match sign {
                TalkSign::Here => MessageSign::Here,
                _ => MessageSign::Late,
            });
            assert_eq!(messages[0].sign, told);
            assert_eq!(messages[0].state.is_some(), mine);
        }
    }

    #[test]
    fn the_state_of_ones_own_message_is_told() {
        let cases = [
            (TalkState::Sending, vec![], MessageState::Sending, vec![]),
            (TalkState::Sent, vec![], MessageState::Arrived, vec![]),
            (
                TalkState::Sent,
                vec!["acc_elif", "acc_nobody"],
                MessageState::Waiting,
                vec!["elif"],
            ),
            (
                TalkState::Sent,
                vec!["acc_nobody"],
                MessageState::Waiting,
                vec![],
            ),
            (
                TalkState::GivenUp,
                vec!["acc_elif"],
                MessageState::GivenUp,
                vec![],
            ),
            (
                TalkState::Refused("not_member".into()),
                vec![],
                MessageState::Refused,
                vec![],
            ),
        ];
        for (state, waits, expected, names) in cases {
            let mut one = view("1", TEAM, 1);
            one.mine = true;
            one.why_and_waits(state, &waits);
            let page = with(&[one]).page(1, TEAM, None).unwrap();
            let ToBrowser::TalkPage { messages, .. } = page else {
                panic!("{page:?}");
            };
            assert_eq!(messages[0].state, Some(expected));
            assert_eq!(messages[0].waits_for, names);
            assert_eq!(messages[0].message_id.as_deref(), Some("msg_1"));
            let refused = expected == MessageState::Refused;
            assert_eq!(messages[0].why.is_some(), refused);
        }
        // Of somebody else's there is none of it.
        let page = with(&[view("1", TEAM, 1)]).page(1, TEAM, None).unwrap();
        let text = serde_json::to_string(&page).unwrap();
        for word in ["message_id", "state", "waits_for", "msg_1"] {
            assert!(!text.contains(word), "{word}: {text}");
        }
    }

    trait Told {
        fn why_and_waits(&mut self, state: TalkState, waits: &[&str]);
    }

    impl Told for TalkView {
        fn why_and_waits(&mut self, state: TalkState, waits: &[&str]) {
            self.state = state;
            self.waits_for = waits.iter().map(|&a| a.to_owned()).collect();
        }
    }

    #[test]
    fn people_come_with_the_commands_they_show() {
        let commands = [ShownCommands {
            account: "acc_elif".into(),
            names: vec!["review".into()],
        }];
        let answer = people(4, TEAM, teams().people.clone(), &commands, Vec::new());
        let written = serde_json::to_string(&answer).unwrap();
        assert!(!written.contains("own"), "none is not said: {written}");
        let ToBrowser::TalkPeople { people: told, .. } = answer else {
            panic!("{answer:?}");
        };
        let short = |p: &TalkPerson| (p.login.clone(), p.commands.join(" "));
        let expected = [
            ("Deniz".into(), String::new()),
            ("elif".into(), "review".into()),
        ];
        assert_eq!(told.iter().map(short).collect::<Vec<_>>(), expected);
        // However many there are, and whatever they show.
        let one = |n: usize| Person {
            account: format!("acc_{n}"),
            login: format!("person{n:04}"),
        };
        let shown = |n: usize| ShownCommands {
            account: format!("acc_{n}"),
            names: vec!["x".repeat(32); 50],
        };
        let crowd = (0..=MAX_PEOPLE).map(one).collect();
        let shows: Vec<ShownCommands> = (0..=MAX_PEOPLE).map(shown).collect();
        let most = 2 * weavr_protocol::MOST_COMMANDS;
        let own: Vec<String> = (0..most).map(|n| format!("{n:0>32}")).collect();
        let answer = people(5, TEAM, crowd, &shows, own.clone());
        assert!(size(&answer) <= MAX_CONTROL_DOWN);
        let ToBrowser::TalkPeople {
            people: told,
            own: kept,
            ..
        } = answer
        else {
            panic!("{answer:?}");
        };
        assert_eq!(kept, own, "those of teammates go first");
        assert_eq!(told.len(), MAX_PEOPLE);
        assert!(!told[0].commands.is_empty() && told[MAX_PEOPLE - 1].commands.is_empty());
    }
}
