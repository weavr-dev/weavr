//! A teammate's browser at a terminal that was shared with that person (`remote-2`).

use weavr_policy::Capability;

use super::super::super::access::tests::{GRANT, account, call_for};
use super::super::super::shares::tests::held;
use super::*;
use crate::ipc::SignWindow;

const VIEW: &[Capability] = &[Capability::View];
/// Whether this build opens typing too.
const TYPES: bool = cfg!(feature = "share-to-type");
/// The widest choice of this build.
const BOTH: &[Capability] = match TYPES {
    true => &[Capability::View, Capability::Control],
    false => VIEW,
};

struct Shared {
    home: Home,
    /// The one that shows the sign.
    window: Option<SignWindow>,
    service: Arc<Service>,
    code: [u8; 32],
}

impl Drop for Shared {
    fn drop(&mut self) {
        if let Some(process) = &self.service.process {
            let _ = process.kill();
        }
    }
}

/// A shell shared with deniz for an hour, while the owner's own remote access is off.
fn shared(capabilities: &[Capability]) -> Shared {
    shared_by(terminal().0, capabilities, 3600)
}

fn shared_by(service: Arc<Service>, capabilities: &[Capability], secs: i64) -> Shared {
    *service.state.lock().unwrap() = everything();
    let home = home_with(RemoteLimits::default());
    home.access.turn_off().1.unwrap();
    let window = Some(home.windows.open());
    let grant = held(GRANT, capabilities, secs);
    let code = home.access.share(&account(), &grant).unwrap();
    Shared {
        home,
        window,
        service,
        code: psk_from_code(&parse_pair_code(&code.0).unwrap()),
    }
}

impl Shared {
    fn process(&self) -> &Arc<PtyProcess> {
        self.service.process.as_ref().unwrap()
    }

    fn join(&self, noise: Browser) -> Page {
        join_for(&self.home, &self.service, noise, &call_for(GRANT))
    }

    /// The teammate's browser uses the code.
    async fn pairs(&self) -> Page {
        self.pairs_as("Firefox \u{b7} Linux").await
    }

    async fn pairs_as(&self, label: &str) -> Page {
        let about = prologue(Purpose::Share { grant_id: GRANT }, DEVICE);
        let own = example_key("browser_static");
        let mut page = self.join(Browser::pair(&own, &self.code, &about));
        let first = page.noise.write(b"");
        page.raw(first);
        let reply = page.frame().await.unwrap();
        page.noise.read(&reply).unwrap();
        let label = json!({"label": label}).to_string();
        let third = page.noise.write(label.as_bytes());
        page.raw(third);
        assert_eq!(page.next().await["type"], "paired");
        page.say(&json!({"type": "hello", "id": 1, "client": "0.1.0"}));
        assert_eq!(page.next().await["type"], "welcome");
        assert_eq!(page.next().await, the_terminal());
        page
    }

    /// It comes back without the code.
    async fn comes_back(&self) -> Page {
        let about = prologue(Purpose::Share { grant_id: GRANT }, DEVICE);
        let own = example_key("browser_static");
        let page = self.join(Browser::connect(&own, &key(), &about));
        page.connect().await
    }

    /// And shows the terminal; gives the first picture too.
    async fn watches(&self) -> (Page, String) {
        let mut page = self.pairs().await;
        let image = Self::sees(&mut page).await;
        (page, image)
    }

    /// The first picture of the terminal.
    async fn sees(page: &mut Page) -> String {
        page.say(&json!({"type": "attach", "id": 2, "view": 1, "session_id": SESSION}));
        assert_eq!(page.until("attached").await["view"], 1);
        let mut image = String::new();
        loop {
            let next = page.next().await;
            image += next["image"].as_str().unwrap_or_default();
            if next["last"] == true {
                return image;
            }
        }
    }

    /// Something happens in the terminal.
    async fn shows(&self, line: &str, text: &str) {
        self.process().write_input(&keys(line.as_bytes())).unwrap();
        wait_for(text, || self.process().screen_text().contains(text)).await;
    }

