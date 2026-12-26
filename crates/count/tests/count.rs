//! Acceptance criteria of `count-1` that are rules alone: AC-1, AC-4, AC-8 and AC-11.
#![allow(clippy::unwrap_used)]

use weavr_count::{CountError, Here, Message, Off, QUESTION, State};

const MINUTE: i64 = 60 * 1000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// 2026-12-26, midnight in UTC.
const MIDNIGHT: i64 = 1_798_243_200_000;

/// The shortest and the longest wait: 1 and 60 minutes.
const SHORT: u32 = 0;
const LONG: u32 = (59 * MINUTE) as u32;

const WEAVR: &str = r#"{"format":1,"of":"weavr","version":"1.0.52","system":"windows"}"#;
const APP: &str = r#"{"format":1,"of":"app","version":"1.0.24","system":"windows"}"#;
const TO_DO: &str = r#"{"format":1,"of":"mod","mod":"weavr-dev/mod-to-do"}"#;

fn here() -> Here {
    Here {
        build: "1.0.52+abc1234".into(),
        system: "windows".into(),
        other_folder: false,
        environment: false,
        trial: false,
        updates_off: false,
    }
}

fn after_a_yes() -> State {
    let mut state = State::default();
    state.answer(QUESTION, true).unwrap();
    state
}

fn open_app(state: &mut State, mods: &[&str], now: i64) {
    let mods: Vec<String> = mods.iter().map(|m| (*m).to_owned()).collect();
    state.app_open(&here(), "1.0.24", &mods, now).unwrap();
}

/// As the service does it: every change goes to the file and is read again.
fn restart(state: &State, now: i64) -> State {
    let file = serde_json::to_vec(state).unwrap();
    State::read(Some(&file), now)
}

fn turn(state: &mut State, now: i64, chance: u32) -> Option<String> {
    let message = state.turn(&here(), now, || chance);
    *state = restart(state, now);
    message.map(|m| m.text())
}

/// Asks every minute, and tells when what went.
fn run(state: &mut State, from: i64, to: i64, chance: u32) -> Vec<(i64, String)> {
    let mut gone = Vec::new();
    let mut now = from;
    while now < to {
        gone.extend(turn(state, now, chance).map(|text| ((now - MIDNIGHT) / MINUTE, text)));
        now += MINUTE;
    }
    gone
}

fn texts(messages: &[Message]) -> Vec<String> {
    messages.iter().map(Message::text).collect()
}

#[test]
fn ac_4_without_a_yes_there_is_no_message() {
    let asked = || {
        let mut state = State::default();
        assert!(state.ask(&here()));
        state
    };
    let said_no = || {
        let mut state = after_a_yes();
        state.answer(QUESTION, false).unwrap();
        state
    };
    for (mut state, why) in [
        (State::default(), Off::NotAnswered),
        (asked(), Off::NotAnswered),
        (said_no(), Off::SaidNo),
    ] {
        open_app(&mut state, &["weavr-dev/mod-to-do"], MIDNIGHT);
        assert_eq!(state.off(&here()), Some(why));
        assert_eq!(run(&mut state, MIDNIGHT, MIDNIGHT + 2 * DAY, SHORT), []);
        assert_eq!(state.last_day_ms(), None);
    }
    let mut state = after_a_yes();
    assert_eq!(state.off(&here()), None);
    let gone = run(&mut state, MIDNIGHT, MIDNIGHT + DAY, SHORT);
    assert_eq!(gone, [(1, WEAVR.to_owned())]);
}

#[test]
fn ac_1_the_messages_are_the_three_forms_and_nothing_else() {
    let mut state = after_a_yes();
    let mods = ["weavr-dev/mod-to-do", "Deniz/Shop_board.2"];
    open_app(&mut state, &mods, MIDNIGHT);
    let shown = texts(&state.messages(&here(), MIDNIGHT));
    let of_deniz = r#"{"format":1,"of":"mod","mod":"deniz/shop_board.2"}"#;
    assert_eq!(shown, [WEAVR, APP, of_deniz, TO_DO]);
    let gone = run(&mut state, MIDNIGHT, MIDNIGHT + DAY, 7 * MINUTE as u32);
    let mut gone: Vec<_> = gone.into_iter().map(|(_, text)| text).collect();
    gone.sort();
    let mut expected = shown;
    expected.sort();
    assert_eq!(gone, expected, "what goes is what is shown");
}

