//! The key of a registration and the list of known computers (`conversation-10`), through every way
//! in which an account comes and goes, by the service's own handler.

use std::path::Path;

use super::*;
use crate::team_keys::{Keeper, Moment};

/// Keys that a server names for others.
const DENIZ: &str = "05552131fda21d077320640ea0599d38628f24bbd1cd509a6b558071be690f0d";
const OTHER: &str = "8344dfc4ac1c086a0220838050475e0cb63b969fefce146b6bfeeaf7bf4d3700";

/// The computers that the server names for these people of a team: account, computer and key.
fn computers(team: &str, named: &[(&str, &str, Option<&str>)]) -> Value {
    let mut people: Vec<Value> = Vec::new();
    for (login, device, key) in named {
        let account = format!("acc_{login}");
        let at = people.iter().position(|p| p["account"] == account);
        let at = at.unwrap_or_else(|| {
            people.push(json!({"account": account, "login": login, "computers": []}));
            people.len() - 1
        });
        let its = json!({"device": device, "name": format!("{login} {device}"), "key": key});
        people[at]["computers"].as_array_mut().unwrap().push(its);
    }
    json!({"version": 1, "type": "computers", "message_id": "msg_c", "team_id": team,
        "sender_device_id": "relay", "sender_account_id": "acc_relay",
        "sent_at": "2026-12-29T09:15:00Z", "body": {"people": people}})
}

/// The keys in the stand-in for the secure store: the name of each entry from its computer on, and
/// what it holds.
fn stored() -> Vec<(String, String)> {
    let mut folder = std::env::var_os(STORE).unwrap();
    folder.push(".team");
    let files = std::fs::read_dir(folder).into_iter().flatten();
    let mut all: Vec<_> = files
        .map(|file| {
            let path = file.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            let name = name[name.find("dev_").unwrap()..].to_owned();
            (name, std::fs::read_to_string(path).unwrap())
        })
        .collect();
    all.sort();
    all
}

fn names() -> Vec<String> {
    stored().into_iter().map(|(name, _)| name).collect()
}

/// What the list has for each account here.
fn list(root: &Path) -> Value {
    let text = std::fs::read(root.join("known-computers.json")).unwrap_or_default();
    let all: Value = serde_json::from_slice(&text).unwrap_or_default();
    all["accounts"].clone()
}

impl Computer {
    /// The people on the list of `login`.
    fn people(&self, login: &str) -> Vec<Value> {
        let server = self.said.lock().unwrap().server.clone();
        let account = account_of(login, "dev_0", &server);
        let its = &list(self.dir.path())[kept::id(&account)];
        its["people"].as_array().cloned().unwrap_or_default()
    }

    /// The computers on it: their id, how each is known, and the key.
    fn known(&self, login: &str) -> Vec<(String, String, Option<String>)> {
        let people = self.people(login);
        let all = people
            .iter()
            .flat_map(|p| p["computers"].as_array().unwrap());
        let way = |way: &Value| match way {
            Value::String(way) => way.clone(),
            other => other.to_string(),
        };
        let one = |c: &Value| {
            let key = c["key"].as_str().map(str::to_owned);
            (
                c["device"].as_str().unwrap().to_owned(),
                way(&c["way"]),
                key,
            )
        };
        all.map(one).collect()
    }

    fn ends_registration(&self, credential: &str) {
        let mut said = self.said.lock().unwrap();
        said.ends.push(credential.into());
        said.knows.remove(credential);
        drop(said);
        self.handler.link.reload();
    }
}

fn known(device: &str, way: &str, key: &str) -> (String, String, Option<String>) {
    (device.into(), way.into(), Some(key.into()))
}

/// Otherwise the server could bring the first day back whenever it likes (ADR-0028, point 2).
#[tokio::test(flavor = "multi_thread")]
async fn ac_16_a_registration_that_the_server_ended_keeps_the_list_and_the_key() {
    let name =
        "switching::keys::ac_16_a_registration_that_the_server_ended_keeps_the_list_and_the_key";
    let Some(pc) = elifs_computer(name).await else {
        return;
    };
    let brings = |named: &[_]| pc.said.lock().unwrap().brings = vec![computers("team_1", named)];
    brings(&[("deniz", "dev_d", Some(DENIZ))]);
    background::start(&pc.handler);
    let first = [known("dev_d", "first_sight", DENIZ)];
    soon("the list", || pc.known("elif") == first).await;
    let key = stored();
    assert_eq!(names(), ["dev_1_team"]);

    pc.ends_registration("first of elif");
    soon("the end", || pc.handler.link.state() == LinkState::Removed).await;
    assert_eq!((stored(), pc.known("elif")), (key.clone(), first.to_vec()));

    // A login that begins, and is not confirmed.
    let login = pc.change().await;
    assert!(account::load(&pc.handler.paths).is_none());
    assert_eq!((stored(), pc.known("elif")), (key.clone(), first.to_vec()));

    // Meanwhile the server has other keys: it is no first day.
    brings(&[
        ("deniz", "dev_d", Some(OTHER)),
        ("deniz", "dev_e", Some(OTHER)),
    ]);
    pc.confirms("elif", "dev_3");
    logged_in(pc.wait(&login).await);
    let not_confirmed = "{\"not_confirmed\":\"new\"}";
    let now = [first[0].clone(), known("dev_e", not_confirmed, OTHER)];
    soon("the second login", || pc.known("elif") == now).await;
    assert!(pc.people("elif")[0]["computers"][0]["other_key"].is_i64());
    // The earlier key waits until it has introduced the new one.
    assert_eq!(names(), ["dev_1_team", "dev_3_team"]);
    assert_eq!(stored()[0], key[0]);
    assert_ne!(stored()[1].1, key[0].1);
}

/// Another folder of keys would be one of a computer before.
fn fresh(store: &Path) {
    let mut keys = store.as_os_str().to_owned();
    keys.push(".team");
    let _ = std::fs::remove_dir_all(keys);
}

async fn keys_store(name: &str) -> Option<PathBuf> {
    store(&format!("keys::{name}")).await
}

impl Computer {
    /// The account in use is linked, without a connection: what `hello` names, and deniz's friend
    /// can, known from the first day.
    fn is_linked(&self) -> Option<String> {
        let here = account::load(&self.handler.paths).unwrap();
        let public = self.handler.team_keys.begins(&here);
        self.hears(&[("can", "dev_c", Some(DENIZ))]);
        public
    }