    /// The last key that was on its way is there now, or never comes.
    async fn settles(&self) -> String {
        wait_for("the last key", || self.home.access.typing(true) == 0).await;
        self.shows("echo bi^tti\r", "bitti").await;
        self.process().screen_text()
    }
}

/// The key of a picture. That there is one is not a teammate's affair either.
const ICON: &str = "00c0ffee00c0ffee00c0ffee00c0ffee";

/// What the owner sees of this computer: two terminals, in a folder with a telling name, and what
/// belongs to each (`remote-3`).
fn everything() -> StateBody {
    let path = "/projeler/gizli-magaza";
    let agent = json!({"name": "example-agent", "stage": "waiting"});
    let pane = json!({"pane": 1, "session_id": SESSION});
    serde_json::from_value(json!({
        "workspaces": [{"path": path, "name": "gizli-magaza", "active_tab": 0,
            "tabs": [{"name": "gizli-sekme", "title": null, "root": pane}]}],
        "sessions": [
            {"id": OTHER, "name": "gizli-api", "workspace": path,
                "started_at": "2027-01-01T09:00:00Z", "agent": agent},
            {"id": SESSION, "name": "frontend", "workspace": path,
                "started_at": "2027-01-01T09:30:00Z", "agent": agent, "icon": ICON,
                "started_by": OTHER, "home": "/projeler/gizli-ev", "background_more": 4,
                "background": [
                    {"kind": "shell", "name": "gizli-derleme", "waits_for": OTHER},
                    {"kind": "subagent", "name": "gizli-iş"},
                ]},
        ],
        "truncated": true,
    }))
    .unwrap()
}

/// And what a teammate hears of it: the example of the contract.
fn the_terminal() -> Value {
    let examples =
        include_str!("../../../../../../crates/protocol/contract/remote-2/messages.json");
    let examples: Value = serde_json::from_str(examples).unwrap();
    examples["to_browser"][0].clone()
}

/// Everything the computer sent before it closed, terminal bytes too.
async fn rest(page: &mut Page) -> (String, Option<CloseCode>) {
    let ended = tokio::time::timeout(SOON, &mut page.task).await;
    ended.expect("the stream ends").unwrap();
    let mut said = String::new();
    while let Ok(frame) = page.rx.try_recv() {
        match Record::decode(&page.noise.read(&frame).unwrap()).unwrap() {
            Record::Output { bytes, .. }
            | Record::Snapshot { bytes, .. }
            | Record::Control(bytes) => said += &String::from_utf8_lossy(&bytes),
            other => panic!("{other:?}"),
        }
    }
    (said, page.closed.lock().unwrap().unwrap())
}

/// AC-3, AC-7, R-6, R-11.
#[tokio::test]
async fn ac_3_a_teammate_watches_the_terminal_and_comes_back_without_the_code() {
    let shared = shared(VIEW);
    shared.shows("echo es^ki\r", "eski").await;
    for n in 0..40 {
        let (line, text) = (format!("echo sa^tir{n}\r"), format!("satir{n}"));
        shared.shows(&line, &text).await;
    }
    let before = String::from_utf8(shared.process().view_snapshot_and_subscribe().0);
    assert!(before.unwrap().contains("eski"), "it has a history");

    let (mut page, image) = shared.watches().await;
    assert!(image.contains("satir39"), "{image}");
    assert!(!image.contains("eski"), "{image}");
    shared.shows("echo ye^ni\r", "yeni").await;
    page.until_shown(1, "yeni").await;
    drop(page.tx.take());
    page.end().await;

    shared.comes_back().await;
    assert!(!shared.home.access.is_on());
}