/// Written apart from the code that makes messages.
fn is_allowed(text: &str) -> bool {
    let inside = |start: &str, end: &str| text.strip_prefix(start)?.strip_suffix(end);
    let is_version = |v: &str| {
        let numbers: Vec<_> = v.split('.').collect();
        let number = |n: &&str| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit());
        numbers.len() == 3 && numbers.iter().all(number)
    };
    let is_name = |n: &str| {
        let plain = |c: char| matches!(c, 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '/');
        n.chars().all(plain) && n.matches('/').count() == 1
    };
    let is_program = |of: &str| {
        ["windows", "macos", "linux"].iter().any(|system| {
            let start = format!(r#"{{"format":1,"of":"{of}","version":""#);
            inside(&start, &format!(r#"","system":"{system}"}}"#)).is_some_and(is_version)
        })
    };
    let is_mod = inside(r#"{"format":1,"of":"mod","mod":""#, r#""}"#).is_some_and(is_name);
    is_program("weavr") || is_program("app") || is_mod
}

/// Numbers that look like chance and are the same in every run.
fn numbers(mut seed: u32) -> impl FnMut() -> u32 {
    move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed >> 8
    }
}

#[test]
fn ac_1_whatever_comes_in_only_allowed_values_go_out() {
    // Pieces of values that are fine, and of what must never leave (WR-TEST-08).
    let pieces = [
        "1",
        "0",
        "52",
        ".",
        "1.0.52",
        "+",
        "abc1234",
        "/",
        "deniz",
        "Elif",
        "mod-to-do",
        "-",
        "_",
        "MARKED",
        "C:\\",
        "~/shop",
        " ",
        "\"",
        ",",
        "\n",
        "\\u0022",
        "ş",
        "١",
        "..",
        "@",
        "{",
        "}",
        "windows",
        "linux",
        "macos",
        "x86_64",
    ];
    let mut next = numbers(1);
    // A good value, one with something added, or anything at all.
    let mut value = |good: &str| {
        let kind = next() % 3;
        let length = if kind == 0 { 0 } else { next() % 4 + 1 };
        let start = if kind == 2 { "" } else { good };
        let piece = |_| pieces[next() as usize % pieces.len()];
        start.to_owned() + &(0..length).map(piece).collect::<String>()
    };
    let (mut let_in, mut refused) = (0, 0);
    for _ in 0..20_000 {
        let here = Here {
            build: value("1.0.52+abc1234"),
            system: value("linux"),
            ..here()
        };
        let mut state = after_a_yes();
        let (version, name) = (value("1.0.24"), value("deniz/shop"));
        let answer = state.app_open(&here, &version, std::slice::from_ref(&name), MIDNIGHT);
        match answer {
            Ok(()) => let_in += 1,
            Err(e) => {
                refused += 1;
                assert_eq!(e, CountError::Invalid);
                assert!(!format!("{e} {e:?}").contains("MARKED"));
            }
        }
        for text in texts(&state.messages(&here, MIDNIGHT)) {
            assert!(is_allowed(&text), "{text}");
            assert!(!text.contains("MARKED"), "{text}");
        }
    }
    assert!(let_in > 1000 && refused > 1000, "{let_in} {refused}");
}

#[test]
fn ac_1_versions_and_names_at_their_edges() {
    let mut state = State::default();
    let mut takes = |version: &str, name: &str| {
        let mods = [name.to_owned()];
        state.app_open(&here(), version, &mods, MIDNIGHT).is_ok()
    };
    let name = "deniz/shop";
    for version in ["0.0.0", "1.0.52", "4294967295.0.1"] {
        assert!(takes(version, name), "{version}");
    }
    for version in [
        "",
        "1",
        "1.0",
        "1.0.5.2",
        "1..2",
        "1.0.+2",
        "1.0.02",
        " 1.0.2",
        "1.0.2+abc1234",
        "v1.0.2",
        "1.0.4294967296",
        "1.0.٢",
    ] {
        assert!(!takes(version, name), "{version}");
    }
    let long = |owner: usize, repository: usize| {
        format!("{}/{}", "d".repeat(owner), "s".repeat(repository))
    };
    for name in ["d/s", ".github/shop", &long(39, 100)] {
        assert!(takes("1.0.2", name), "{name}");
    }
    for name in [
        "",
        "shop",
        "/shop",
        "deniz/",
        "deniz/shop/board",
        "deniz/..",
        "./shop",
        "deniz /shop",
        "deniz/şop",
        "deniz/shop\n",
        "https://github.com/deniz/shop",
        &long(40, 1),
        &long(1, 101),
    ] {
        assert!(!takes("1.0.2", name), "{name}");
    }
}

#[test]
fn a_report_of_the_app_is_taken_whole_or_not_at_all() {
    let mut state = after_a_yes();
    let mods = |count: usize| -> Vec<String> { (0..count).map(|n| format!("elif/m{n}")).collect() };
    let mut one_bad = mods(2);
    one_bad.push("C:/shop/board".into());
    for refused in [mods(51), one_bad] {
        let answer = state.app_open(&here(), "1.0.24", &refused, MIDNIGHT);
        assert_eq!(answer.unwrap_err().code(), "invalid_request");
        assert_eq!(state, after_a_yes());
    }
    state
        .app_open(&here(), "1.0.24", &mods(50), MIDNIGHT)
        .unwrap();
    assert_eq!(state.messages(&here(), MIDNIGHT).len(), 52);
}

#[test]
fn m_2_and_m_3_a_day_has_what_was_open_on_it_once() {
    let mut state = after_a_yes();
    open_app(&mut state, &["weavr-dev/mod-to-do"], MIDNIGHT);
    // Later the mod is off, another one is on, and the app is newer.
    let other = ["elif/shop-board".to_owned()];
    let report = state.app_open(&here(), "1.0.25", &other, MIDNIGHT + 1);
    report.unwrap();
    let shown = texts(&state.messages(&here(), MIDNIGHT + 1));
    let newer = APP.replace("1.0.24", "1.0.25");
    let of_elif = r#"{"format":1,"of":"mod","mod":"elif/shop-board"}"#;
    assert_eq!(shown, [WEAVR, newer.as_str(), of_elif, TO_DO]);
    let gone = run(&mut state, MIDNIGHT, MIDNIGHT + DAY, 5 * MINUTE as u32);
    assert_eq!(gone.len(), 4);
    // An update of Weavr and of the app after they went: the day has its message already.
    let updated = Here {
        build: "1.0.53+def5678".into(),
        ..here()
    };
    let late = MIDNIGHT + DAY - 1;
    state.app_open(&updated, "1.0.26", &[], late).unwrap();
    assert_eq!(texts(&state.messages(&updated, late)), shown);
    // The next day the app was not open.
    let gone = run(&mut state, MIDNIGHT + DAY, MIDNIGHT + 2 * DAY, SHORT);
    assert_eq!(gone, [(24 * 60 + 1, WEAVR.to_owned())]);
}

#[test]
fn t_2_each_message_waits_from_1_to_60_minutes_and_none_go_together() {
    for (chance, minutes) in [(SHORT, 1), (LONG, 60), (LONG + 1, 1)] {
        let mut state = after_a_yes();
        assert_eq!(turn(&mut state, MIDNIGHT, chance), None);
        let at = MIDNIGHT + minutes * MINUTE;
        assert_eq!(turn(&mut state, at - 1, chance), None);
        assert_eq!(turn(&mut state, at, chance).as_deref(), Some(WEAVR));
    }
    // The computer slept while three waited: one goes, the others wait anew.
    let mut state = after_a_yes();
    open_app(&mut state, &["weavr-dev/mod-to-do"], MIDNIGHT);
    let mut next = numbers(3);
    assert_eq!(state.turn(&here(), MIDNIGHT, &mut next), None);
    let woke = MIDNIGHT + 9 * HOUR;
    assert!(state.turn(&here(), woke, &mut next).is_some());
    assert_eq!(state.turn(&here(), woke + MINUTE - 1, &mut next), None);
    let gone = (1..=180).filter(|m| state.turn(&here(), woke + m * MINUTE, &mut next).is_some());
    assert_eq!(gone.count(), 2);
}

#[test]
fn ac_11_a_message_goes_once_each_day_around_midnight_in_utc() {
    // One second before midnight, at midnight and after it.
    let mut state = after_a_yes();
    let last = MIDNIGHT - 1000;
    assert_eq!(turn(&mut state, last - MINUTE, SHORT), None);
    assert_eq!(turn(&mut state, last, SHORT).as_deref(), Some(WEAVR));
    assert_eq!(state.last_day_ms(), Some(MIDNIGHT - DAY));
    assert_eq!(turn(&mut state, MIDNIGHT - 1, SHORT), None);
    assert_eq!(turn(&mut state, MIDNIGHT, SHORT), None, "it waits anew");
    assert_eq!(state.last_day_ms(), Some(MIDNIGHT - DAY));
    let gone = run(&mut state, MIDNIGHT + MINUTE, MIDNIGHT + DAY, SHORT);
    assert_eq!(gone, [(1, WEAVR.to_owned())]);
    assert_eq!(state.last_day_ms(), Some(MIDNIGHT));

    // One that still waits at midnight is over; it is not made up for (T-5).
    let mut state = after_a_yes();
    let gone = run(&mut state, MIDNIGHT - 30 * MINUTE, MIDNIGHT + DAY, LONG);
    assert_eq!(gone, [(60, WEAVR.to_owned())]);
}

#[test]
fn ac_11_a_crash_between_writing_and_sending_loses_the_day() {
    let mut state = after_a_yes();
    turn(&mut state, MIDNIGHT, SHORT);
    assert!(state.turn(&here(), MIDNIGHT + MINUTE, || SHORT).is_some());
    let mut state = restart(&state, MIDNIGHT + MINUTE);
    let gone = run(&mut state, MIDNIGHT + MINUTE, MIDNIGHT + DAY, SHORT);
    assert_eq!(gone, []);
}

#[test]
fn ac_11_a_clock_that_was_set_back_sends_nothing_until_that_day_has_passed() {
    for days in 1..=2 {
        let mut state = after_a_yes();
        open_app(&mut state, &[], MIDNIGHT);
        // One message went, the other still waited.
        turn(&mut state, MIDNIGHT, SHORT);
        assert!(turn(&mut state, MIDNIGHT + MINUTE, SHORT).is_some());
        let back = MIDNIGHT - days * DAY;
        let gone = run(&mut state, back, MIDNIGHT + 2 * DAY, SHORT);
        assert_eq!(gone, [(24 * 60 + 1, WEAVR.to_owned())], "{days}");
    }
    // Set back within the day: it went already.
    let mut state = after_a_yes();
    run(&mut state, MIDNIGHT + HOUR, MIDNIGHT + 2 * HOUR, SHORT);
    assert_eq!(run(&mut state, MIDNIGHT, MIDNIGHT + DAY, SHORT), []);
}

#[test]
fn ac_11_a_day_more_than_two_days_ahead_was_a_mistake() {
    let mut state = after_a_yes();
    let ahead = run(&mut state, MIDNIGHT + 3 * DAY, MIDNIGHT + 4 * DAY, SHORT);
    assert_eq!(ahead.len(), 1);
    let gone = run(&mut state, MIDNIGHT, MIDNIGHT + DAY, SHORT);
    assert_eq!(gone, [(1, WEAVR.to_owned())]);
    let mut state = after_a_yes();
    run(&mut state, MIDNIGHT + 3 * DAY, MIDNIGHT + 4 * DAY, SHORT);
    turn(&mut state, MIDNIGHT, SHORT);
    assert_eq!(state.last_day_ms(), None, "the mistake is forgotten");
    assert_eq!(state.off(&here()), None, "the answer is not");
}

#[test]
fn t_4_without_a_connection_there_are_three_tries_an_hour_apart() {
    let mut state = after_a_yes();
    let mut tries = Vec::new();
    for minute in 0..24 * 60 {
        let now = MIDNIGHT + minute * MINUTE;
        if let Some(message) = state.turn(&here(), now, || SHORT) {
            tries.push(minute);
            state.not_connected(&message, now);
            state = restart(&state, now);
        }
    }
    // The wait by chance comes after the hour.
    assert_eq!(tries, [1, 62, 123]);
    assert_eq!(state.last_day_ms(), None, "nothing was sent");
    let next_day = MIDNIGHT + DAY;
    let gone = run(&mut state, next_day, next_day + DAY, SHORT);
    assert_eq!(gone, [(24 * 60 + 1, WEAVR.to_owned())]);
}

#[test]
fn t_4_a_late_word_about_yesterday_does_not_touch_today() {
    let mut state = after_a_yes();
    turn(&mut state, MIDNIGHT - 2 * MINUTE, SHORT);
    let message = state.turn(&here(), MIDNIGHT - MINUTE, || SHORT).unwrap();
    turn(&mut state, MIDNIGHT, SHORT);
    let before = state.clone();
    state.not_connected(&message, MIDNIGHT + 1);
    assert_eq!(state, before);
}

#[test]
fn ac_10_a_no_while_messages_wait_stops_them_and_a_new_yes_waits_anew() {
    let mut state = after_a_yes();
    open_app(&mut state, &["weavr-dev/mod-to-do"], MIDNIGHT);
    turn(&mut state, MIDNIGHT, SHORT);
    state.answer(QUESTION, false).unwrap();
    let noon = MIDNIGHT + 12 * HOUR;
    assert_eq!(run(&mut state, MIDNIGHT, noon, SHORT), []);
    state.answer(QUESTION, true).unwrap();
    assert_eq!(turn(&mut state, noon, SHORT), None);
    assert!(turn(&mut state, noon + MINUTE, SHORT).is_some());
    // What went before a no does not go again after a yes on the same day.
    state.answer(QUESTION, false).unwrap();
    state.answer(QUESTION, true).unwrap();
    assert_eq!(run(&mut state, noon, MIDNIGHT + DAY, SHORT).len(), 2);
}

#[test]
fn which_mods_are_on_is_not_written_down_without_a_yes() {
    let mut state = State::default();
    open_app(&mut state, &["weavr-dev/mod-to-do"], MIDNIGHT);
    let written = |state: &State| serde_json::to_string(&state.kept(&here())).unwrap();
    assert!(!written(&state).contains("mod-to-do"));
    state.answer(QUESTION, true).unwrap();
    assert!(written(&state).contains("mod-to-do"));
    // What went stays known after a no, so that it does not go again on that day.
    turn(&mut state, MIDNIGHT, SHORT);
    assert!(turn(&mut state, MIDNIGHT + MINUTE, SHORT).is_some());
    state.answer(QUESTION, false).unwrap();
    let mut state = restart(&state.kept(&here()), MIDNIGHT + MINUTE);
    state.answer(QUESTION, true).unwrap();
    let gone = run(&mut state, MIDNIGHT + MINUTE, MIDNIGHT + DAY, SHORT);
    assert_eq!(gone, []);
}

/// What a program with another question left behind.
fn left_by(question: u32, yes: bool) -> State {
    let file = format!(
        r#"{{"answer":{{"question":{question},"yes":{yes}}},"shown":{question},"sent_before":null,
            "day":{{"number":0,"over":false,"entries":[]}}}}"#
    );
    State::read(Some(file.as_bytes()), MIDNIGHT)
}

