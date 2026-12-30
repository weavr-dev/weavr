#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::super::known::Known;
use super::super::who::PublicKey;
use super::*;

/// As it stands in `hello`.
fn digits(key: &PublicKey) -> String {
    key.clone().into()
}

/// A computer with a store of its own, for the system `os`.
struct Computer {
    dir: tempfile::TempDir,
    keeper: Keeper,
}

fn computer() -> Computer {
    let dir = tempfile::tempdir().unwrap();
    let keeper = Keeper {
        paths: StatePaths::at(&dir.path().join("weavr")),
        test: Some(dir.path().join("store")),
        os: "linux",
    };
    Computer { dir, keeper }
}

fn account(login: &str, device: &str) -> Account {
    Account {
        server: "https://weavr.example.org".into(),
        account_id: format!("acc_{login}"),
        login: login.into(),
        device_id: device.into(),
        device_name: "Masaustu".into(),
        team: None,
    }
}

fn ready(own: Own) -> String {
    match own {
        Own::Ready(here) => digits(here.key.public()),
        other => panic!("{other:?}"),
    }
}

impl Computer {
    /// The file that stands for the entry of this registration.
    fn entry(&self, of: &Account) -> PathBuf {
        match self.keeper.slot(&of.server, &of.device_id) {
            Slot::File(file) => file,
            Slot::Secure(_) => panic!("the secure store of whoever runs this"),
        }
    }

    fn known(&self, of: &Account) -> Known {
        known::of(&self.keeper.paths, of).unwrap()
    }

    /// The computers of the registrations that are noted, and whether their key is to go.
    fn noted(&self, of: &Account) -> Vec<(String, bool)> {
        let all = self.known(of).registrations.into_iter();
        all.map(|r| (r.device.into(), r.ends)).collect()
    }

    fn list(&self) -> PathBuf {
        self.keeper.paths.root.join("known-computers.json")
    }

    fn logs_in(&self, account: &Account) {
        credentials::save(&self.keeper.paths, account).unwrap();
    }

    fn logs_out(&self) {
        std::fs::remove_file(crate::account::account_file(&self.keeper.paths)).unwrap();
    }
}

#[test]
fn k_1_a_registration_has_one_key_and_only_its_public_part_is_in_a_file() {
    let pc = computer();
    let (elif, deniz) = (account("elif", "dev_1"), account("deniz", "dev_2"));
    let first = ready(pc.keeper.own(&elif));
    assert_eq!(ready(pc.keeper.own(&elif)), first);
    let stored = std::fs::read_to_string(pc.entry(&elif)).unwrap();
    assert_eq!(digits(key_from(stored.clone()).unwrap().public()), first);
    let file = std::fs::read_to_string(pc.list()).unwrap();
    assert!(file.contains(&first) && !file.contains(&stored));
    assert!(PublicKey::read(&first).is_ok());
    // Another account, and another registration of the same.
    let second = ready(pc.keeper.own(&deniz));
    let third = ready(pc.keeper.own(&account("elif", "dev_3")));
    assert!(first != second && second != third && first != third);
    let its = |device: &str| (device.to_owned(), false);
    assert_eq!(pc.noted(&elif), [its("dev_1"), its("dev_3")]);
    assert_eq!(pc.noted(&deniz), [its("dev_2")]);
    // The key itself is in no text that a log could get.
    let shown = format!("{:?}", pc.keeper.own(&elif));
    assert!(
        !shown.contains(&stored) && !shown.contains(&first),
        "{shown}"
    );
}