/// AC-11: with the right key and the right code, but for something else.
#[tokio::test]
async fn ac_11_a_channel_for_something_else_never_opens() {
    let shared = shared(VIEW);
    drop(shared.pairs().await);
    let other = "grt_5152535455565758595a5b5c";
    let own = example_key("browser_static");
    for purpose in [
        Purpose::Connect,
        Purpose::Pair,
        Purpose::Share { grant_id: other },
    ] {
        let about = prologue(purpose, DEVICE);
        let mut page = shared.join(Browser::connect(&own, &key(), &about));
        let first = page.noise.write(b"");
        page.raw(first);
        assert_eq!(page.end().await, (vec![], Some(CloseCode::NotPaired)));
        let mut page = shared.join(Browser::pair(&own, &shared.code, &about));
        let first = page.noise.write(b"");
        page.raw(first);
        assert_eq!(page.end().await, (vec![], Some(CloseCode::PairFailed)));
    }
}

/// AC-2: a changed page can send it; it is this computer that does not do it.
#[tokio::test]
async fn ac_2_who_may_only_watch_changes_nothing() {
    for tries in ["input", "resize", "release"] {
        let shared = shared(VIEW);
        let (mut page, _) = shared.watches().await;
        match tries {
            "input" => page.typed(1, b"echo giz^li\r"),
            "resize" => page.say(&json!({"type": tries, "view": 1, "cols": 60, "rows": 20})),
            _ => page.say(&json!({"type": tries, "view": 1})),
        }
        assert_eq!(rest(&mut page).await.1, Some(CloseCode::Invalid), "{tries}");
        assert_eq!(shared.process().size(), START);
        assert!(!shared.settles().await.contains("gizli"));
    }
}

/// `mobile-2` G-3, T-7: the app on the teammate's phone. For this computer it is one more browser:
/// a login of a phone opens nothing without the code of this sharing, and with it only shows the
/// terminal. What the app does by itself in a terminal of one's own, such as taking the size of its
/// screen, ends the stream here.
#[tokio::test]
async fn ac_2_ac_11_a_teammates_phone_watches_with_the_code_and_does_nothing_else() {
    const PHONE: &str = "Weavr app on Pixel 8";
    let own_of_the_phone = [
        json!("input"),
        json!({"type": "resize", "view": 1, "cols": 48, "rows": 30}),
        json!({"type": "start", "id": 9, "workspace": "/is", "cols": 48, "rows": 30}),
        json!({"type": "talk_open", "id": 9}),
        json!({"type": "chat_open", "id": 9, "session_id": "ses_1"}),
        json!({"type": "chat_say", "id": 9, "session_id": "ses_1", "text": "merhaba"}),
        json!({"type": "open", "id": 9, "request_id": "req_1"}),
    ];
    for tries in own_of_the_phone {
        let shared = shared(VIEW);
        shared.shows("echo mer^haba\r", "merhaba").await;
        // Logged in as the person whom the grant names, but nothing is proved yet.
        let about = prologue(Purpose::Share { grant_id: GRANT }, DEVICE);
        let own = example_key("browser_static");
        let mut early = shared.join(Browser::connect(&own, &key(), &about));
        let first = early.noise.write(b"");
        early.raw(first);
        assert_eq!(early.end().await, (vec![], Some(CloseCode::NotPaired)));

        let mut phone = shared.pairs_as(PHONE).await;
        assert!(Shared::sees(&mut phone).await.contains("merhaba"));
        let there = shared.home.access.watching();
        let there: Vec<_> = there.iter().map(|w| (w.login.as_str(), w.types)).collect();
        assert_eq!(there, [("deniz", false)], "the sign names the person");
        match tries == json!("input") {
            true => phone.typed(1, b"echo giz^li\r"),
            false => phone.say(&tries),
        }
        assert_eq!(
            rest(&mut phone).await.1,
            Some(CloseCode::Invalid),
            "{tries}"
        );
        assert_eq!(shared.process().size(), START, "{tries}");
        assert!(!shared.settles().await.contains("gizli"), "{tries}");
        assert_eq!(shared.service.calls(), Vec::<String>::new(), "{tries}");
    }
}

