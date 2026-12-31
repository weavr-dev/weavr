//! What Weavr makes of whole screens recorded from the tools (`adapter-5` AC-1–AC-3,
//! `adapter-6` AC-2–AC-4): Claude Code 2.1.357, OpenCode 2.0.32, Antigravity 1.6.3, Qwen Code
//! 0.29.4, Gemini CLI 0.74.1, Copilot CLI 1.0.129, Cline 3.0.77, Codex 0.180.0, Pi 1.12.0, Goose
//! 1.64.0, Kimi Code 2.12.0 and the login of Cursor 2026.12.29, with invented projects and, for
//! most of them, an invented model. Each is a file under `screens/<tool>/`, as the terminal
//! had it; the settings, the transcript and Qwen Code's banner are shortened.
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
        ("antigravity", "setup"),
        ("qwen", "trust"),
        ("qwen", "command"),
        ("qwen", "edit"),
        ("qwen", "question"),
        ("qwen", "question-narrow"),
        ("qwen", "subagent-asks"),
        ("gemini", "command"),
        ("gemini", "question"),
        ("gemini", "question-narrow"),
        ("copilot", "trust"),
        ("copilot", "command"),
        ("copilot", "question"),
        ("cline", "trust"),
        ("cline", "command"),
        ("cline", "question"),
        ("pi", "trust"),
        ("pi", "trust-narrow"),
        ("goose", "command"),
        ("goose", "command-narrow"),
        ("goose", "command-signs"),
        ("kimi", "trust"),
        ("kimi", "trust-narrow"),
        ("kimi", "command"),
        ("kimi", "command-narrow"),
        ("cursor", "login"),
        ("cursor", "login-narrow"),
        ("cursor", "signing-in"),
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
        ("claude-code", "command-details"),
        ("qwen", "model-menu"),
        ("codex", "subagent-view"),
    ];
    let unknown = wrong(None, &opened);
    assert!(unknown.is_empty(), "{unknown:#?}");
    // Its first idle screen is no finished turn.
    let starting = wrong(None, &[("qwen", "starts")]);
    assert!(starting.is_empty(), "{starting:#?}");
    // This one says it itself.
    let working = wrong(Some(Stage::Working), &[("claude-code", "transcript")]);
    assert!(working.is_empty(), "{working:#?}");
}

/// `adapter-15` AC-9: Goose shows no sign while it writes its answer. That it is over is only told
/// by its input row, so without that nothing is said.
#[test]
fn an_agent_without_its_input_row_is_not_called_idle() {
    let unknown = wrong(None, &[("goose", "answers")]);
    assert!(unknown.is_empty(), "{unknown:#?}");
}

/// Only behind such a view is the agent's own record asked (AC-7).
#[test]
fn a_question_and_another_agents_screen_are_no_view_that_hides_the_turn() {
    let templates = Templates::load(None);
    let claude = templates.by_id("claude-code").unwrap();
    let hides = |name: &str| claude.tells_nothing(&screen("claude-code", name));
    for view in [
        "settings-menu",
        "model-menu",
        "rewind-menu",
        "command-details",
    ] {
        assert!(hides(view), "{view}");
    }
    for told in [
        "question",
        "plan",
        "command",
        "trust",
        "subagent-asks",
        "transcript",
        "finished",
        "subagent-viewed-plain-signs",
    ] {
        assert!(!hides(told), "{told}");
    }
    assert!(!claude.tells_nothing(""), "nothing is drawn yet");
    assert!(!claude.tells_nothing(" \n\n"));
}

