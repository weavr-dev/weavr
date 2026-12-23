//! What Weavr makes of whole screens recorded from the tools (`adapter-5` AC-1–AC-3): Claude
//! Code 2.1.357, OpenCode 2.0.32 and Antigravity 1.6.3, with invented projects. Each is a file
//! under `screens/<tool>/`, as the terminal had it; the settings and the transcript are shortened.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use weavr_adapter::{Stage, Templates};
use weavr_types::{Child, Kind};

fn screen(tool: &str, name: &str) -> String {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/screens");
    let text = std::fs::read_to_string(folder.join(tool).join(format!("{name}.txt")));
    text.unwrap_or_else(|e| panic!("{tool}/{name}: {e}"))
}

/// The recorded screens whose stage is not `wanted`, with the one they got.
fn wrong(wanted: Option<Stage>, screens: &[(&str, &str)]) -> Vec<String> {
    let templates = Templates::load(None);
    let looked = screens.iter().filter_map(|(tool, name)| {
        let template = templates.by_id(tool).unwrap();
        let stage = template.stage(&screen(tool, name));
        (stage != wanted).then(|| format!("{tool}/{name}: {stage:?}"))
    });
    looked.collect()
}

#[test]
fn ac_1_an_agent_that_asks_its_owner_waits() {
    let asking = [
        ("claude-code", "trust"),
        ("claude-code", "command"),
        ("claude-code", "edit"),
        ("claude-code", "plan"),
        ("claude-code", "plan-narrow"),
        ("claude-code", "question"),
        ("claude-code", "question-narrow"),
        ("claude-code", "question-several"),
        ("claude-code", "question-own-answer"),
        ("claude-code", "question-review"),
        ("claude-code", "subagent-asks"),
        ("opencode", "command"),
        ("opencode", "question"),
        ("opencode", "question-narrow"),
        ("opencode", "question-own-answer"),
        ("opencode", "question-submit"),
        ("opencode", "subagent-asks"),
        ("antigravity", "question"),
        ("antigravity", "question-narrow"),
    ];
    let wrong = wrong(Some(Stage::Waiting), &asking);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A turn may go on behind them, so they never mean that it is over.
#[test]
fn ac_2_a_view_its_owner_opened_does_not_tell_the_stage() {
    let opened = [
        ("claude-code", "settings-menu"),
        ("claude-code", "model-menu"),
        ("claude-code", "rewind-menu"),
    ];
    let unknown = wrong(None, &opened);
    assert!(unknown.is_empty(), "{unknown:#?}");
    // This one says it itself.
    let working = wrong(Some(Stage::Working), &[("claude-code", "transcript")]);
    assert!(working.is_empty(), "{working:#?}");
}

#[test]
fn ac_3_an_agent_that_finished_is_idle_and_what_it_started_is_known() {
    let done = [
        ("claude-code", "finished"),
        ("claude-code", "subagent-works"),
        ("claude-code", "agent-in-a-shell"),
        ("opencode", "finished"),
        ("antigravity", "plan-written"),
    ];
    let wrong = wrong(Some(Stage::Idle), &done);
    assert!(wrong.is_empty(), "{wrong:#?}");
    let templates = Templates::load(None);
    let claude = templates.by_id("claude-code").unwrap();
    let started = |name: &str| claude.background(&screen("claude-code", name)).unwrap();
    let named = |kind, name: Option<&str>| Child {
        kind,
        name: name.map(str::to_owned),
    };
    assert_eq!(started("finished").children, []);
    assert_eq!(
        started("subagent-works").children,
        [named(Kind::Subagent, Some("Run sleep 8 and mkdir demo2"))]
    );
    assert_eq!(
        started("agent-in-a-shell").children,
        [named(Kind::Shell, None)],
        "`claude -p` in a shell of its own"
    );
}