/// AC-7, R-5: with the wider choice too.
#[tokio::test]
async fn ac_7_no_other_terminal_and_nothing_but_the_terminal() {
    let ((_, process), (_, other)) = (terminal(), terminal());
    let service = Service {
        process: Some(process),
        other: Some(Arc::clone(&other)),
        ..Service::default()
    };
    let shared = shared_by(Arc::new(service), BOTH, 3600);
    let mut page = shared.pairs().await;
    let mut said = Vec::new();
    for (id, session) in [(2, OTHER), (3, "ses_yok")] {
        page.say(&json!({"type": "attach", "id": id, "view": id, "session_id": session}));
        let mut answer = page.next().await;
        assert_eq!(answer["code"], "not_found");
        for own in ["id", "view"] {
            assert_eq!(answer.as_object_mut().unwrap().remove(own), Some(json!(id)));
        }
        said.push(answer);
    }
    assert_eq!(said[0], said[1], "there is no other");
    other.kill().unwrap();
}

/// AC-1: every row of "What the computer accepts", for each choice. A yes leaves the stream
/// open; a no closes it, and nothing was done.
#[tokio::test]
async fn ac_1_each_row_of_what_the_computer_accepts() {
    let keys = json!("input");
    let (always, typing, never) = ([true, true], [false, true], [false, false]);
    let rows = [
        (json!({"type": "hello", "id": 9, "client": "0.1.0"}), always),
        (json!({"type": "ack", "view": 1, "bytes": 1}), always),
        (json!({"type": "pong"}), always),
        (
            json!({"type": "attach", "id": 9, "view": 9, "session_id": SESSION}),
            always,
        ),
        (
            json!({"type": "attach", "id": 9, "view": 9, "session_id": OTHER}),
            always,
        ),
        (json!({"type": "detach", "view": 1}), always),
        (keys.clone(), typing),
        (
            json!({"type": "resize", "view": 1, "cols": 60, "rows": 20}),
            typing,
        ),
        (json!({"type": "release", "view": 1}), typing),
        (
            json!({"type": "start", "id": 9, "workspace": "/is", "cols": 80, "rows": 24}),
            never,
        ),
        (
            json!({"type": "rename", "id": 9, "session_id": SESSION, "name": "x"}),
            never,
        ),
        (
            json!({"type": "terminate", "id": 9, "session_id": SESSION}),
            never,
        ),
        (json!({"type": "look", "id": 9, "work_id": "task/1"}), never),
        (json!({"type": "icon", "id": 9, "key": ICON}), never),
        (
            json!({"type": "open", "id": 9, "request_id": "req_1"}),
            never,
        ),
        (
            json!({"type": "decide", "id": 9, "request_id": "req_1", "rev": 1, "decision": "accept"}),
            never,
        ),
        (json!({"type": "talk_open", "id": 9}), never),
        (
            json!({"type": "talk_page", "id": 9, "room": "team_1", "before": null}),
            never,
        ),
        (
            json!({"type": "talk_people", "id": 9, "team": "team_1"}),
            never,
        ),
        (
            json!({"type": "talk_write", "id": 9, "team": "team_1", "room": "team_1",
                "message_id": "msg_0102030405060708090a0b0c0d0e0f10", "text": "hello"}),
            never,
        ),
        (
            json!({"type": "talk_read", "room": "team_1", "up_to": 1}),
            never,
        ),
        (json!({"type": "talk_close"}), never),
    ];
    for (choice, capabilities) in [VIEW, BOTH].into_iter().enumerate() {
        let shared = shared(capabilities);
        drop(shared.pairs().await);
        for (row, accepts) in &rows {
            let mut page = shared.comes_back().await;
            page.say(&json!({"type": "attach", "id": 2, "view": 1, "session_id": SESSION}));
            while page.next().await["last"] != true {}
            if *row == keys {
                page.typed(1, b"echo tus\r");
            } else {
                page.say(row);
            }
            page.say(&json!({"type": "attach", "id": 99, "view": 99, "session_id": "ses_yok"}));
            let what = format!("{row} {capabilities:?}");
            if accepts[usize::from(TYPES && choice == 1)] {
                while page.until("error").await["id"] != 99 {}
            } else {
                assert_eq!(page.end().await.1, Some(CloseCode::Invalid), "{what}");
            }
        }
        let mut page = shared.comes_back().await;
        page.say(&json!({"type": "bye"}));
        assert_eq!(page.end().await, (vec![], None));
        assert_eq!(shared.service.calls(), Vec::<String>::new());
    }
}

