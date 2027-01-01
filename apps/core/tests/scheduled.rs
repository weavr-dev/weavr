//! `session-20`: an invented agent starts at the set time, with its task.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::{Duration, Instant};

use support::*;
use weavr_client::{JobCame, JobView, Request, Response, StatePaths};

async fn jobs(home: &TestHome, request: Request) -> Vec<JobView> {
    let paths = StatePaths::at(home.path());
    let mut conn = weavr_client::connect(&paths).await.unwrap();
    match conn.call(request).await.unwrap() {
        Response::Jobs { jobs } => jobs,
        other => panic!("{other:?}"),
    }
}

/// AC-3, AC-5.
#[tokio::test(flavor = "multi_thread")]
async fn it_starts_at_its_time_and_again_when_the_one_before_rests() {
    let home = TestHome::new();
    std::fs::copy(fake_provider(), home.path().join("claude.exe")).unwrap();
    let start = || {
        let mut service = home.command(&["sessions"]);
        let system = std::env::var("SystemRoot").unwrap();
        let path = format!("{};{system}\\System32;{system}", home.path().display());
        service.env("PATH", path);
        assert!(service.output().unwrap().status.success());
    };
    start();
    let job = JobView {
        name: "sabah özeti".into(),
        tool: "claude-code".into(),
        task: "uzun iş [stages]".into(),
        cwd: home.path().into(),
        days: (1..=7).collect(),
        minute: 0,
        on: true,
        ..JobView::default()
    };
    let set = jobs(&home, Request::JobSet { job }).await.remove(0);
    let next = set.next_ms.unwrap();
    assert!(next > weavr_client::now_ms() && set.runs.is_empty());
    ok(&home, &["daemon", "stop", "--yes"]);

    // Its time comes now: nobody waits for midnight here.
    let file = home.path().join("jobs.json");
    let text = std::fs::read_to_string(&file).unwrap();
    let soon = (weavr_client::now_ms() + 1_000).to_string();
    std::fs::write(&file, text.replace(&next.to_string(), &soon)).unwrap();
    start();
    let ends = Instant::now() + Duration::from_secs(40);
    let job = loop {
        let job = jobs(&home, Request::Jobs).await.remove(0);
        if !job.runs.is_empty() {
            break job;
        }
        assert!(Instant::now() < ends, "it did not start");
        tokio::time::sleep(Duration::from_millis(300)).await;
    };
    let JobCame::Started { session_id } = &job.runs[0].came else {
        panic!("{:?}", job.runs);
    };
    assert_eq!(job.next_ms, Some(next), "the next one is at midnight again");
    let sessions = home.sessions_json();
    let one = sessions.iter().find(|s| s["id"] == session_id.as_str());
    assert_eq!(one.unwrap()["alias"], "sabah-özeti");
    let id = job.id.clone();
    let job = jobs(&home, Request::JobRun { id }).await.remove(0);
    assert_eq!(job.runs[0].came, JobCame::StillRan);
    // Once it is done it only rests in its terminal, which stays.
    let ends = Instant::now() + Duration::from_secs(50);
    let job = loop {
        let id = job.id.clone();
        let job = jobs(&home, Request::JobRun { id }).await.remove(0);
        if job.runs[0].came != JobCame::StillRan {
            break job;
        }
        assert!(
            Instant::now() < ends,
            "a resting agent holds back the next one"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    let JobCame::Started { session_id: second } = &job.runs[0].came else {
        panic!("{:?}", job.runs);
    };
    let sessions = home.sessions_json();
    for id in [session_id.as_str(), second] {
        let one = sessions.iter().find(|s| s["id"] == id).unwrap();
        assert_eq!(one["state"], "running");
    }
    assert_eq!(jobs(&home, Request::JobDelete { id: job.id }).await, []);
    ok(&home, &["daemon", "stop", "--yes"]);
}