#[test]
fn ac_3_an_agent_that_finished_is_idle_and_what_it_started_is_known() {
    let done = [
        ("claude-code", "finished"),
        ("claude-code", "subagent-works"),
        ("claude-code", "agent-in-a-shell"),
        ("claude-code", "subagents-plain-signs"),
        ("opencode", "finished"),
        ("antigravity", "plan-written"),
        ("qwen", "finished"),
        ("qwen", "subagent-works"),
        ("gemini", "finished"),
        ("copilot", "finished"),
        ("copilot", "subagent-works"),
        ("cline", "finished"),
        ("codex", "finished"),
        ("codex", "interrupted"),
        ("codex", "subagent"),
        ("codex", "background"),
        ("codex", "background-narrow"),
        ("codex", "background-ended"),
        ("pi", "finished"),
        ("pi", "finished-narrow"),
        ("pi", "stopped"),
        ("pi", "typed"),
        ("goose", "finished"),
        ("goose", "finished-narrow"),
        ("goose", "stopped"),
        ("goose", "typed"),
        ("kimi", "finished"),
        ("kimi", "finished-narrow"),
    ];
    let wrong = wrong(Some(Stage::Idle), &done);
    assert!(wrong.is_empty(), "{wrong:#?}");
    let templates = Templates::load(None);
    let claude = templates.by_id("claude-code").unwrap();
    let started = |name: &str| claude.background(&screen("claude-code", name)).unwrap();
    let named = |kind, name: Option<&str>| Child::new(kind, name.map(str::to_owned));
    assert_eq!(started("finished").children, []);
    assert_eq!(
        started("subagent-works").children,
        [named(Kind::Subagent, Some("Run sleep 8 and mkdir demo2"))]
    );
    // Where the terminal does not say what it can draw, it takes other signs.
    assert_eq!(
        started("subagents-plain-signs").children,
        ["Check the first part", "Check the second part"].map(|n| named(Kind::Subagent, Some(n)))
    );
    let viewed = screen("claude-code", "subagent-viewed-plain-signs");
    assert_eq!(claude.background(&viewed), None, "it is another agent's");
    assert_eq!(
        started("agent-in-a-shell").children,
        [named(Kind::Shell, None)],
        "`claude -p` in a shell of its own"
    );
    let shown = |tool: &str, name: &str| {
        let template = templates.by_id(tool).unwrap();
        template.background(&screen(tool, name)).unwrap().children
    };
    assert_eq!(shown("qwen", "finished"), []);
    assert_eq!(
        shown("qwen", "subagent-works"),
        [named(Kind::Subagent, Some("Look at the port"))]
    );
    assert_eq!(shown("copilot", "finished"), []);
    // It does not say how many, nor what they are called.
    assert_eq!(
        shown("copilot", "subagent-works"),
        [named(Kind::Subagent, None)]
    );
}

#[test]
fn an_agent_in_the_middle_of_its_turn_works() {
    let busy = [
        ("qwen", "works"),
        ("qwen", "works-narrow"),
        ("gemini", "works"),
        ("gemini", "works-narrow"),
        ("gemini", "tool-works"),
        ("copilot", "works"),
        ("cline", "works"),
        ("codex", "background-working"),
        ("pi", "works"),
        ("pi", "works-narrow"),
        ("pi", "answers-narrow"),
        ("pi", "tool-works"),
        ("goose", "works"),
        ("goose", "works-narrow"),
        ("goose", "works-signs"),
        ("goose", "tool-works"),
        ("kimi", "works"),
        ("kimi", "works-narrow"),
        ("kimi", "answers"),
        ("kimi", "answers-narrow"),
    ];
    let wrong = wrong(Some(Stage::Working), &busy);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// `adapter-14`: Codex counts its commands above the input row and tells of its subagents where
/// they began and ended.
#[test]
fn codexs_work_in_the_background_is_read_above_its_input_row() {
    let templates = Templates::load(None);
    let codex = templates.by_id("codex").unwrap();
    let shown = |text: &str| codex.background(text).map(|b| b.children);
    let on = |name: &str| shown(&screen("codex", name));
    let subagent = |name: &str| Child::new(Kind::Subagent, Some(name.into()));
    let shell = || Child::new(Kind::Shell, None);
    assert_eq!(on("subagent"), Some(vec![subagent("one")]));
    let both = Some(vec![subagent("timer"), shell()]);
    assert_eq!(on("background"), both);
    assert_eq!(on("background-working"), both);
    let three = vec![subagent("one"), shell(), shell()];
    assert_eq!(on("background-narrow"), Some(three.clone()), "one of two");
    let interrupted = [three, vec![shell()]].concat();
    assert_eq!(on("interrupted"), Some(interrupted));
    for none in ["finished", "background-ended"] {
        assert_eq!(on(none), Some(vec![]), "{none}");
    }
    // A menu in its place, and another agent's work.
    assert_eq!(on("new-menu"), None);
    assert_eq!(on("subagent-view"), None);
    // Cut in a narrow window, and words of an answer.
    let full = screen("codex", "background-narrow");
    let row = "  2 background terminals running · /ps to vi";
    for cut in ["  2 background terminals runn", "  2 backgro"] {
        assert_eq!(
            shown(&full.replace(row, cut)),
            on("background-narrow"),
            "{cut}"
        );
    }
    let answer = "• 2 background terminals running, I think\n  Worked for 3s • 12:55";
    assert_eq!(shown(&full.replace(row, answer)), on("subagent"));
    let last = "  2 background terminals running late";
    assert_eq!(shown(&full.replace(row, last)), on("subagent"));
    let words = "• Started `npm run dev`";
    assert_eq!(shown(&full.replace(row, words)), on("subagent"));
}