/// K-1: a second key would be refused by everybody for good.
#[test]
fn k_1_a_key_that_is_gone_is_lost_and_no_second_one_is_made() {
    let elif = account("elif", "dev_1");
    let other = hex(TeamKey::generate().unwrap().private());
    for now in [None, Some(""), Some("00ff"), Some(other.as_str())] {
        let pc = computer();
        ready(pc.keeper.own(&elif));
        let before = std::fs::read(pc.list()).unwrap();
        match now {
            None => std::fs::remove_file(pc.entry(&elif)).unwrap(),
            Some(text) => std::fs::write(pc.entry(&elif), text).unwrap(),
        }
        for _ in 0..2 {
            assert!(matches!(pc.keeper.own(&elif), Own::Lost), "{now:?}");
        }
        assert_eq!(
            std::fs::read_to_string(pc.entry(&elif)).ok().as_deref(),
            now
        );
        assert_eq!(std::fs::read(pc.list()).unwrap(), before);
        // A new login is what helps.
        ready(pc.keeper.own(&account("elif", "dev_2")));
    }
    // One that nobody could read was never noted: it is not replaced either.
    let pc = computer();
    std::fs::create_dir_all(pc.entry(&elif).parent().unwrap()).unwrap();
    std::fs::write(pc.entry(&elif), "?").unwrap();
    assert!(matches!(pc.keeper.own(&elif), Own::Lost));
    assert_eq!(std::fs::read_to_string(pc.entry(&elif)).unwrap(), "?");
}

/// A store that does not answer is no empty one.
#[test]
fn k_1_a_store_that_refuses_makes_no_key_and_loses_none() {
    let elif = account("elif", "dev_1");
    // Before the first key.
    let pc = computer();
    std::fs::create_dir_all(pc.entry(&elif)).unwrap();
    assert!(matches!(pc.keeper.own(&elif), Own::Unreadable));
    assert!(!pc.list().exists(), "nothing was made");
    std::fs::remove_dir(pc.entry(&elif)).unwrap();
    let first = ready(pc.keeper.own(&elif));
    // And afterwards.
    let away = pc.dir.path().join("away");
    std::fs::rename(pc.entry(&elif), &away).unwrap();
    std::fs::create_dir(pc.entry(&elif)).unwrap();
    assert!(matches!(pc.keeper.own(&elif), Own::Unreadable));
    std::fs::remove_dir(pc.entry(&elif)).unwrap();
    std::fs::rename(&away, pc.entry(&elif)).unwrap();
    assert_eq!(ready(pc.keeper.own(&elif)), first);
}

/// AC-23. What stands here for the store of Linux is never asked: the test would find the user's.
#[test]
fn k_5_where_the_store_does_not_outlast_a_restart_no_key_is_made() {
    let mut pc = computer();
    let elif = account("elif", "dev_1");
    let real = || Slot::team_key(&elif.server, &elif.device_id, None);
    let lasting = |os: &str| real().outlasts_a_restart(os);
    let systems = ["windows", "macos", "linux", "freebsd", ""].map(lasting);
    assert_eq!(systems, [true, true, false, false, false]);
    let Slot::Secure(name) = real() else {
        panic!("without a test's store it is the secure one");
    };
    assert_eq!(name, "https://weavr.example.org|dev_1|team");

    pc.keeper.test = None;
    assert!(matches!(pc.keeper.own(&elif), Own::NotKept));
    pc.keeper.ends(&elif);
    pc.keeper.ended(&elif);
    pc.keeper.settle();
    assert!(!pc.keeper.paths.root.exists(), "nothing is written");
}

/// K-1, K-5: a computer that does not keep what is stored any more, or cannot tell. The key that was
/// made there is looked for, and nobody finds another one in its place.
#[test]
fn k_1_a_key_that_was_made_is_looked_for_also_where_nothing_lasts() {
    let pc = computer();
    let elif = account("elif", "dev_1");
    let own = |of: &Account| {
        std::fs::write(pc.entry(of).with_extension("forgets"), "").unwrap();
        pc.keeper.own(of)
    };
    let first = ready(pc.keeper.own(&elif));
    let stored = std::fs::read(pc.entry(&elif)).unwrap();
    assert_eq!(ready(own(&elif)), first);
    // A folder in its place: the store does not say what it has.
    std::fs::remove_file(pc.entry(&elif)).unwrap();
    std::fs::create_dir(pc.entry(&elif)).unwrap();
    assert!(matches!(own(&elif), Own::Unreadable));
    std::fs::remove_dir(pc.entry(&elif)).unwrap();
    assert!(matches!(own(&elif), Own::Lost));
    assert!(!pc.entry(&elif).exists());
    std::fs::write(pc.entry(&elif), stored).unwrap();
    assert_eq!(ready(own(&elif)), first);
    // Another registration never had one.
    assert!(matches!(own(&account("elif", "dev_2")), Own::NotKept));
}

