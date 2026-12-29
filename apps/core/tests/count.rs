//! `count-1` against a server on this computer that keeps every byte it gets. The service finds a
//! `count.json` as an earlier one left it: a yes over the pipe needs a person at the keyboard.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/login_relay.rs"]
mod login_relay;
mod support;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use support::*;
use weavr_client::{self as ipc, CountView, Request, Response, StatePaths};

/// What came in, one text for each connection, and where to send to.
struct Server {
    base: String,
    got: Arc<Mutex<Vec<String>>>,
}

/// `answer`: what every connection hears; `None`: nothing at all, and it stays open.
fn server(answer: Option<&'static str>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let got = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&got);
    std::thread::spawn(move || {
        let mut open = Vec::new();
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let wait = Duration::from_millis(500);
            stream.set_read_timeout(Some(wait)).unwrap();
            let (mut all, mut part) = (Vec::new(), [0; 4096]);
            // Until nothing more comes: a second request on this connection would be seen.
            let mut answered = false;
            while let Ok(read) = stream.read(&mut part) {
                if read == 0 {
                    break;
                }
                all.extend_from_slice(&part[..read]);
                if all.ends_with(b"}")
                    && !answered
                    && let Some(answer) = answer
                {
                    stream.write_all(answer.as_bytes()).unwrap();
                    answered = true;
                }
            }
            kept.lock().unwrap().push(text(&all));
            open.push(stream);
        }
    });
    Server { base, got }
}

const COUNTED: &str = "HTTP/1.1 204 No Content\r\n\r\n";

/// Starts the service of `home`: other tests have the count turned off.
fn start_counting(home: &TestHome) {
    let mut command = home.command(&["sessions"]);
    let out = command.env_remove("WEAVR_NO_COUNT").output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
}

impl Server {
    /// Starts the service of `home`, which would send to this server.
    fn start(&self, home: &TestHome, more: &[(&str, &str)]) {
        let mut command = home.command(&["sessions"]);
        command.env("WEAVR_RELEASES_URL", format!("{}/releases", self.base));
        command.env_remove("WEAVR_NO_COUNT");
        let out = command.envs(more.iter().copied()).output().unwrap();
        assert!(out.status.success(), "{}", text(&out.stderr));
    }

    /// Every byte of a request with this message.
    fn request(&self, message: &str) -> String {
        let host = self.base.strip_prefix("http://").unwrap();
        let length = message.len();
        [
            "POST /releases/count HTTP/1.1",
            "accept: */*",
            &format!("host: {host}"),
            &format!("content-length: {length}"),
            "",
            message,
        ]
        .join("\r\n")
    }

    fn got(&self) -> Vec<String> {
        self.got.lock().unwrap().clone()
    }

    fn wait_for_one(&self) -> String {
        let came = wait_until(Duration::from_secs(20), || !self.got().is_empty());
        assert!(came, "nothing came");
        // Long enough for another one that came with it.
        std::thread::sleep(Duration::from_secs(2));
        let got = self.got();
        assert_eq!(got.len(), 1, "{got:?}");
        got[0].clone()
    }
}

fn today() -> i64 {
    ipc::now_ms().div_euclid(24 * 60 * 60 * 1000)
}

/// One message of today; its time has come unless it went.
fn entry(message: Value, sent: bool) -> Value {
    json!({"message": message, "sent": sent, "tries": u8::from(sent), "not_before": 0, "at": 1})
}

fn write_state(home: &TestHome, answer: Value, entries: &[Value]) {
    let state = json!({"answer": answer, "shown": 1, "sent_before": null,
        "day": {"number": today(), "over": false, "entries": entries}});
    std::fs::write(home.path().join("count.json"), state.to_string()).unwrap();
}

fn state(home: &TestHome) -> Value {
    serde_json::from_slice(&std::fs::read(home.path().join("count.json")).unwrap()).unwrap()
}

/// The version of the programs under test.
fn version() -> &'static str {
    ipc::BUILD.split('+').next().unwrap()
}

fn weavr_message() -> Value {
    json!({"of": "weavr", "version": version(), "system": "windows"})
}

fn yes() -> Value {
    json!({"question": 1, "yes": true})
}

async fn count(home: &TestHome, request: Request) -> CountView {
    let mut conn = ipc::connect(&StatePaths::at(home.path())).await.unwrap();
    match conn.call(request).await.unwrap() {
        Response::Count(view) => *view,
        other => panic!("{other:?}"),
    }
}

#[test]
fn ac_4_without_a_yes_no_request_leaves() {
    let server = server(Some(COUNTED));
    let due = [entry(weavr_message(), false)];
    let homes: Vec<_> = [
        // Not asked, asked without an answer, a no, a yes to an earlier question.
        None,
        Some(Value::Null),
        Some(json!({"question": 1, "yes": false})),
        Some(json!({"question": 0, "yes": true})),
    ]
    .into_iter()
    .map(|answer| {
        let home = TestHome::new();
        if let Some(answer) = answer {
            write_state(&home, answer, &due);
        }
        server.start(&home, &[]);
        home
    })
    .collect();
    // A yes on a computer where the variable says no.
    let managed = TestHome::new();
    write_state(&managed, yes(), &due);
    server.start(&managed, &[("WEAVR_NO_COUNT", "1")]);
    std::thread::sleep(Duration::from_secs(5));
    assert_eq!(server.got(), [""; 0]);
    // With a yes the same state sends at once, so the wait was long enough.
    let home = TestHome::new();
    write_state(&home, yes(), &due);
    server.start(&home, &[]);
    server.wait_for_one();
    drop(homes);
}