/// AC-7, R-5: looked for in every byte that was sent, whatever the browser asked for.
#[tokio::test]
async fn ac_7_no_folder_leaves_the_computer() {
    let shared = shared(BOTH);
    let (mut page, _) = shared.watches().await;
    if TYPES {
        page.typed(1, b"echo gor^undu\r");
        page.until_shown(1, "gorundu").await;
        page.say(&json!({"type": "resize", "view": 1, "cols": 60, "rows": 20}));
        page.until("size").await;
    } else {
        shared.shows("echo gor^undu\r", "gorundu").await;
        page.until_shown(1, "gorundu").await;
    }
    page.say(&json!({"type": "attach", "id": 3, "view": 3, "session_id": OTHER}));
    page.until("error").await;
    let renamed = |state: &mut StateBody| state.sessions[1].name = "arayuz".into();
    renamed(&mut shared.service.state.lock().unwrap());
    page.until("state").await;
    shared.home.access.keep_shares(|_| false);
    page.end().await;
    for said in ["frontend", "arayuz", "gorundu", "ended_by_owner"] {
        assert!(page.heard.contains(said), "{said}");
    }
    assert!(!page.heard.contains("gizli"), "{}", page.heard);
    // `remote-3` AC-6: nor that there is something it does not get.
    for field in [
        "started_by",
        "home",
        "background",
        "waits_for",
        "icon",
        ICON,
    ] {
        assert!(!page.heard.contains(field), "{field}: {}", page.heard);
    }
}

/// AC-7: nor by a program that tells the terminal what it does not draw, as shells with their
/// title and their folder do.
#[tokio::test]
async fn ac_7_what_a_program_does_not_draw_stays_here() {
    let shared = shared(VIEW);
    let mut all = shared.process().subscribe();
    let (mut page, _) = shared.watches().await;
    let texts = ["]0;", "]7;", "]9;9;", "]52;c;", "]8;;file:///"];
    // What is typed is on the screen as well, so it is written in another way there.
    let line = if cfg!(windows) {
        let strings = texts.map(|text| format!("$E{text}gi^zli$E\\"));
        format!("prompt {}cizi^ldi$G\r", strings.concat())
    } else {
        let strings = texts.map(|text| format!("\\033{text}%s\\033\\\\"));
        let words = ["gi^zli"; 5].join(" ");
        format!("printf '{}cizi%s\\n' {words} ldi\r", strings.concat())
    };
    shared.shows(&line, "cizildi").await;
    page.until_shown(1, "cizildi").await;
    let mut raw = Vec::new();
    while let Ok(bytes) = all.try_recv() {
        raw.extend_from_slice(&bytes);
    }
    let raw = String::from_utf8_lossy(&raw);
    assert!(raw.contains("gizli"), "the program said it here: {raw:?}");

    // The first picture for somebody who comes later has none of it either.
    page.say(&json!({"type": "attach", "id": 3, "view": 3, "session_id": SESSION}));
    page.until_shown(3, "cizildi").await;
    assert!(!page.heard.contains("gizli"), "{:?}", page.heard);
    assert!(!page.heard.contains("\u{1b}]"), "{:?}", page.heard);

    // The owner's own browser goes on getting all of it.
    shared.home.access.set_on(true).unwrap();
    pairs_own(&shared.home);
    let mut own = join(&shared.home, &shared.service, known()).connect().await;
    own.say(&json!({"type": "attach", "id": 2, "view": 1, "session_id": SESSION}));
    own.until_shown(1, "cizildi").await;
    shared.shows(&line.replace("ldi", "yor"), "ciziyor").await;
    own.until_shown(1, "ciziyor").await;
    assert!(own.heard.contains("\u{1b}]"), "{:?}", own.heard);
}

