#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::json;

use super::*;

fn account_of(login: &str, device: &str) -> Account {
    Account {
        server: "https://weavr.example.org".into(),
        account_id: format!("acc_{login}"),
        login: login.into(),
        device_id: device.into(),
        device_name: "Masaustu".into(),
        team: None,
    }
}

/// elif is active, deniz is kept.
fn computer() -> (tempfile::TempDir, StatePaths, Account, Account) {
    let dir = tempfile::tempdir().unwrap();
    let paths = StatePaths::at(dir.path());
    let (elif, deniz) = (account_of("elif", "dev_1"), account_of("deniz", "dev_2"));
    save(&paths, &elif).unwrap();
    add(&paths, &deniz).unwrap();
    (dir, paths, elif, deniz)
}

fn entry(id: &str, owner: Option<&Account>) -> Value {
    let mut entry = json!({"id": id, "capabilities": ["ask"], "unlimited": true});
    if let Some(owner) = owner {
        entry["owner"] = json!(Owner::of(owner));
    }
    entry
}

/// The grants in this folder: their ids and whose they are.
fn grants_in(folder: &Path) -> Vec<(String, String)> {
    let all = entries(&std::fs::read(folder.join(GRANTS)).unwrap_or_default());
    let text = |v: &Value| v.as_str().unwrap_or("nobody").to_owned();
    let of = |e: &Value| (text(&e["id"]), text(&e["owner"]["account_id"]));
    all.iter().map(of).collect()
}

fn pair(id: &str, of: &str) -> (String, String) {
    (id.to_owned(), of.to_owned())
}

/// AC-12: files of the version before carry no name; they are the active account's.
#[test]
fn a_file_without_names_is_taken_in_by_the_active_account() {
    let (_dir, paths, elif, deniz) = computer();
    let all = json!([entry("grt_1", None), entry("grt_2", None), "?"]);
    std::fs::write(paths.root.join(GRANTS), all.to_string()).unwrap();
    settle(&paths).unwrap();
    let its = [pair("grt_1", "acc_elif"), pair("grt_2", "acc_elif")];
    assert_eq!(grants_in(&paths.root), its);
    // It stays as it is from then on, and goes with its account.
    let before = std::fs::read(paths.root.join(GRANTS)).unwrap();
    settle(&paths).unwrap();
    assert_eq!(std::fs::read(paths.root.join(GRANTS)).unwrap(), before);
    switch(&paths, &id(&deniz), false).unwrap();
    assert!(grants_in(&paths.root).is_empty());
    assert_eq!(grants_in(&folder(&paths, &elif)), its);
}

/// Whatever left a file of one account beside another one's record.
#[test]
fn what_names_another_account_goes_to_it_or_away() {
    let (_dir, paths, elif, deniz) = computer();
    let gone = account_of("mert", "dev_3");
    let all = json!([
        entry("grt_1", Some(&elif)),
        entry("grt_2", Some(&deniz)),
        entry("grt_3", Some(&gone)),
    ]);
    std::fs::write(paths.root.join(GRANTS), all.to_string()).unwrap();
    let pairings = |owner: &Account| {
        let owner = json!(Owner::of(owner));
        json!({"on": true, "owner": owner, "browsers": []}).to_string()
    };
    std::fs::write(paths.root.join(REMOTE), pairings(&deniz)).unwrap();
    settle(&paths).unwrap();
    let its = folder(&paths, &deniz);
    assert_eq!(grants_in(&paths.root), [pair("grt_1", "acc_elif")]);
    assert_eq!(grants_in(&its), [pair("grt_2", "acc_deniz")]);
    assert!(!paths.root.join(REMOTE).exists());
    assert_eq!(
        store::owner_in(&its.join(REMOTE)).unwrap(),
        Some(Owner::of(&deniz))
    );

    std::fs::write(paths.root.join(REMOTE), pairings(&gone)).unwrap();
    settle(&paths).unwrap();
    assert!(!paths.root.join(REMOTE).exists());
    assert_eq!(
        store::owner_in(&its.join(REMOTE)).unwrap(),
        Some(Owner::of(&deniz))
    );

    // In local use nothing in place is anybody's.
    std::fs::write(paths.root.join(GRANTS), all.to_string()).unwrap();
    std::fs::remove_file(paths.root.join(RECORD)).unwrap();
    settle(&paths).unwrap();
    assert!(!paths.root.join(GRANTS).exists());
}

/// A relay chooses the ids of accounts and computers.
#[test]
fn no_word_of_a_relay_becomes_part_of_a_path() {
    let (_dir, paths, _elif, deniz) = computer();
    let mut odd = account_of("can", "../../dev");
    odd.account_id = "../../acc".into();
    add(&paths, &odd).unwrap();
    let folder = folder(&paths, &odd);
    assert_eq!(folder.parent().unwrap(), paths.root.join("accounts"));
    let name = folder.file_name().unwrap().to_str().unwrap();
    assert!(name.len() == 24 && name.bytes().all(|b| b.is_ascii_hexdigit()));
    // The same relay, however its address was written.
    let mut slash = deniz.clone();
    slash.server.push('/');
    assert_eq!(id(&slash), id(&deniz));
    slash.server = "https://other.example.org".into();
    assert_ne!(id(&slash), id(&deniz));
}

#[test]
fn a_folder_that_cannot_be_read_is_nobodys() {
    let (_dir, paths, elif, deniz) = computer();
    let folders = paths.root.join("accounts");
    let its = std::fs::read(folder(&paths, &deniz).join(RECORD)).unwrap();
    // Without a record, with half of one, and with the record of somebody else.
    for (name, text) in [
        ("a", None),
        ("b", Some(&b"{\"acc"[..])),
        ("c", Some(&its[..])),
    ] {
        std::fs::create_dir(folders.join(name)).unwrap();
        if let Some(text) = text {
            std::fs::write(folders.join(name).join(RECORD), text).unwrap();
        }
    }
    std::fs::write(folders.join("d"), "a file").unwrap();
    let names = |all: Vec<Kept>| -> Vec<_> { all.into_iter().map(|k| k.account.login).collect() };
    assert_eq!(names(list(&paths)), ["deniz"]);
    settle(&paths).unwrap();
    switch(&paths, &id(&deniz), true).unwrap();
    let kept = list(&paths);
    assert!(kept.len() == 1 && kept[0].needs_login);
    assert_eq!(kept[0].account, elif);
    let e = switch(&paths, "c", false).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::NotFound);
    assert_eq!(account::load(&paths).unwrap(), deniz);
}