#[test]
fn ac_8_a_yes_to_an_earlier_question_sends_nothing_and_leads_to_the_new_one() {
    let mut state = left_by(QUESTION - 1, true);
    assert_eq!(state.off(&here()), Some(Off::NotAnswered));
    assert_eq!(run(&mut state, MIDNIGHT, MIDNIGHT + DAY, SHORT), []);
    assert!(state.ask(&here()));
    assert!(!state.ask(&here()), "once only");
    let mut state = left_by(QUESTION - 1, false);
    assert_eq!(state.off(&here()), Some(Off::SaidNo));
    assert!(!state.ask(&here()), "a no is final");
    // An older program after a newer one: that yes was to another text as well.
    let mut state = left_by(QUESTION + 1, true);
    assert_eq!(state.off(&here()), Some(Off::NotAnswered));
    assert!(!state.ask(&here()));
}

#[test]
fn ac_8_a_yes_to_another_number_is_refused_and_a_no_never() {
    for other in [QUESTION - 1, QUESTION + 1] {
        let mut state = State::default();
        let refused = state.answer(other, true).unwrap_err();
        assert_eq!(refused.code(), "count_other_question");
        assert_eq!(state, State::default());
        let mut state = after_a_yes();
        state.answer(other, false).unwrap();
        assert_eq!(state.off(&here()), Some(Off::SaidNo));
    }
}