/// AC-13, AC-15: the bytes are those that are shown, and beside them only what HTTP needs.
#[tokio::test]
async fn ac_13_what_is_sent_is_what_is_shown_and_nothing_more() {
    let app = json!({"of": "app", "version": "1.0.24", "system": "windows"});
    let to_do = json!({"of": "mod", "mod": "weavr-dev/mod-to-do"});
    let all = [weavr_message(), app, to_do];
    for due in 0..all.len() {
        let server = server(Some(COUNTED));
        let home = TestHome::new();
        let entries: Vec<_> = (0..all.len())
            .map(|n| entry(all[n].clone(), n != due))
            .collect();
        write_state(&home, yes(), &entries);
        server.start(&home, &[]);
        let got = server.wait_for_one();
        let shown = count(&home, Request::CountStatus).await;
        assert!(shown.on, "{shown:?}");
        assert_eq!(shown.messages.len(), 3);
        assert!(shown.last_day.is_some());
        assert_eq!(got, server.request(&shown.messages[due]));
        // M-6: the log does not say what went, nor what did not.
        let log = std::fs::read_to_string(home.path().join("daemon.log")).unwrap();
        assert!(
            !log.contains("mod-to-do") && !log.contains("1.0.24"),
            "{log}"
        );
    }
}

/// The link belongs to the account and the count to nobody: not even a relay that gets both is
/// told that they come from one computer.
#[tokio::test(flavor = "multi_thread")]
async fn ac_15_beside_an_open_link_the_bytes_are_the_same_and_name_no_account() {
    let said = Arc::default();
    let relay = login_relay::relay(&said).await;
    let opened = || {
        let links = &said.lock().unwrap().links;
        links.contains(&("synthetic".to_owned(), "opens".to_owned()))
    };
    let with_an_account = || {
        let home = TestHome::new();
        let account = json!({"server": relay, "account_id": "acc_1", "login": "elif",
            "device_id": "dev_1", "device_name": "Masaustu"});
        std::fs::write(home.path().join("account.json"), account.to_string()).unwrap();
        std::fs::write(home.path().join("credential.test"), "synthetic").unwrap();
        write_state(&home, yes(), &[entry(weavr_message(), false)]);
        home
    };
    let server = server(Some(COUNTED));
    let home = with_an_account();
    server.start(&home, &[]);
    let got = server.wait_for_one();
    let shown = count(&home, Request::CountStatus).await;
    assert_eq!(got, server.request(&shown.messages[0]));
    assert!(wait_until(Duration::from_secs(20), opened), "no link");

    let home = with_an_account();
    let mut command = home.command(&["sessions"]);
    command.env("WEAVR_RELEASES_URL", &relay);
    command.env_remove("WEAVR_NO_COUNT");
    assert!(command.output().unwrap().status.success());
    let count = || {
        let rest = said.lock().unwrap().rest.clone();
        rest.into_iter().find(|(_, what)| what == "POST /count")
    };
    assert!(wait_until(Duration::from_secs(20), || count().is_some()));
    assert_eq!(count().unwrap().0, "", "without the credential");
}

/// T-4: whatever was answered, it may have been counted. A forwarding is not followed (M-6).
#[test]
fn ac_12_after_any_answer_there_is_no_second_try() {
    const FAILED: &str = "HTTP/1.1 500 Internal Server Error\r\ncontent-length: 0\r\n\r\n";
    const MOVED: &str =
        "HTTP/1.1 307 Temporary Redirect\r\nlocation: /elsewhere\r\ncontent-length: 0\r\n\r\n";
    for answer in [FAILED, MOVED] {
        let server = server(Some(answer));
        let home = TestHome::new();
        write_state(&home, yes(), &[entry(weavr_message(), false)]);
        server.start(&home, &[]);
        server.wait_for_one();
        let kept = state(&home)["day"]["entries"][0].clone();
        assert_eq!((&kept["sent"], &kept["tries"]), (&json!(true), &json!(1)));
    }
}

#[test]
fn ac_12_without_a_connection_it_is_tried_again_an_hour_later() {
    let home = TestHome::new();
    write_state(&home, yes(), &[entry(weavr_message(), false)]);
    let before = ipc::now_ms();
    // Nothing listens where the tests' homes send to.
    start_counting(&home);
    let kept = || state(&home)["day"]["entries"][0].clone();
    let tried = || kept()["not_before"].as_i64() > Some(0);
    assert!(wait_until(Duration::from_secs(20), tried), "{}", kept());
    let kept = kept();
    assert_eq!((&kept["sent"], &kept["tries"]), (&json!(false), &json!(1)));
    let hour = 60 * 60 * 1000;
    assert!(kept["not_before"].as_i64().unwrap() >= before + hour);
}

#[test]
fn ac_12_a_server_that_never_answers_holds_nothing_up() {
    let server = server(None);
    let home = TestHome::new();
    write_state(&home, yes(), &[entry(weavr_message(), false)]);
    server.start(&home, &[]);
    let began = Instant::now();
    for _ in 0..3 {
        start_counting(&home);
    }
    assert!(began.elapsed() < Duration::from_secs(8), "{began:?}");
    server.wait_for_one();
}