#[test]
fn without_a_list_that_can_be_read_no_key_is_made_and_it_stays_as_it_is() {
    let pc = computer();
    let (elif, later) = (account("elif", "dev_1"), account("elif", "dev_2"));
    ready(pc.keeper.own(&elif));
    let stored = std::fs::read(pc.entry(&elif)).unwrap();
    std::fs::write(pc.list(), "{\"version\": 2}").unwrap();
    for account in [&elif, &later] {
        assert!(matches!(pc.keeper.own(account), Own::ListUnreadable));
    }
    assert!(pc.keeper.earlier(&later).is_err());
    pc.keeper.settle();
    assert_eq!(std::fs::read(pc.entry(&elif)).unwrap(), stored);
    assert!(!pc.entry(&later).exists());
    // Whoever logs out leaves no key behind all the same (K-2).
    pc.keeper.ends(&elif);
    pc.keeper.ended(&elif);
    assert!(!pc.entry(&elif).exists());
    assert_eq!(std::fs::read(pc.list()).unwrap(), b"{\"version\": 2}");
}

#[test]
fn k_2_a_logout_takes_the_keys_of_one_account_and_leaves_its_list() {
    let pc = computer();
    let (elif, deniz) = (account("elif", "dev_1"), account("deniz", "dev_2"));
    let earlier = account("elif", "dev_0");
    for account in [&earlier, &elif, &deniz] {
        ready(pc.keeper.own(account));
    }
    let mut all = known::load(&pc.keeper.paths).unwrap();
    let its = all.get_mut(&kept::id(&elif)).unwrap();
    let whole = known::Whole {
        team: Some("team_shop".into()),
        people: Vec::new(),
    };
    let at = known::At {
        now: 1,
        first_day: true,
        last_day_over: false,
    };
    its.take(&elif, &whole, at).unwrap();
    known::save(&pc.keeper.paths, &all).unwrap();
    pc.logs_in(&elif);
    pc.keeper.ends(&elif);
    // Where the login is still there it came to nothing. The earlier one is not there.
    pc.keeper.settle();
    assert_eq!(pc.noted(&elif), [("dev_1".into(), false)]);
    ready(pc.keeper.own(&elif));
    ready(pc.keeper.own(&earlier));
    pc.keeper.ends(&elif);
    pc.logs_out();
    pc.keeper.ended(&elif);
    assert_eq!(pc.noted(&elif), []);
    assert!(!pc.entry(&elif).exists() && !pc.entry(&earlier).exists());
    let left = pc.known(&elif);
    assert!(left.begun && left.teams.len() == 1);
    ready(pc.keeper.own(&deniz));
    assert_eq!(pc.noted(&deniz), [("dev_2".into(), false)]);
}

/// A login that took the place meanwhile keeps its key.
#[test]
fn k_2_the_end_of_an_earlier_login_leaves_the_one_after_it() {
    let pc = computer();
    let (elif, later) = (account("elif", "dev_1"), account("elif", "dev_2"));
    ready(pc.keeper.own(&elif));
    pc.logs_in(&later);
    let key = ready(pc.keeper.own(&later));
    pc.keeper.ended(&elif);
    assert_eq!(pc.noted(&elif), [("dev_2".into(), false)]);
    assert_eq!(ready(pc.keeper.own(&later)), key);
}

