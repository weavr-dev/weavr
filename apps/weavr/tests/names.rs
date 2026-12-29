//! Which name of a teammate the commands show and send (`conversation-10` N-14): the relay finds
//! people by what it calls them, and nobody shares with a name that they were not shown. A part of
//! this program plays the service.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use support::played::{Asked, answer, play, run, with_account};
use support::{TestHome, text};

/// A service whose team has deniz, with what `now` says of the name beside it.
fn service(now: Value) -> (Arc<TestHome>, Asked) {
    let home = Arc::new(TestHome::new());
    with_account(&home);
    let mut deniz = json!({"account_id": "acc_2", "login": "deniz", "role": "member"});
    let now = now.as_object().unwrap().clone();
    deniz.as_object_mut().unwrap().extend(now);
    let asked = play(&home, move |request| {
        match request["type"].as_str().unwrap() {
            "TeamFind" => {
                let mut found =
                    json!({"type": "TeamFound", "team": {"id": "team_1", "name": "Site"}});
                if !request["member"].is_null() {
                    found["member"] = deniz.clone();
                }
                vec![found]
            }
            "TeamMembers" => vec![json!({"type": "Json", "value": [deniz]})],
            "Grant" if request["grantee"] == "gone" => {
                vec![json!({"type": "Error", "code": "login_changed"})]
            }
            "Grant" => vec![json!({"type": "Json", "value": {
                "id": "grt_1", "grantee": request["grantee"], "expires_at": "2027-01-01T10:15:00Z",
            }})],
            "TeamRemove" => vec![json!({"type": "Saved"})],
            _ => answer(request).into_iter().collect(),
        }
    });
    (home, asked)
}

fn asked_for(asked: &Asked, what: &str) -> Option<Value> {
    let asked = asked.lock().unwrap();
    asked.iter().find(|r| r["type"] == what).cloned()
}

#[tokio::test(flavor = "multi_thread")]
async fn n_14_nothing_is_shared_with_a_name_that_nobody_was_shown() {
    let (home, asked) = service(json!({"called": "deniz-k"}));
    let out = run(&home, &["grant", "@deniz", "api", "--ask", "--yes"]).await;
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains("weavr grant @deniz-k"), "{said}");
    assert_eq!(asked_for(&asked, "Grant"), None);

    // Whoever writes the name has read it.
    let out = run(&home, &["grant", "@Deniz-K", "api", "--ask", "--yes"]).await;
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let said = text(&out.stdout);
    assert!(said.contains("@deniz, now called @deniz-k"), "{said}");
    let grant = asked_for(&asked, "Grant").unwrap();
    assert_eq!(grant["grantee"], "deniz-k");
}

#[tokio::test(flavor = "multi_thread")]
async fn n_14_with_the_name_of_somebody_else_nothing_is_shared() {
    let (home, asked) = service(json!({"called_is_another": true}));
    let out = run(&home, &["grant", "@deniz", "api", "--ask", "--yes"]).await;
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{said}");
    assert!(said.contains("the name of somebody else"), "{said}");
    assert_eq!(asked_for(&asked, "Grant"), None);
}

/// As before, and what the service refuses has its words.
#[tokio::test(flavor = "multi_thread")]
async fn n_14_with_one_name_nothing_changes() {
    let (home, asked) = service(json!({}));
    let out = run(&home, &["grant", "@Deniz", "api", "--ask", "--yes"]).await;
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let grant = asked_for(&asked, "Grant").unwrap();
    assert_eq!(grant["grantee"], "Deniz");
    let out = run(&home, &["grant", "@gone", "api", "--ask", "--yes"]).await;
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{said}");
    assert!(said.contains("whom you mean"), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn n_14_the_members_and_whoever_is_removed_have_both_names() {
    let (home, asked) = service(json!({"called": "deniz-k"}));
    let both = "@deniz, now called @deniz-k";
    let out = run(&home, &["team", "members"]).await;
    let said = text(&out.stdout);
    assert!(said.contains(&format!("{both}\t")), "{said}");
    let out = run(&home, &["team", "remove", "@deniz", "--yes"]).await;
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let said = text(&out.stdout);
    assert!(said.contains(both), "{said}");
    let removed = asked_for(&asked, "TeamRemove").unwrap();
    assert_eq!(removed["member"], "acc_2");
}