#[test]
fn q_4_the_question_comes_once_whatever_was_answered() {
    let mut state = State::default();
    assert!(state.ask(&here()));
    assert!(!state.ask(&here()));
    let mut state = restart(&state, MIDNIGHT);
    assert!(!state.ask(&here()), "closed without an answer");
    // Somebody answered in the settings before anything was asked.
    for yes in [true, false] {
        let mut state = State::default();
        state.answer(QUESTION, yes).unwrap();
        assert!(!state.ask(&here()));
    }
}

#[test]
fn ac_6_the_first_reason_wins_and_nobody_is_asked_where_nothing_would_be_sent() {
    let by_hand = |here: Here| Here {
        build: "1.0.52".into(),
        ..here
    };
    let other_folder = |here: Here| Here {
        other_folder: true,
        ..here
    };
    let environment = |here: Here| Here {
        environment: true,
        ..here
    };
    let trial = |here: Here| Here {
        trial: true,
        ..here
    };
    let all = by_hand(other_folder(environment(here())));
    let mut no = State::default();
    no.answer(QUESTION, false).unwrap();
    for (here, why) in [
        (all.clone(), "not_a_release"),
        (other_folder(environment(here())), "other_folder"),
        (environment(here()), "environment"),
        (trial(all), "environment"),
    ] {
        assert_eq!(no.off(&here).unwrap().name(), why);
        assert_eq!(after_a_yes().off(&here).unwrap().name(), why);
        let mut state = State::default();
        assert!(!state.ask(&here), "{why}");
        assert_eq!(state, State::default(), "it may be asked later");
    }
    assert_eq!(no.off(&here()).unwrap().name(), "said_no");
    let never = State::default().off(&here());
    assert_eq!(never.unwrap().name(), "not_answered");

    // With a server on this computer, a program built by hand can be tried whole.
    let tried = trial(by_hand(other_folder(here())));
    assert_eq!(after_a_yes().off(&tried), None);
    assert_eq!(texts(&State::default().messages(&tried, MIDNIGHT)), [WEAVR]);
    // Not on a system that no message can name.
    let unknown = Here {
        system: "freebsd".into(),
        ..tried
    };
    assert_eq!(after_a_yes().off(&unknown), Some(Off::NotARelease));
    assert_eq!(State::default().messages(&unknown, MIDNIGHT), []);

    let quiet = Here {
        updates_off: true,
        ..here()
    };
    assert!(!State::default().ask(&quiet));
    assert_eq!(after_a_yes().off(&quiet), None, "a yes holds there too");
}