/// Whoever types into a program that reads nothing holds up nobody but themselves: neither the
/// owner's own browser nor, the other way round, a teammate.
#[cfg(feature = "share-to-type")]
#[tokio::test]
async fn threads_that_type_for_a_teammate_are_counted_apart() {
    let most = RemoteLimits::default().max_views * RemoteLimits::default().max_streams;
    for shared_wait in [true, false] {
        let shared = shared(BOTH);
        let access = &shared.home.access;
        access.set_on(true).unwrap();
        pairs_own(&shared.home);
        let _waiting: Vec<_> = (0..most).map(|_| access.typist(shared_wait)).collect();
        let mut theirs = shared.pairs().await;
        let mut own = join(&shared.home, &shared.service, known()).connect().await;
        for (page, waits) in [(&mut theirs, shared_wait), (&mut own, !shared_wait)] {
            page.say(&json!({"type": "attach", "id": 2, "view": 1, "session_id": SESSION}));
            let answer = page.until(if waits { "error" } else { "attached" }).await;
            assert_eq!(answer["id"], 2);
            assert!(!waits || answer["code"] == "limit_exceeded");
        }
    }
}

/// R-5: its name and its agent as they are now; that something else changed is not told.
#[tokio::test(start_paused = true)]
async fn ac_7_the_state_follows_the_shared_terminal_and_no_other() {
    let shared = shared_by(Arc::new(Service::default()), VIEW, 3600);
    let mut page = shared.pairs().await;
    let state = || shared.service.state.lock().unwrap();
    state().sessions[0].name = "gizli-yeni".into();
    state().workspaces.clear();
    tokio::time::sleep(LOOK * 3).await;
    assert!(page.rx.is_empty(), "nothing about it changed");
    state().sessions[1].name = "arayuz".into();
    state().sessions[1].agent = None;
    let mut now = the_terminal();
    now["sessions"][0]["name"] = json!("arayuz");
    now["sessions"][0]["agent"] = Value::Null;
    assert_eq!(page.next().await, now);
    state().sessions.remove(1);
    assert_eq!(page.next().await["sessions"], json!([]));
}

/// AC-5: taken back while something comes, while the teammate types where this build opens that,
/// and while nothing gets through.
#[tokio::test]
async fn ac_5_taking_it_back_closes_the_stream_and_stops_the_keys() {
    for stuck in [false, true] {
        let shared = shared(BOTH);
        let (mut page, _) = shared.watches().await;
        match TYPES {
            true => page.typed(1, b"echo on^ce\r"),
            false => shared.shows("echo on^ce\r", "once").await,
        }
        page.until_shown(1, "once").await;
        if stuck {
            page.stuck.store(true, Ordering::SeqCst);
            shared.shows("echo do^lu\r", "dolu").await;
        }
        let start = std::time::Instant::now();
        shared.home.access.keep_shares(|_| false);
        if TYPES {
            page.typed(1, b"echo son^ra\r");
        }
        let (said, code) = rest(&mut page).await;
        assert!(start.elapsed() < Duration::from_secs(2), "at once");
        assert_eq!(code, Some(CloseCode::EndedByOwner));
        assert!(stuck || said.contains("ended_by_owner"), "{said}");
        assert!(!shared.settles().await.contains("sonra"));
    }
}

/// AC-5, AC-6: on a stream where nothing happens.
#[tokio::test]
async fn ac_5_ac_6_the_end_of_the_time_and_the_last_window_close_a_quiet_stream() {
    let shared = shared_by(terminal().0, BOTH, 3);
    let (mut page, _) = shared.watches().await;
    let (said, code) = rest(&mut page).await;
    assert_eq!(code, Some(CloseCode::EndedByOwner));
    assert!(said.contains("ended_by_owner"), "{said}");

    let mut shared = self::shared(BOTH);
    let (mut page, _) = shared.watches().await;
    drop(shared.window.take());
    let _later = shared.home.windows.open();
    if TYPES {
        page.typed(1, b"echo son^ra\r");
    }
    let (said, code) = rest(&mut page).await;
    assert_eq!(code, Some(CloseCode::NoSign));
    assert!(said.contains("no_sign"), "{said}");
    assert!(!shared.settles().await.contains("sonra"));
}