#[test]
fn k_2_a_key_that_the_store_does_not_let_go_goes_at_the_next_start() {
    let pc = computer();
    let elif = account("elif", "dev_1");
    ready(pc.keeper.own(&elif));
    let away = pc.dir.path().join("away");
    std::fs::rename(pc.entry(&elif), &away).unwrap();
    std::fs::create_dir(pc.entry(&elif)).unwrap();
    pc.keeper.ends(&elif);
    pc.keeper.ended(&elif);
    assert_eq!(pc.noted(&elif), [("dev_1".into(), true)]);
    std::fs::remove_dir(pc.entry(&elif)).unwrap();
    std::fs::rename(&away, pc.entry(&elif)).unwrap();
    pc.keeper.settle();
    assert_eq!(pc.noted(&elif), []);
    assert!(!pc.entry(&elif).exists());
}

/// K-3, from the moment on when the earlier key has done its work.
#[test]
fn k_3_an_earlier_key_waits_until_it_has_introduced_the_new_one() {
    let pc = computer();
    let (elif, later) = (account("elif", "dev_1"), account("elif", "dev_2"));
    let first = ready(pc.keeper.own(&elif));
    ready(pc.keeper.own(&later));
    let earlier = || -> Vec<_> {
        let all = pc.keeper.earlier(&later).unwrap().into_iter();
        all.map(|here| (here.computer.device.into(), digits(here.key.public())))
            .collect()
    };
    assert_eq!(earlier(), [("dev_1".to_owned(), first)]);
    // Not the one in use, whoever says so.
    pc.keeper.introduced(&later, "dev_2");
    assert_eq!(earlier().len(), 1);
    pc.keeper.introduced(&later, "dev_1");
    assert_eq!(earlier(), []);
    assert_eq!(pc.noted(&later), [("dev_2".into(), false)]);
    assert!(!pc.entry(&elif).exists() && pc.entry(&later).exists());
}

/// What the store and the list give is what the lock takes: from one computer to another, each with
/// its own list.
#[test]
fn what_one_computer_locks_opens_at_the_one_it_is_known_to() {
    use super::super::known::{At, Whole};
    use super::super::{About, MessageId, Room, Talk, TeamId};
    use weavr_protocol::{ComputerKey, PersonComputers, SealedTalkRead};

    let accounts = [account("elif", "dev_1"), account("deniz", "dev_2")];
    let computers = [computer(), computer()];
    let own = |n: usize| match computers[n].keeper.own(&accounts[n]) {
        Own::Ready(here) => here,
        other => panic!("{other:?}"),
    };
    let named = |n: usize| PersonComputers {
        account: accounts[n].account_id.clone(),
        login: accounts[n].login.clone(),
        computers: vec![ComputerKey {
            device: accounts[n].device_id.clone(),
            name: "PC".into(),
            key: Some(digits(own(n).key.public())),
        }],
    };
    let list = |n: usize| {
        let whole = Whole {
            team: Some("team_shop".into()),
            people: vec![named(0), named(1)],
        };
        let at = At {
            now: 1,
            first_day: true,
            last_day_over: false,
        };
        let mut known = computers[n].known(&accounts[n]);
        known.take(&accounts[n], &whole, at).unwrap();
        known
    };
    let about = About {
        team: Some(TeamId::read("team_shop").unwrap()),
        message: MessageId::read("msg_1").unwrap(),
    };
    let talk = Talk {
        room: Room::Everyone,
        written_at: 1,
        locked_at: 1,
        asks_read: false,
        text: "The build is red".into(),
    };
    let readers = list(0).readers(&accounts[0], "team_shop", "acc_deniz");
    let mut locked = own(0).lock_talk(&about, &readers, &talk).unwrap();
    assert_eq!(locked.boxes[0].device, "dev_2");
    let read = SealedTalkRead {
        held_left: None,
        content: locked.content,
        r#box: locked.boxes.remove(0).r#box,
    };
    let from = list(1).writer("dev_1").unwrap();
    let opened = own(1).open_talk(&about, &from, &read).unwrap();
    assert_eq!(opened.text, "The build is red");
}