    /// The same without anything from the server.
    fn is_linked_only(&self) -> Option<String> {
        let here = account::load(&self.handler.paths).unwrap();
        self.handler.team_keys.begins(&here)
    }

    fn hears(&self, named: &[(&str, &str, Option<&str>)]) {
        let envelope = serde_json::from_value(computers("team_1", named)).unwrap();
        assert!(self.handler.team_keys.on_envelope(&envelope));
    }

    /// The computers of the registrations that `login` has noted here.
    fn noted(&self, login: &str) -> Vec<String> {
        let server = self.said.lock().unwrap().server.clone();
        let its = &list(self.dir.path())[kept::id(&account_of(login, "dev_0", &server))];
        let all = its["registrations"].as_array().into_iter().flatten();
        all.map(|r| r["device"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The relay does not take this computer for `login` any more, nor does the store have what it
    /// was logged in with.
    fn needs_login(&self, store: &Path, device: &str) {
        let entry = std::fs::read_dir(store).unwrap();
        let mut entry = entry.map(|f| f.unwrap().path());
        let its = entry.find(|f| f.to_str().unwrap().ends_with(device));
        std::fs::remove_file(its.unwrap()).unwrap();
        self.handler.link.reload();
    }
}

fn friend() -> Vec<(String, String, Option<String>)> {
    vec![known("dev_c", "first_sight", DENIZ)]
}

/// K-2 and K-4: each way in which a person takes the account off this computer.
#[tokio::test(flavor = "multi_thread")]
async fn k_2_a_key_leaves_with_the_person_and_the_list_stays() {
    let name = "k_2_a_key_leaves_with_the_person_and_the_list_stays";
    let Some(store) = keys_store(name).await else {
        return;
    };
    for way in ["logout", "remove", "device", "change"] {
        fresh(&store);
        let pc = Computer::new(&store).await;
        pc.turns_to("deniz").await;
        pc.is_linked().unwrap();
        pc.turns_to("elif").await;
        pc.is_linked().unwrap();
        let of_deniz = stored()[1].clone();
        assert_eq!(names(), ["dev_1_team", "dev_2_team"]);
        match way {
            "logout" => drop(pc.ask(Request::Logout).await),
            "remove" => drop(pc.remove("elif").await),
            "device" => {
                pc.said.lock().unwrap().does_all = true;
                let device = "dev_1".into();
                let reply = pc.ask(Request::DeviceRemove { device }).await;
                assert_eq!(reply, Response::Saved);
            }
            _ => {
                let login = pc.change().await;
                pc.confirms("naz", "dev_9");
                logged_in(pc.wait(&login).await);
            }
        }
        assert_eq!(stored(), [of_deniz], "{way}");
        assert!(pc.noted("elif").is_empty() && pc.noted("deniz") == ["dev_2"]);
        assert_eq!((pc.known("elif"), pc.known("deniz")), (friend(), friend()));
        // Nor does the service remember it.
        assert!(pc.handler.team_keys.own().is_none(), "{way}");

        // One that is kept, and not in use.
        assert_eq!(
            pc.remove("deniz").await,
            Response::LoggedOut { relay: None }
        );
        assert!(names().is_empty() && pc.noted("deniz").is_empty());
        assert_eq!(pc.known("deniz"), friend(), "{way}");
    }
}

/// K-3: a login that takes the place of one of the same person, by each way there is.
#[tokio::test(flavor = "multi_thread")]
async fn k_3_a_new_login_leaves_the_earlier_key_and_the_list() {
    let name = "k_3_a_new_login_leaves_the_earlier_key_and_the_list";
    let Some(store) = keys_store(name).await else {
        return;
    };
    for way in ["add", "change", "kept", "elsewhere"] {
        fresh(&store);
        let mut pc = Computer::new(&store).await;
        let paths = pc.handler.paths.clone();
        pc.is_linked().unwrap();
        let key = stored();
        match way {
            "add" => {
                pc.needs_login(&store, "dev_1");
                logged_in(pc.added("elif", "dev_9").await);
            }
            "change" => {
                pc.needs_login(&store, "dev_1");
                let login = pc.change().await;
                assert!(account::load(&paths).is_none());
                assert_eq!((stored(), pc.known("elif")), (key.clone(), friend()));
                pc.confirms("elif", "dev_9");
                logged_in(pc.wait(&login).await);
            }
            "kept" => {
                pc.turns_to("deniz").await;
                pc.said.lock().unwrap().knows.remove("dev_1 of elif");
                assert_eq!(code(&pc.switch("elif").await), "login_needed");
                logged_in(pc.added("elif", "dev_9").await);
            }
            // By a version from before, which knows nothing of the accounts that are kept.
            _ => {
                pc.turns_to("deniz").await;
                let elif = account_of("elif", "dev_9", &pc.server());
                let text = serde_json::to_vec(&elif).unwrap();
                std::fs::write(account::account_file(&paths), text).unwrap();
                pc = pc.starts_again();
            }
        }
        let now = account::load(&paths).unwrap();
        assert_eq!(now.device_id, "dev_9", "{way}");
        assert_eq!(
            (stored(), pc.known("elif")),
            (key.clone(), friend()),
            "{way}"
        );
        pc.is_linked().unwrap();
        assert_eq!(names(), ["dev_1_team", "dev_9_team"]);
        assert_eq!(stored()[0], key[0], "{way}");
        assert_eq!(pc.noted("elif"), ["dev_1", "dev_9"]);
        // It is no first day, although nothing else of elif is as it was.
        pc.hears(&[
            ("can", "dev_c", Some(OTHER)),
            ("can", "dev_c2", Some(OTHER)),
        ]);
        assert_eq!(pc.known("elif")[0], friend()[0], "{way}");
        assert_eq!(pc.known("elif")[1].1, "{\"not_confirmed\":\"new\"}");

        // What part of K-3 is here: the earlier key does its work, and goes.
        let keeper = Keeper::of(&paths);
        let earlier = keeper.earlier(&now).unwrap();
        assert_eq!(earlier.len(), 1);
        assert_eq!(earlier[0].computer.account.as_str(), "acc_elif");
        keeper.introduced(&now, earlier[0].computer.device.as_str());
        assert_eq!(names(), ["dev_9_team"]);
    }
}

/// K-4: a switch moves neither key nor list, and each account has its own.
#[tokio::test(flavor = "multi_thread")]
async fn k_4_two_accounts_on_one_computer_have_nothing_in_common() {
    let name = "k_4_two_accounts_on_one_computer_have_nothing_in_common";
    let Some(store) = keys_store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let elif = pc.is_linked().unwrap();
    assert_eq!(
        names(),
        ["dev_1_team"],
        "one that is not in use has none yet"
    );
    pc.turns_to("deniz").await;
    assert!(!pc.handler.team_keys.is_told(Some("team_1")));
    assert!(pc.known("deniz").is_empty());
    let deniz = pc
        .handler
        .team_keys
        .begins(&account::load(&pc.handler.paths).unwrap());
    // elif is a teammate too, with the key that this very computer made, and another server's word.
    pc.hears(&[
        ("elif", "dev_1", Some(&elif)),
        ("can", "dev_c", Some(OTHER)),
    ]);
    assert_ne!(deniz.as_ref(), Some(&elif));
    let of_deniz = [
        known("dev_1", "first_sight", &elif),
        known("dev_c", "first_sight", OTHER),
    ];
    assert_eq!(pc.known("deniz"), of_deniz);
    assert_eq!(pc.known("elif"), friend());
    let (file, keys) = (pc.dir.path().join("known-computers.json"), stored());
    let before = std::fs::read(&file).unwrap();
    pc.turns_to("elif").await;
    pc.turns_to("mert").await;
    pc.turns_to("elif").await;
    assert_eq!((std::fs::read(&file).unwrap(), stored()), (before, keys));
    assert_eq!(pc.is_linked(), Some(elif));
}

/// K-1, K-5: a store that does not last, then does, is locked for a while, and is open again; as the
/// keyring of a desktop on Linux can be. What people read says which it is.
#[tokio::test(flavor = "multi_thread")]
async fn k_5_a_store_that_lasts_later_or_is_locked_has_its_own_words() {
    use weavr_client::LineCase;
    let name = "k_5_a_store_that_lasts_later_or_is_locked_has_its_own_words";
    let Some(store) = keys_store(name).await else {
        return;
    };
    let cases = |pc: &Computer| match pc.handler.talk.list_for(None, true) {
        Response::Talk(list) => {
            let lines = list.lines.unwrap().into_iter();
            lines.map(|line| line.case).collect::<Vec<_>>()
        }
        other => panic!("{other:?}"),
    };
    // A file beside the entry of elif's key says how the store is.
    let beside = |pc: &Computer, how: &str| {
        let server = pc.said.lock().unwrap().server.clone();
        let entry = format!("{server}|dev_1|team");
        let entry = entry.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let mut folder = store.clone().into_os_string();
        folder.push(".team");
        std::fs::create_dir_all(&folder).unwrap();
        PathBuf::from(folder).join(entry).with_extension(how)
    };
    let pc = Computer::new(&store).await;
    let elif = pc.is_linked_only().unwrap();
    let (locked, forgets) = (beside(&pc, "locked"), beside(&pc, "forgets"));
    assert_eq!(cases(&pc), []);

    // After a restart nobody has unlocked it yet: neither lost nor "keeps none".
    let pc = pc.starts_again();
    std::fs::write(&locked, "").unwrap();
    assert_eq!(pc.is_linked_only(), None);
    assert_eq!(cases(&pc), [LineCase::KeyUnreadable]);
    assert!(!pc.handler.team_keys.turn());
    std::fs::remove_file(&locked).unwrap();
    assert!(pc.handler.team_keys.turn(), "the link begins anew");
    assert_eq!(
        (pc.is_linked_only(), cases(&pc)),
        (Some(elif.clone()), vec![])
    );

    // Of a computer on which nothing lasts any more, too: it was made, so it is looked for.
    let pc = pc.starts_again();
    std::fs::write(&forgets, "").unwrap();
    assert_eq!(pc.is_linked_only(), Some(elif));
    std::fs::remove_file(&forgets).unwrap();

    // One that never had any, until its login is given to a store that lasts.
    fresh(&store);
    let pc = Computer::new(&store).await;
    let forgets = beside(&pc, "forgets");
    std::fs::write(&forgets, "").unwrap();
    assert_eq!(pc.is_linked_only(), None);
    assert_eq!(cases(&pc), [LineCase::NotLockedHere]);
    assert!(!pc.handler.team_keys.turn() && pc.noted("elif").is_empty());
    std::fs::remove_file(&forgets).unwrap();
    assert!(pc.handler.team_keys.turn());
    assert_eq!((names(), cases(&pc)), (vec!["dev_1_team".into()], vec![]));
}

/// The keyring of a desktop can be silent for seconds. Terminals are not to wait for that.
#[tokio::test(flavor = "multi_thread")]
async fn the_start_does_not_wait_for_what_the_secure_store_still_has_to_delete() {
    let name = "the_start_does_not_wait_for_what_the_secure_store_still_has_to_delete";
    let Some(store) = keys_store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    pc.is_linked_only().unwrap();
    let paths = pc.handler.paths.clone();
    let elif = account::load(&paths).unwrap();
    // The service stopped while elif left: the key has still to go.
    Keeper::of(&paths).ends(&elif);
    std::fs::remove_file(weavr_client::account_file(&paths)).unwrap();
    assert_eq!(names(), ["dev_1_team"]);
    // Somebody waits for the store meanwhile, and nobody else gets to it.
    let (go, waits) = std::sync::mpsc::channel::<()>();
    let busy = crate::team_keys::while_nobody_else(move || waits.recv());
    let runtime = tokio::runtime::Handle::current();
    let start = tokio::task::spawn_blocking(move || put_in_order_with(&paths, &runtime, true));
    let started = tokio::time::timeout(Duration::from_secs(20), start).await;
    go.send(()).unwrap();
    busy.join().unwrap().unwrap();
    started.expect("the start waited").unwrap();
    soon("it goes all the same", || names().is_empty()).await;
}

/// K-1, over a real link: what is made is named, and what is not there is not.
#[tokio::test(flavor = "multi_thread")]
async fn k_1_the_first_word_of_each_link_names_the_same_key() {
    let name = "k_1_the_first_word_of_each_link_names_the_same_key";
    let Some(store) = keys_store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    background::start(&pc.handler);
    let named = || {
        let said = pc.said.lock().unwrap();
        let hellos = said.hellos.iter();
        let all = hellos.map(|hello| {
            assert!(
                hello["body"]["features"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("sealed.1"))
            );
            hello["body"].get("team_key").cloned()
        });
        all.collect::<Vec<_>>()
    };
    soon("a link", || named().len() == 1).await;
    pc.handler.link.reload();
    soon("another", || named().len() == 2).await;
    let public = json!(list(pc.dir.path()));
    let public = &public.as_object().unwrap().values().next().unwrap()["registrations"][0]["key"];
    assert_eq!(named(), [Some(public.clone()), Some(public.clone())]);
    // With another start, and without the key: no other one is made up.
    fresh(&store);
    let before = std::fs::read(pc.dir.path().join("known-computers.json")).unwrap();
    let pc = pc.starts_again();
    background::start(&pc.handler);
    let len = || pc.said.lock().unwrap().hellos.len();
    soon("a third", || len() == 3).await;
    let last = pc.said.lock().unwrap().hellos[2].clone();
    assert!(last["body"].get("team_key").is_none() && names().is_empty());
    assert!(
        last["body"]["features"]
            .as_array()
            .unwrap()
            .contains(&json!("sealed.1"))
    );
    let after = std::fs::read(pc.dir.path().join("known-computers.json")).unwrap();
    assert_eq!(after, before);
}

/// AC-23 and WR-PRD-01.
#[tokio::test(flavor = "multi_thread")]
async fn ac_23_without_an_account_no_key_is_made() {
    let name = "ac_23_without_an_account_no_key_is_made";
    let Some(store) = keys_store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    pc.ask(Request::Logout).await;
    let pc = pc.starts_again();
    background::start(&pc.handler);
    tokio::time::sleep(Duration::from_millis(300)).await;
    pc.handler.link.reload();
    assert_eq!(pc.handler.link.state(), LinkState::Local);
    assert!(pc.handler.team_keys.own().is_none() && names().is_empty());
    assert!(!pc.dir.path().join("known-computers.json").exists());
    assert!(pc.said.lock().unwrap().hellos.is_empty());
}

/// Each write, once as one that fails while the service runs on, and once as the last moment
/// before a stop.
async fn at_each_write(
    store: &Path,
    least: usize,
    mut round: impl AsyncFnMut(Computer, Trouble) -> usize,
) {
    let (said, server) = elifs_relay().await;
    let kinds: [fn(usize) -> Trouble; 2] = [Trouble::At, Trouble::From];
    for kind in kinds {
        for n in 0.. {
            fresh(store);
            let pc = Computer::at(store, Arc::clone(&said), &server);
            let steps = round(pc, kind(n)).await;
            if steps <= n {
                assert!(n >= least, "{n}");
                break;
            }
        }
    }
}

/// Does `work` with this trouble; gives how many writes there were.
async fn in_trouble<T>(trouble: Trouble, work: impl Future<Output = T>) -> (T, usize) {
    trouble::expect(Some(trouble));
    let done = work.await;
    (done, trouble::expect(None))
}

#[tokio::test(flavor = "multi_thread")]
async fn k_1_a_stop_while_the_key_is_made_leaves_one_or_none() {
    let name = "k_1_a_stop_while_the_key_is_made_leaves_one_or_none";
    let Some(store) = keys_store(name).await else {
        return;
    };
    at_each_write(&store, 2, async |pc, trouble| {
        let here = account::load(&pc.handler.paths).unwrap();
        let begins = async { pc.handler.team_keys.begins(&here) };
        let (named, steps) = in_trouble(trouble, begins).await;
        let before = stored();
        // What the server got to hear is written down.
        assert_eq!(
            named.is_some(),
            pc.noted("elif") == ["dev_1"],
            "{trouble:?}"
        );
        let pc = pc.starts_again();
        let now = pc.handler.team_keys.begins(&here).unwrap();
        assert!(named.is_none_or(|named| named == now), "{trouble:?}");
        assert!(before.is_empty() || stored() == before, "{trouble:?}");
        assert_eq!(
            (names(), pc.noted("elif")),
            (vec!["dev_1_team".into()], vec!["dev_1".into()])
        );
        steps
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn k_2_a_stop_while_an_account_leaves_leaves_it_here_or_takes_its_key() {
    let name = "k_2_a_stop_while_an_account_leaves_leaves_it_here_or_takes_its_key";
    let Some(store) = keys_store(name).await else {
        return;
    };
    for way in ["logout", "kept", "change"] {
        at_each_write(&store, 4, async |pc, trouble| {
            let at = format!("{way} {trouble:?}");
            let public = pc.is_linked().unwrap();
            let (all, here) = (stored(), account::load(&pc.handler.paths).unwrap());
            let request = match way {
                "logout" => Request::Logout,
                "kept" => {
                    let account = pc.id("elif").await;
                    pc.turns_to("deniz").await;
                    Request::AccountRemove { account }
                }
                _ => {
                    let login = pc.change().await;
                    pc.confirms("naz", "dev_9");
                    Request::LoginWait { login }
                }
            };
            let (_, steps) = in_trouble(trouble, pc.ask(request)).await;
            let pc = pc.starts_again();
            // Also with a login that does not work any more.
            let is_here = pc.names().await.iter().any(|n| n.starts_with("elif"));
            let now = (stored(), pc.noted("elif"));
            match is_here {
                true => {
                    assert_eq!(now, (all, vec!["dev_1".into()]), "{at}");
                    assert_eq!(pc.handler.team_keys.begins(&here), Some(public), "{at}");
                }
                false => assert_eq!(now, (vec![], vec![]), "{at}"),
            }
            assert_eq!(pc.known("elif"), friend(), "{at}");
            steps
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_16_a_stop_at_any_write_of_a_new_login_keeps_the_earlier_key_and_the_list() {
    let name = "ac_16_a_stop_at_any_write_of_a_new_login_keeps_the_earlier_key_and_the_list";
    let Some(store) = keys_store(name).await else {
        return;
    };
    for way in ["active", "kept"] {
        at_each_write(&store, 5, async |pc, trouble| {
            let at = format!("{way} {trouble:?}");
            pc.is_linked().unwrap();
            let key = stored();
            match way {
                "active" => pc.needs_login(&store, "dev_1"),
                _ => {
                    pc.turns_to("deniz").await;
                    pc.said.lock().unwrap().knows.remove("dev_1 of elif");
                    pc.switch("elif").await;
                }
            }
            let paths = pc.handler.paths.clone();
            let Response::LoginStarted { login, .. } = pc.adds(&pc.server()).await else {
                panic!("no login")
            };
            pc.confirms("elif", "dev_9");
            let logs_in = async {
                let reply = pc.wait(&login).await;
                let here = account::load(&paths);
                if let Some(here) = here.filter(|here| here.device_id == "dev_9") {
                    pc.handler.team_keys.begins(&here);
                    let keeper = Keeper::of(&paths);
                    keeper.introduced(&here, "dev_1");
                }
                reply
            };
            let (_, steps) = in_trouble(trouble, logs_in).await;
            let pc = pc.starts_again();
            assert_eq!(pc.known("elif"), friend(), "{at}");
            let here = account::load(&paths);
            let is_new = here.as_ref().is_some_and(|here| here.device_id == "dev_9");
            if is_new {
                let here = here.unwrap();
                pc.handler.team_keys.begins(&here).expect(&at);
                // Either it has still to introduce, or it has and is gone.
                let earlier = Keeper::of(&paths).earlier(&here).unwrap().len();
                assert_eq!(names().len(), 1 + earlier, "{at}");
                assert_eq!(pc.noted("elif").len(), 1 + earlier, "{at}");
                assert!(earlier == 0 || stored()[0] == key[0], "{at}");
            } else {
                assert_eq!(stored(), key, "{at}");
            }
            steps
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn n_1_a_stop_on_the_first_day_leaves_one_first_day() {
    let name = "n_1_a_stop_on_the_first_day_leaves_one_first_day";
    let Some(store) = keys_store(name).await else {
        return;
    };
    at_each_write(&store, 1, async |pc, trouble| {
        let here = account::load(&pc.handler.paths).unwrap();
        pc.handler.team_keys.begins(&here);
        let named = async { pc.hears(&[("can", "dev_c", Some(DENIZ))]) };
        let ((), steps) = in_trouble(trouble, named).await;
        let was_told = pc.handler.team_keys.is_told(Some("team_1"));
        assert_eq!(was_told, pc.known("elif") == friend(), "{trouble:?}");
        if let Trouble::At(_) = trouble {
            // The service runs on, and has it at the next turn.
            pc.handler.team_keys.turn();
            assert_eq!(pc.known("elif"), friend());
        }
        let was_known = pc.known("elif") == friend();
        let pc = pc.starts_again();
        pc.handler.team_keys.begins(&here);
        pc.hears(&[("can", "dev_c", Some(OTHER))]);
        let first = if was_known { DENIZ } else { OTHER };
        assert_eq!(pc.known("elif"), [known("dev_c", "first_sight", first)]);
        steps
    })
    .await;
}

/// K-1: without its key this registration is good for nothing in the team, so the login that the
/// panel asks for has to be a new one, although the relay still accepts the one before.
#[tokio::test(flavor = "multi_thread")]
async fn k_1_a_login_after_the_key_was_lost_brings_a_new_registration_and_a_new_key() {
    let name = "k_1_a_login_after_the_key_was_lost_brings_a_new_registration_and_a_new_key";
    let Some(store) = keys_store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    pc.is_linked().unwrap();
    let log_in = async |pc: &Computer| {
        let login = pc.change().await;
        pc.confirms("elif", "dev_9");
        logged_in(pc.wait(&login).await)
    };
    // While it is there, the login in use stays.
    let (account, same, _) = log_in(&pc).await;
    assert_eq!((account.device_id.as_str(), same), ("dev_1", true));
    assert_eq!(names(), ["dev_1_team"]);

    fresh(&store);
    let pc = pc.starts_again();
    assert_eq!(pc.is_linked(), None);
    let needed = |reply: Response| match reply {
        Response::Accounts { accounts } => accounts.iter().any(|a| a.active && a.login_needed),
        other => panic!("{other:?}"),
    };
    assert!(needed(pc.ask(Request::Accounts).await));
    let (account, same, _) = log_in(&pc).await;
    assert_eq!((account.device_id.as_str(), same), ("dev_9", false));
    assert_eq!(pc.known("elif"), friend(), "the list stays");
    pc.is_linked().unwrap();
    assert_eq!(names(), ["dev_9_team"]);
    assert_eq!(pc.known("elif"), friend(), "and it is no first day");
    assert!(!needed(pc.ask(Request::Accounts).await));
}

/// K-1: messages wait only as long as the key or the list cannot be read. The server hears of the
/// key in the first word of a link, so there has to be a new one.
#[tokio::test(flavor = "multi_thread")]
async fn k_1_a_key_that_can_be_read_again_is_named_on_a_new_link() {
    let name = "k_1_a_key_that_can_be_read_again_is_named_on_a_new_link";
    let Some(store) = keys_store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let public = pc.is_linked().unwrap();
    let file = pc.dir.path().join("known-computers.json");
    let good = std::fs::read(&file).unwrap();
    std::fs::write(&file, "{").unwrap();
    let pc = pc.starts_again();
    assert_eq!(pc.is_linked_only(), None);
    let keys = &pc.handler.team_keys;
    assert!(!keys.turn(), "it still cannot be read");
    std::fs::write(&file, good).unwrap();
    assert!(keys.turn());
    assert!(!keys.turn(), "once");
    assert_eq!(pc.is_linked_only(), Some(public));
}

/// AC-27: the server ends the registration of elif, and confirms the next login of elif as another
/// account; and that at every write.
#[tokio::test(flavor = "multi_thread")]
async fn ac_27_another_account_of_the_same_login_goes_on_with_the_list() {
    let name = "ac_27_another_account_of_the_same_login_goes_on_with_the_list";
    let Some(store) = keys_store(name).await else {
        return;
    };
    at_each_write(&store, 1, async |pc, trouble| {
        pc.is_linked().unwrap();
        let (key, before) = (stored(), pc.people("elif"));
        pc.needs_login(&store, "dev_1");
        let login = pc.change().await;
        pc.confirms("other", "dev_9");
        pc.said.lock().unwrap().confirmed["login"] = json!("Elif");
        logged_in(pc.wait(&login).await);
        let here = account::load(&pc.handler.paths).unwrap();
        assert_eq!(
            (here.account_id.as_str(), here.login.as_str()),
            ("acc_other", "Elif")
        );
        pc.handler.team_keys.begins(&here).unwrap();
        assert_eq!(names(), ["dev_1_team", "dev_9_team"]);

        // Another key for can, somebody new, and a second computer of this very account.
        let other = [
            ("can", "dev_c", Some(OTHER)),
            ("naz", "dev_n", Some(OTHER)),
            ("other", "dev_8", Some(OTHER)),
        ];
        let ((), steps) = in_trouble(trouble, async { pc.hears(&other) }).await;
        let pc = pc.starts_again();
        pc.handler.team_keys.begins(&here).unwrap();
        pc.hears(&other);
        let not_confirmed = "{\"not_confirmed\":\"new\"}";
        let now = [
            friend()[0].clone(),
            known("dev_n", "first_sight", OTHER),
            known("dev_8", not_confirmed, OTHER),
        ];
        assert_eq!(pc.known("other"), now, "{trouble:?}");
        let people = pc.people("other");
        assert!(people[0]["computers"][0]["other_key"].is_i64());
        assert!(people[0]["teams"]["team_1"].is_null());
        assert!(people[1]["teams"]["team_1"].is_i64(), "the room can say so");
        let its = &list(pc.dir.path())[kept::id(&here)];
        assert!(its["went_on"].is_i64());
        // The earlier account's own part and key stay, and introduce nobody of another account.
        assert_eq!(
            (pc.people("elif"), pc.noted("elif")),
            (before, vec!["dev_1".into()])
        );
        assert_eq!(
            (stored()[0].clone(), pc.noted("other")),
            (key[0].clone(), vec!["dev_9".into()])
        );
        assert!(
            Keeper::of(&pc.handler.paths)
                .earlier(&here)
                .unwrap()
                .is_empty()
        );
        steps
    })
    .await;
}

/// N-5: a login says that this computer is new; and what the server brings goes to the right place.
#[tokio::test(flavor = "multi_thread")]
async fn n_5_a_login_makes_this_computer_a_new_one_of_its_account() {
    let name = "n_5_a_login_makes_this_computer_a_new_one_of_its_account";
    let Some(store) = keys_store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    pc.is_linked().unwrap();
    let joins = |login: &str| {
        let server = pc.said.lock().unwrap().server.clone();
        let its = kept::id(&account_of(login, "dev_0", &server));
        list(pc.dir.path())[its]["joins"].clone()
    };
    // One that was logged in before there were keys is not.
    assert!(joins("elif").is_null());
    logged_in(pc.added("naz", "dev_9").await);
    assert_eq!(joins("naz"), "dev_9");
    pc.turns_to("elif").await;
    logged_in(pc.switch("naz").await);
    assert_eq!(joins("naz"), "dev_9", "a switch is no login");
}

/// Another login name begins a first day, and where it came in the place of one here that is said:
/// not at the very first login, and not for an account beside one that works.
#[tokio::test(flavor = "multi_thread")]
async fn n_1_a_first_day_in_the_place_of_a_known_account_is_said() {
    let name = "n_1_a_first_day_in_the_place_of_a_known_account_is_said";
    let Some(store) = keys_store(name).await else {
        return;
    };
    for (way, is_said) in [
        ("ended", true),
        ("ended, beside it", true),
        ("change", true),
        ("beside", false),
        ("the same login", false),
        ("nobody known", false),
    ] {
        fresh(&store);
        let pc = Computer::new(&store).await;
        if way != "nobody known" {
            pc.is_linked().unwrap();
        }
        let says = |pc: &Computer| {
            let here = account::load(&pc.handler.paths).unwrap();
            let known = pc.handler.team_keys.known(&here).unwrap();
            let lines = known.lines(&here, None, weavr_client::now_ms());
            lines
                .iter()
                .any(|l| l.case == weavr_client::LineCase::FirstDayAgain)
        };
        assert!(!says(&pc), "{way}");
        match way {
            "ended" | "the same login" => {
                pc.needs_login(&store, "dev_1");
                let login = pc.change().await;
                pc.confirms("other", "dev_9");
                let called = if way == "ended" { "elif-1" } else { "elif" };
                pc.said.lock().unwrap().confirmed["login"] = json!(called);
                logged_in(pc.wait(&login).await);
            }
            "ended, beside it" => {
                pc.turns_to("deniz").await;
                pc.said.lock().unwrap().knows.remove("dev_1 of elif");
                assert_eq!(code(&pc.switch("elif").await), "login_needed");
                logged_in(pc.added("naz", "dev_9").await);
                logged_in(pc.switch("naz").await);
            }
            "change" | "nobody known" => {
                let login = pc.change().await;
                pc.confirms("naz", "dev_9");
                logged_in(pc.wait(&login).await);
            }
            _ => {
                logged_in(pc.added("naz", "dev_9").await);
                logged_in(pc.switch("naz").await);
            }
        }
        pc.is_linked().unwrap();
        assert_eq!(says(&pc), is_said, "{way}");
    }
}

/// N-7 through the service: told to teammates, whatever became of the server's answer.
#[tokio::test(flavor = "multi_thread")]
async fn n_7_a_computer_that_is_taken_out_here_is_gone_and_said_to_be() {
    let name = "n_7_a_computer_that_is_taken_out_here_is_gone_and_said_to_be";
    let Some(store) = keys_store(name).await else {
        return;
    };
    let own = json!({"version": 1, "type": "computers", "message_id": "msg_c",
        "sender_device_id": "relay", "sender_account_id": "acc_relay",
        "sent_at": "2026-12-29T09:15:00Z", "body": {"people": [{"account": "acc_elif",
        "login": "elif", "computers": [{"device": "dev_7", "name": "Laptop", "key": OTHER}]}]}});
    for refuses in [
        None,
        Some(StatusCode::SERVICE_UNAVAILABLE),
        Some(StatusCode::NOT_FOUND),
    ] {
        fresh(&store);
        let pc = Computer::new(&store).await;
        pc.is_linked().unwrap();
        let h = &pc.handler;
        assert!(h.on_computers(&serde_json::from_value(own.clone()).unwrap()));
        pc.said.lock().unwrap().does_all = refuses.is_none();
        pc.said.lock().unwrap().refuses = refuses;
        h.link.close().await;
        let mut old = h.link.stand_in_with("acc_elif", &["talk"]);
        // The server may also say that it knows no such computer.
        let device = "laptop".to_owned();
        let reads = Arc::clone(h);
        let find = move || reads.read_account(Request::DeviceFind { device });
        let found = match tokio::task::spawn_blocking(find).await.unwrap() {
            Response::Json { value } => value["id"].clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(found, "dev_7");
        let device = "dev_7".to_owned();
        let reply = pc.ask(Request::DeviceRemove { device }).await;
        match refuses {
            Some(StatusCode::SERVICE_UNAVAILABLE) => {
                assert_eq!(code(&reply), "removed_here_only");
            }
            // It does not know it any more: then it is out there, too.
            _ => assert_eq!(reply, Response::Saved),
        }
        assert_eq!(pc.known("elif")[1], known("dev_7", "gone", OTHER));
        // Never to a server that does not know what it is; and nothing counts as tried there.
        assert!(old.try_recv().is_err());
        let mut link = h
            .link
            .stand_in_with("acc_elif", &["talk", weavr_protocol::SEALED]);
        h.carry_notes();
        let left = left_over(&mut link);
        assert_eq!(left.len(), 1, "{left:?}");
        assert_eq!(
            (&left[0]["type"], &left[0]["body"]["device"]),
            (&json!("sealed_note"), &json!("dev_c"))
        );
        // The next one at once, and not only at the next turn of the link.
        let device = "dev_8".to_owned();
        pc.ask(Request::DeviceRemove { device }).await;
        assert_eq!(left_over(&mut link)[0]["type"], "sealed_note");
    }
}

/// Another computer, with a folder of its own, and what it named when it linked.
fn second(dir: &Path, server: &str, login: &str) -> (Arc<DaemonHandler>, String) {
    let paths = StatePaths::at(dir);
    let account = account_of(login, "dev_7", server);
    credentials::keep(&paths, &account, "of dev_7").unwrap();
    credentials::switch(&paths, &kept::id(&account), false).unwrap();
    let handler = started(&paths);
    handler
        .team_keys
        .is_logged_in(&account, &std::collections::BTreeSet::new(), Moment::now());
    let public = handler.team_keys.begins(&account).unwrap();
    (handler, public)
}

fn own_computers(named: &[(&str, &str)]) -> weavr_protocol::Envelope {
    let named: Vec<_> = named
        .iter()
        .map(|(d, key)| ("elif", *d, Some(*key)))
        .collect();
    let mut envelope = computers("team_1", &named);
    envelope.as_object_mut().unwrap().remove("team_id");
    serde_json::from_value(envelope).unwrap()
}

type Sent = tokio::sync::mpsc::UnboundedReceiver<String>;
type End<'a> = (&'a Arc<DaemonHandler>, Sent, &'static str, &'static str);

/// What either of two computers sends reaches the other one, as the relay passes it on.
fn carried(one: End, other: End) -> tokio::task::JoinHandle<()> {
    let (to_one, to_other) = (Arc::clone(one.0), Arc::clone(other.0));
    let ((_, mut from_one, a, d), (_, mut from_other, b, e)) = (one, other);
    tokio::spawn(async move {
        loop {
            let (text, account, device, to) = tokio::select! {
                Some(text) = from_one.recv() => (text, a, d, &to_other),
                Some(text) = from_other.recv() => (text, b, e, &to_one),
                else => return,
            };
            let mut envelope = weavr_protocol::parse(&text).unwrap();
            weavr_protocol::stamp_sender(&mut envelope, account, device);
            to.on_computers(&envelope);
        }
    })
}

/// N-6: the two computers compare, not the people. deniz knows elif's first computer; a second one
/// is on elif's own list from the first day, by the server's word alone.
#[tokio::test(flavor = "multi_thread")]
async fn ac_11_comparing_does_not_vouch_for_a_computer_only_the_server_named() {
    let name = "ac_11_comparing_does_not_vouch_for_a_computer_only_the_server_named";
    let Some(store) = keys_store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let first = pc.is_linked().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (deniz, second) = second(dir.path(), &pc.server(), "deniz");
    let elif = Arc::clone(&pc.handler);
    assert!(elif.on_computers(&own_computers(&[("dev_1", &first), ("dev_x", OTHER)])));
    let names = |h: &Arc<DaemonHandler>, all: &[(&str, &str, Option<&str>)]| {
        let all = serde_json::from_value(computers("team_1", all)).unwrap();
        assert!(h.on_computers(&all));
    };
    let (one, two) = (
        ("elif", "dev_1", Some(&*first)),
        ("deniz", "dev_7", Some(&*second)),
    );
    let made_up = ("elif", "dev_x", Some(OTHER));
    for h in [&elif, &deniz] {
        h.link.close().await;
        names(h, &[one, two]);
        names(h, &[one, made_up, two]);
    }
    let of_elif = || list(dir.path()).to_string();
    assert!(of_elif().contains("not_confirmed"));

    let features = [weavr_protocol::SEALED];
    let from_elif = elif.link.stand_in_with("acc_elif", &features);
    let from_deniz = deniz.link.stand_in_with("acc_deniz", &features);
    let carries = carried(
        (&elif, from_elif, "acc_elif", "dev_1"),
        (&deniz, from_deniz, "acc_deniz", "dev_7"),
    );
    let asks = |h: &Arc<DaemonHandler>, request: Request| {
        let h = Arc::clone(h);
        tokio::task::spawn_blocking(move || h.person_request(request))
    };
    let with = |login: &str| Some(format!("acc_{login}"));
    let show = Request::CodeShow {
        account: with("elif"),
    };
    let shown = asks(&deniz, show).await.unwrap();
    let Response::CodeShown { code: shown, .. } = shown else {
        panic!("{shown:?}")
    };
    let enter = |account: Option<String>| Request::CodeEnter {
        code: shown.clone(),
        account,
        device: None,
    };
    // Typed for somebody else it is tried nowhere, and is not used up by it.
    assert_eq!(
        code(&asks(&elif, enter(None)).await.unwrap()),
        "code_not_accepted"
    );
    let compared = asks(&elif, enter(with("deniz"))).await.unwrap();
    let Response::Compared {
        account,
        login,
        computer,
    } = compared
    else {
        panic!("{compared:?}")
    };
    assert_eq!((account.as_str(), login.as_str()), ("acc_deniz", "deniz"));
    assert_eq!(
        (computer.device.as_str(), computer.known),
        ("dev_7", weavr_client::KnownBy::Code)
    );

    // At deniz: the one that was compared, and not the other one of the same person.
    let ways = || match deniz.known_people(Some("team_1")) {
        Response::Computers { people } => {
            let elif = people.into_iter().find(|p| p.login == "elif").unwrap();
            let its = elif.computers.into_iter().map(|c| (c.device, c.known));
            its.collect::<Vec<_>>()
        }
        other => panic!("{other:?}"),
    };
    let expected = [
        ("dev_1".to_owned(), weavr_client::KnownBy::Code),
        ("dev_x".to_owned(), weavr_client::KnownBy::NotConfirmed),
    ];
    soon("the code", || ways() == expected).await;
    // Whatever goes on afterwards, elif says nothing of that one.
    for h in [&elif, &deniz] {
        h.computers_changed();
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(ways(), expected);
    // No list goes to a teammate: it is for one's own.
    assert!(!of_elif().contains("acc_can"));
    // The line in the room of the two, at the one that showed the code.
    let said = match deniz.talk.list(None) {
        Response::Talk(list) => list.lines.unwrap(),
        other => panic!("{other:?}"),
    };
    let compared = weavr_client::LineCase::Compared;
    let room = said
        .iter()
        .find(|l| l.case == compared)
        .unwrap()
        .room
        .clone();
    assert_eq!(room, with("elif"));
    carries.abort();
}

/// N-5 with the requests of a surface: the code is shown at the new one, typed at the earlier one,
/// and each says what it has to.
#[tokio::test(flavor = "multi_thread")]
async fn n_5_a_code_that_is_shown_here_is_typed_there() {
    let name = "n_5_a_code_that_is_shown_here_is_typed_there";
    let Some(store) = keys_store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    let server = pc.server();
    let first = pc.is_linked().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (new, second) = second(dir.path(), &server, "elif");
    let old = Arc::clone(&pc.handler);
    assert!(old.on_computers(&own_computers(&[("dev_1", &first)])));
    for handler in [&old, &new] {
        handler.link.close().await;
        let both = [("dev_1", &*first), ("dev_7", &*second)];
        assert!(handler.on_computers(&own_computers(&both)));
    }
    let asks = |h: &Arc<DaemonHandler>, request: Request| {
        let h = Arc::clone(h);
        tokio::task::spawn_blocking(move || h.person_request(request))
    };
    let show = || Request::CodeShow { account: None };
    let enter = |code: &str| Request::CodeEnter {
        code: weavr_client::PairCode(code.into()),
        account: None,
        device: None,
    };
    // Not linked, or to a server that cannot carry it.
    assert_eq!(code(&asks(&new, show()).await.unwrap()), "not_linked");
    let _older = new.link.stand_in_with("acc_elif", &["talk"]);
    assert_eq!(code(&asks(&new, show()).await.unwrap()), "server_too_old");
    assert_eq!(
        code(&asks(&old, enter("7K3M")).await.unwrap()),
        "not_linked"
    );

    let features = [weavr_protocol::SEALED];
    let from_old = old.link.stand_in_with("acc_elif", &features);
    let from_new = new.link.stand_in_with("acc_elif", &features);
    let carries = carried(
        (&old, from_old, "acc_elif", "dev_1"),
        (&new, from_new, "acc_elif", "dev_7"),
    );
    assert_eq!(
        code(&asks(&old, enter("7K3M")).await.unwrap()),
        "code_not_accepted"
    );
    let Response::CodeShown {
        code: shown,
        expires_in_secs,
    } = asks(&new, show()).await.unwrap()
    else {
        panic!("no code")
    };
    assert_eq!(expires_in_secs, 300);
    let compared = asks(&old, enter(&shown.0)).await.unwrap();
    let Response::Compared {
        account,
        login,
        computer,
    } = compared
    else {
        panic!("{compared:?}")
    };
    assert_eq!((account.as_str(), login.as_str()), ("acc_elif", "elif"));
    assert_eq!(
        (computer.device.as_str(), computer.known),
        ("dev_7", weavr_client::KnownBy::Code)
    );

    // The one that showed it says so by its line, and has the list of the other.
    let is_said = || {
        let Response::Talk(list) = new.talk.list(None) else {
            panic!("no list")
        };
        let mut lines = list.lines.unwrap().into_iter();
        lines.any(|l| l.case == weavr_client::LineCase::Compared && l.room.is_none())
    };
    soon("the line", is_said).await;
    let knows_can = || match new.known_people(None) {
        Response::Computers { people } => {
            people.len() == 1 && list(dir.path()).to_string().contains("acc_can")
        }
        other => panic!("{other:?}"),
    };
    soon("the list", knows_can).await;
    // Once.
    assert_eq!(
        code(&asks(&old, enter(&shown.0)).await.unwrap()),
        "code_not_accepted"
    );
    carries.abort();
}

/// N-4 and N-12: what is not offered is refused in the service, whatever a surface asks.
#[tokio::test(flavor = "multi_thread")]
async fn n_4_a_press_that_is_not_offered_is_refused() {
    let name = "n_4_a_press_that_is_not_offered_is_refused";
    let Some(store) = keys_store(name).await else {
        return;
    };
    let pc = Computer::new(&store).await;
    pc.is_linked().unwrap();
    pc.hears(&[("can", "dev_c", Some(DENIZ)), ("can", "dev_x", Some(OTHER))]);
    let press = |device: &str| Request::ComputerConfirm {
        device: device.into(),
    };
    let refused = |reply: Response| code(&reply).to_owned();
    for device in ["dev_x", "dev_c", "dev_1", "dev_q", "?"] {
        let reply = pc.handler.person_request(press(device));
        assert_eq!(refused(reply), "computer_not_confirmable", "{device}");
    }
    pc.hears(&[("can", "dev_x", Some(OTHER))]);
    // Not without a check of who asks.
    for request in [press("dev_x"), Request::CodeShow { account: None }] {
        use crate::ipc::Handler;
        assert_eq!(refused(pc.handler.handle(request)), "caller_unverified");
    }
    assert_eq!(pc.handler.person_request(press("dev_x")), Response::Saved);
    assert_eq!(pc.known("elif")[1], known("dev_x", "press", OTHER));
    let people = match pc.handler.known_people(Some("team_1")) {
        Response::Computers { people } => people,
        other => panic!("{other:?}"),
    };
    let ways: Vec<_> = people[0].computers.iter().map(|c| c.known).collect();
    assert_eq!(
        ways,
        [
            weavr_client::KnownBy::FirstSight,
            weavr_client::KnownBy::Press
        ]
    );
    // A list that cannot be read confirms nobody, and says so.
    std::fs::write(pc.dir.path().join("known-computers.json"), "?").unwrap();
    assert_eq!(
        refused(pc.handler.person_request(press("dev_x"))),
        "computer_not_saved"
    );
    assert_eq!(refused(pc.handler.known_people(None)), "list_unreadable");
}
