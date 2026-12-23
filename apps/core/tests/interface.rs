//! The interface of `weavr` on a real pseudo terminal, where it needs a relay (Windows).
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/screen.rs"]
mod screen;
mod support;

use std::time::Duration;

use screen::*;
use support::*;
use weavr_session::PtyProcess;

/// The whole team flow of the interface against the real relay, for two people.
#[tokio::test(flavor = "multi_thread")]
async fn two_people_meet_in_a_team_through_the_interface() {
    let Some(server) = test_relay().await else {
        return;
    };
    let steps = tokio::task::spawn_blocking(move || {
        let open = |account: &str| {
            let home = TestHome::new();
            login(&home, &server, account);
            let work = home.path().join("is");
            std::fs::create_dir_all(&work).unwrap();
            let credential = home.path().join("credential.test").display().to_string();
            let env = [("WEAVR_CREDENTIAL_FILE", credential.as_str())];
            let view = run_in_terminal(&home, &work, &[], &env);
            assert!(wait_until(Duration::from_secs(20), || {
                view.screen_text().contains("1 running")
            }));
            view.write_input(b"\x02t").unwrap();
            (home, view)
        };
        let shows = |view: &PtyProcess, text: &str| {
            assert!(
                wait_until(Duration::from_secs(20), || view
                    .screen_text()
                    .contains(text)),
                "no {text:?} in:\n{}",
                view.screen_text()
            );
        };
        let (_elif_home, elif) = open("elif");
        shows(&elif, "not in a team yet");
        click_text(&elif, "Create a team");
        shows(&elif, "Team name");
        elif.write_input("Ödeme ekibi\r".as_bytes()).unwrap();
        shows(&elif, "Ödeme ekibi · members: 1");
        click_text(&elif, "Make a link anyone can use once");
        shows(&elif, "/join/wvi_");
        let screen = elif.screen_text();
        let row = rows(&screen)
            .into_iter()
            .find(|r| r.contains("/join/wvi_"))
            .unwrap();
        let link = row[row.find("http").unwrap()..]
            .split([' ', '│'])
            .next()
            .unwrap()
            .to_owned();

        let (_deniz_home, deniz) = open("deniz");
        shows(&deniz, "not in a team yet");
        click_text(&deniz, "Join with an invite");
        shows(&deniz, "Join a team");
        deniz.write_input(format!("{link}\r").as_bytes()).unwrap();
        shows(&deniz, "You joined Ödeme ekibi");
        shows(&deniz, "members: 2");
        shows(&deniz, "@elif · owner");
        assert!(
            !deniz.screen_text().contains("Invite a teammate"),
            "a member cannot invite"
        );
        // A second team becomes the active one; switching goes back.
        click_text(&deniz, "Create a team");
        shows(&deniz, "Team name");
        deniz.write_input(b"Deneme\r").unwrap();
        shows(&deniz, "Deneme · members: 1");
        click_text(&deniz, "Switch to Ödeme ekibi");
        shows(&deniz, "Ödeme ekibi · members: 2");

        // A named invite, and a relay's refusal said in words.
        click_text_when(&elif, "Refresh");
        shows(&elif, "@deniz · member");
        click_text(&elif, "Join with an invite");
        shows(&elif, "Join a team");
        elif.write_input(b"wvi_yok\r").unwrap();
        shows(&elif, "invite");
        for view in [&elif, &deniz] {
            view.write_input(b"\x1b").unwrap();
            std::thread::sleep(Duration::from_millis(300));
            view.write_input(b"\x02d").unwrap();
            assert!(view.wait_exit(Duration::from_secs(10)).is_some());
        }
    });
    steps.await.unwrap();
}