/// WR-SEC-04: every piece of output is asked about, not only the connection; and so is every
/// request for one.
#[tokio::test]
async fn ac_5_no_output_leaves_once_nothing_is_shared() {
    for asks in [false, true] {
        let shared = shared(VIEW);
        let (mut page, _) = shared.watches().await;
        // The shell is awake: what comes next comes before the stream looks by itself.
        shared.shows("echo ha^zir\r", "hazir").await;
        page.until_shown(1, "hazir").await;
        shared.home.loses_shares();
        if asks {
            page.say(&json!({"type": "attach", "id": 3, "view": 3, "session_id": SESSION}));
        } else {
            shared.shows("echo son^ra\r", "sonra").await;
        }
        let (said, code) = rest(&mut page).await;
        assert_eq!(code, Some(CloseCode::EndedByOwner));
        // Nor is it told that there is no such terminal: the sharing is over.
        for wrong in ["sonra", "attached", "not_found"] {
            assert!(!said.contains(wrong), "{said}");
        }
    }
}

/// AC-6: at once, not when the stream looks again.
#[tokio::test(start_paused = true)]
async fn ac_6_a_quiet_stream_closes_in_the_same_moment() {
    let mut shared = shared_by(Arc::new(Service::default()), VIEW, 3600);
    let mut page = shared.pairs().await;
    tokio::time::sleep(LOOK / 10).await;
    let start = Instant::now();
    drop(shared.window.take());
    assert_eq!(rest(&mut page).await.1, Some(CloseCode::NoSign));
    assert!(start.elapsed() < LOOK / 10, "{:?}", start.elapsed());
}

/// `conversation-9` AC-2: messages are the owner's. A teammate's browser never hears that there is
/// such a thing, also while the owner's own phone may read them.
#[tokio::test]
async fn ac_2_a_teammates_browser_hears_of_no_messages() {
    let shared = shared(BOTH);
    let access = &shared.home.access;
    access.set_on(true).unwrap();
    pairs_own(&shared.home);
    let phone = access.browsers()[0].id.clone();
    assert!(access.allow(Switch::Messages, &phone).unwrap());
    let mut page = shared.pairs().await;
    tokio::time::sleep(LOOK * 2).await;
    page.say(&json!({"type": "talk_open", "id": 2}));
    let (said, code) = page.end().await;
    let bye = json!({"type": "bye", "reason": "invalid"});
    assert_eq!((said, code), (vec![bye], Some(CloseCode::Invalid)));
    for word in ["messages", "features", "talk"] {
        assert!(!page.heard.contains(word), "{word}: {}", page.heard);
    }
    let calls = shared.service.calls();
    assert!(
        !calls.iter().any(|c| c.starts_with("messages")),
        "{calls:?}"
    );
}

/// `conversation-6` AC-2: questions are the owner's. Not even that there are any is told, also in
/// a build in which the owner's own browser gets them.
#[tokio::test]
async fn ac_2_a_teammates_browser_gets_no_questions() {
    let shared = shared(BOTH);
    let asked = super::questions::asked_service()
        .questions
        .lock()
        .unwrap()
        .clone();
    *shared.service.questions.lock().unwrap() = asked;
    let mut page = shared.pairs().await;
    // Long enough for everything to be looked at anew.
    tokio::time::sleep(LOOK * 2).await;
    page.say(&json!({"type": "open", "id": 2, "request_id": "req_1"}));
    let (said, code) = page.end().await;
    let bye = json!({"type": "bye", "reason": "invalid"});
    assert_eq!((said, code), (vec![bye], Some(CloseCode::Invalid)));
    for word in ["questions", "gizli"] {
        assert!(!page.heard.contains(word), "{word}: {}", page.heard);
    }
    let calls = shared.service.calls();
    assert!(
        !calls.iter().any(|c| c.starts_with("questions")),
        "{calls:?}"
    );
}