#[test]
fn a_damaged_file_holds_no_yes_and_brings_no_question_back() {
    let mut state = after_a_yes();
    run(&mut state, MIDNIGHT, MIDNIGHT + HOUR, SHORT);
    let file = serde_json::to_string(&state).unwrap();
    let cut = file[..file.len() / 2].to_owned();
    let damaged = [
        String::new(),
        "{}".into(),
        "null".into(),
        cut,
        file.replace("true", "\"true\""),
        file.replace("1.0.52", "MARKED text"),
        file.replace("windows", "MARKED"),
    ];
    let now = MIDNIGHT + 2 * HOUR;
    for file in damaged {
        let mut state = State::read(Some(file.as_bytes()), now);
        assert_eq!(state.off(&here()), Some(Off::NotAnswered), "{file}");
        assert!(!state.ask(&here()), "{file}");
        // It is not known what went today, so a new yes counts from tomorrow on.
        state.answer(QUESTION, true).unwrap();
        let gone = run(&mut state, now, MIDNIGHT + 2 * DAY, SHORT);
        assert_eq!(gone, [(24 * 60 + 1, WEAVR.to_owned())], "{file}");
    }
}

#[test]
fn what_a_newer_program_wrote_is_read_and_impossible_times_do_no_harm() {
    let state = after_a_yes();
    let file = serde_json::to_string(&state).unwrap();
    let newer = file.replacen('{', r#"{"later":{"a":[1]},"#, 1);
    assert_eq!(State::read(Some(newer.as_bytes()), MIDNIGHT), state);
    assert_eq!(State::read(None, MIDNIGHT), State::default());

    let extremes = [i64::MIN, -1, 0, i64::MAX];
    for written in extremes {
        let file = file.replace(r#""number":0"#, &format!(r#""number":{written}"#));
        for now in extremes {
            let mut state = State::read(Some(file.as_bytes()), now);
            turn(&mut state, now, LONG);
            state.last_day_ms();
        }
    }
}
