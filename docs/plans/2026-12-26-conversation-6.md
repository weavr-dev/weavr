# Plan: Answering a teammate's question from one's own browser (`conversation-6`)

> Date: 2026-12-26 · Status: ✅ Under the founder's delegated approval (2026-12-26); PR 10 waits for the review and the founder's own yes · Spec: [`2026-12-26-conversation-6.md`](../specs/2026-12-26-conversation-6.md)

## What is there already, and what is missing

`remote-1` built the encrypted channel, the pairing and the gate that is asked before every request. `conversation` has the inbox and its decisions. Four things are missing:

| Missing | Why it matters |
| --- | --- |
| A decision for approving from a browser | `decide_own` refuses `ask` for one's own browser, and stays that way: it answers another question |
| **A question has no number that changes with it** | Without `rev` nobody can say which text they saw, and AC-7 rests on that |
| Who decided, where and when | Kept nowhere. A-1 to A-3 show it |
| The switch, the messages and the texts | — |

## How it stays closed until the review (WR-SEC-13)

As with `share-terminal`: a build feature of its own, `answer-in-browser`, in `weavr-types`, passed on by `weavr-policy`, `weavr-core` and `weavr-cli`.

- **In the rule.** Without the feature `may_approve` refuses everything, whatever a setting, a server or a page says.
- **Nothing speaks of it.** Without it the computer sends neither `questions.1` nor `questions`, and answers `open` and `decide` like any word it does not know. `weavr --help` does not name the command. The service leaves the switch out of its `RemoteStatus`, so the terminal interface and the app offer none; they need no feature of their own.
- **In no release.** `crates/types/src/lib.rs` gets a second `compile_error!` for a build without debug assertions. The step "Sharing a terminal is tested, and in no release" in `checks.yml` looks for both names in the `cargo tree` of the two programs and runs the tests with the feature. The normal run is the one without it.

PR 10 takes the feature away, and it comes only after the review.

## Order

PRs 1, 2 and 3 do not touch each other and can go side by side. Every PR leaves `main` as usable as before.

| PR | Title | After | Criteria |
| --- | --- | --- | --- |
| 1 | `feat(policy): decide who may approve from a browser` | — | AC-2, the rule |
| 2 | `feat(conversation): a decision names the text it was made on, and who made it` | — | AC-7; part of AC-5, AC-8, AC-10 |
| 3 | `feat(protocol): questions and decisions in the channel of one's own browser` | `remote-3` | part of AC-11 |
| 4 | `feat(remote): a switch for each paired browser` | 1 | part of AC-1 and AC-9 |
| 5 | `feat(remote): a browser reads the questions that wait` | 2, 3, 4 | AC-3; part of AC-2, AC-4, AC-11 |
| 6 | `feat(remote): a browser decides on a question` | 5 | AC-2, AC-5, AC-7, AC-8, AC-9; part of AC-6, AC-10, AC-11 |
| 7 | `feat(cli): say which browser may answer, and which one did` | 6 | AC-1, AC-10 |
| 8 | `feat(tui): the switch in the settings, and who decided` | 7 | AC-1, AC-10 |
| 9 | The same in the desktop app | 8 | AC-1, AC-10 |
| — | The page in the browser | 3; tried with 6 | AC-4, AC-6, AC-11; AC-12 in a build to try it |
| — | Review by somebody independent | 1–9, the page | WR-SEC-13, AC-4 |
| 10 | `feat(policy): open answering from a browser` | the review | AC-12 |

The page is planned where it is built. The relay carries the channel as it does today and learns nothing new.

### Where `remote-3` touches the same places

`remote-3` is being built and goes first; PRs 1, 2 and 4 need not wait for it. Its requests and our `open` and `decide` meet here:

| Place | What both do |
| --- | --- |
| `crates/protocol/src/remote.rs` | Add to `FromBrowser`, `ToBrowser` and the list `FROM_BROWSER`, whose length is written out: a certain conflict, but a small one. The same for the list of examples in `crates/protocol/tests/remote.rs` |
| `needs()` and `Talk::message` in `apps/core/src/remote_access/stream.rs`, and the test of a teammate's browser that goes through each row of `needs()` | One arm and one row for each new request |
| `Op` and `Event::Done` | Answers that carry more than the id of a new terminal. Reading may go beside the queue, as theirs does; `decide` stays in it |
| The trait `Local` in `ops.rs`, and everything that implements it | New methods, also in the stand-ins of the tests |
| `watch_state` in `stream.rs` | `remote-3` makes `state` larger. `questions` is a message of its own after it, so neither takes room from the other |
| The text at pairing (`remote.allows`) | `remote-3` changes it. We do not: S-3 has a text of its own |

## The parts

The first red test is written first and has to fail for the reason given. A name that does not exist yet comes with an empty body first, so that the test fails and not the build ([`54`](../kb/54-test-strategy.md)).

### PR 1 — The rule (`crates/policy`, `crates/types`)

- `may_approve(&ApprovalRequest) -> Decision`: what `OwnRequest` has, and whether this browser's switch is on. Pure. It refuses in the order of `decide_own` and asks for the switch last, with a new `Reason` for one that is off.
- Of the capabilities only `ask` can be allowed (D-3).
- The build feature, its `compile_error!`, the step in `checks.yml` and the line in `CONTRIBUTING.md`.
- **First red test:** `crates/policy/tests/remote_approval.rs`, `ac_2_only_a_paired_browser_with_its_switch_on_approves_a_question`. It goes through every combination of what the rule is given, for every capability, and counts how many are allowed. Red because `may_approve` allows none.
- Then: without the feature, `a_released_program_lets_no_browser_approve`, over the same combinations. `ac_8_own_device_matrix` stays as it is: `decide_own` still refuses `ask`.

### PR 2 — What a decision was made on (`apps/core/src/conversation.rs`, `crates/client`)

- `Incoming` gets `rev`. It rises in one place, `Conversations::update`, for each question that a change touched, so no later change can forget it.
- One function takes every decision: `accept`, `decline`, `release` and discarding become calls of it. It gets the `rev` its owner saw, if the surface has one, and where the decision was made. First it asks what may take a moment, such as whether the share still stands. Then it compares `rev` and state and writes the decision, in one step. Only then does anything leave. Without a link the decision is refused before it is written, as today; when the link goes in between, `retry_ready` sends it later, which it learns for a declined question too.
- `Incoming` also keeps each decision: what, when, and here or in which browser, with the label it had then. What the share let through by itself is nobody's decision.
- `QuestionView` gets both as optional fields. The local requests stay as they are, and so does the number of the local contract: the spec asks for `rev` only from a browser.
- **First red test:** in `conversation.rs`, `ac_7_a_decision_on_an_older_text_is_refused`: the draft changes after it was read, and sending it with the old `rev` answers `changed`. Red because the number is not compared.
- Then: `ac_7_of_two_decisions_at_once_one_counts`, with two threads and for each pair of decisions; `ac_8_a_decision_is_made_whole_or_not_at_all`, which ends the service before and after the writing; `every_change_raises_the_number`; a file from before, without the fields, reads as it did. `apps/core/tests/conversation.rs` stays green unchanged: at the computer each mode ends as before.

### PR 3 — The contract (`crates/protocol`)

- `FromBrowser::Open` and `Decide`; `ToBrowser::Questions` and `Question`; `features` in `Welcome`; `RemoteError::Refused`, with an optional `reason` in `Error`. Examples under `crates/protocol/contract/conversation-6/`. The channel does not change, so there are no new vectors.
- So that `apps/core` still builds, `stream.rs` answers both new requests with `unsupported`, as today, and ends the stream of a teammate's browser that sends one (`Operation::Other`). `ac_1_each_row_of_what_the_computer_accepts` gets both rows.
- **First red test:** `wr_code_13_every_remote_message_matches_the_contract`, with the new folder in its list. Red because `open` is an unknown type.
- Then: a `welcome` without features and an `error` without a reason are written as before, byte by byte; `ac_13_requests_are_carried_out_once_each_and_checked` learns that both new words are `unsupported`.

### PR 4 — The switch (`apps/core/src/remote_access`, `crates/client`)

- `Browser` in `store.rs` gets the switch; a missing field means off. As with everything in that file, on counts only once it is written, and off counts at once.
- It goes off with `turn_off`, `forget` and `account_changed`, and does not come back when remote access is turned on again. A browser that pairs again starts without it.
- A new local request, for one browser or, to turn it off, for all. In `person.rs`, and in `refused_from` in `daemon.rs`, it stands beside `RemoteSet`: `on` is a person's, `off` is not. `RemoteBrowser` says how the switch stands. A build where it is closed leaves that out and refuses `on`. The local contract takes the next free number.
- **First red test:** `apps/core/tests/requests.rs`, `a_program_in_a_session_changes_nothing_over_the_pipe`, with the new request in its list `changes()`. Red because the program gets another answer than `refused_from_session` until `person.rs` counts the request as a person's.
- Then, in `access.rs`: `ac_1_every_new_pairing_starts_without_it`, also for a browser that had it; `ac_9_each_end_takes_the_switch_away`, once for each end of S-4, and for a file that cannot be written.

### PR 5 — Reading (`apps/core/src/remote_access`)

- `Local` gets the questions and opening one. Its comment, "nothing here can answer a question", changes: now it says who may.
- The gate asks `may_approve` for both requests, after what it asks today.
- `questions` goes out after `state` and whenever it changed, at the pace of `watch_state`: `allowed`, and the items as `Conversations::questions` lists them, without question and draft. `questions.1` is sent only in a build with the feature.
- `open` answers with the text and the draft of one question. Longer than a message may be, it is refused whole.
- **First red test:** in a new `apps/core/src/remote_access/stream/tests/questions.rs`, `ac_3_no_text_enters_the_channel_before_a_question_is_opened`. It looks through every byte the browser got for a marked question and a marked draft, with the switch off, with it on, and after opening one of two. Red because no `questions` comes and `open` is `unsupported`.
- Then, in the normal build, `a_released_program_speaks_of_no_questions`: no `features`, no `questions`, and `unsupported` to both requests, also with the switch on in the file. With the feature: `ac_2_a_teammates_browser_gets_no_questions`, whose stream ends when it asks; `ac_4_a_draft_leaves_only_inside_the_channel`, which reads what goes to the relay beside it; at most 50 items, the oldest first; a text just below, at and above the limit (AC-11).

### PR 6 — Deciding (`apps/core`, `crates/client`)

- `decide` becomes an `Op`, so it has its turn among the other requests, and `carry_out` asks `may_approve` again right before it is carried out. Then it calls the function of PR 2 with its `rev` and the browser's label.
- What the computer's own surfaces are told becomes `refused` with that code as `reason`, also where they get a state instead of an error, as for a share that ended.
- What a browser decided while no window was open is kept as news (A-2). The service knows its windows since `ShowsSign`. A new local request hands the news out once, and only to a person: a program in a session must not use it up.
- **First red test:** `stream/tests/questions.rs`, `ac_2_a_decision_passes_only_with_everything_in_place`: the matrix of PR 1, this time against a real stream, looking at what reached the inbox. Red because `decide` is `unsupported`.
- Then: `ac_7_two_browsers_decide_and_the_second_reads_who_was_first`; `ac_8_a_cut_leads_to_one_decision_or_none`, before the message, while it waits, and after it was carried out; `ac_9_an_open_page_decides_nothing_more`, once for each end of S-4 and for a share that was taken back; `ac_6_an_incomplete_question_is_neither_accepted_nor_sent`; `ac_10_news_of_a_browsers_decisions_is_told_once`; a written text at the 8 KiB of a message (AC-11); `wr_sec_07_no_log_has_the_text`, with marked text and logging at its most talkative.
- AC-5 goes the whole way, with an agent, in a new `apps/core/tests/answer_in_browser.rs`: each mode, no agent, an answer read from the screen, one's own text. It needs programs built with the feature, so it runs in the step for Windows beside `sharing_live`.

### PR 7 — The commands (`apps/weavr`)

- `weavr remote-approval on <browser>` and `off [<browser>]`; `weavr remote` names the browsers that may answer. The text of S-3 comes first, in both catalogs, and `on` needs a person at the keyboard to read it.
- `weavr inbox` says who decided and when; `--json` has every decision.
- **First red test:** a new `apps/weavr/tests/remote_approval.rs`, built like `sharing_live.rs`: `ac_1_what_a_browser_may_do_is_said_before_it_may`. Red because the command is unknown.
- Then: `apps/core/tests/answer_in_browser.rs`, `ac_1_a_session_can_only_turn_it_off`; `help.rs`, `only_a_build_to_try_it_names_the_command`, in both languages; a browser named by its id, by its label, and by a label that two have.

### PR 8 — The terminal interface (`apps/weavr/src/tui`)

- Settings, "Remote access": "May answer questions" at each browser, with the same text before it goes on.
- The card changes at once: "Accepted from Chrome · Android" (A-1).
- When it opens it asks for the news of PR 6, says how many questions a browser decided, and leads to them (A-2).
- **First red test:** `tui/browsers.rs`, `ac_1_a_browser_may_not_answer_before_its_text_was_shown`. Red because there is no such row.
- Then: `ac_10_the_card_names_the_browser_that_decided`; `ac_10_a_window_says_what_was_decided_without_one`; no row when the service says nothing of the switch.

### PR 9 — The desktop app

The same row, text, card and message, with the same tests; the order of its parts is in the app's own plan. **First red test:** the one of PR 8, for the app's settings.

### Review, then PR 10

The reviewer gets:

1. The specs `conversation-6` and `remote-1`, which the channel comes from, and this plan.
2. PRs 1 to 9 and the code of the page, each at the commit that would be opened.
3. The table of what the computer accepts from a browser, as it stands in `needs()`, the two matrix tests that hold it (PRs 1 and 6), and the examples of the contract.
4. How to build a computer and a page to try it, with fictional accounts.
5. The known limits, from sections 3 and 9 of the spec.
6. Three questions: can anything but a press in a paired browser with its switch on lead to a decision; can a decision fall on a text that was not shown; can a text reach the server or a log.

Findings are fixed, each with a red test, and looked at again. The founder then says yes to PR 10. It takes the build feature away, with its `compile_error!` and its line in `checks.yml`, and sends `questions.1`. AC-12 is run with a real browser and two accounts, for each mode, at 390 pixels and with the keyboard alone.

- **First red test:** `a_released_program_lets_no_browser_approve` of PR 1 turns into `a_released_program_lets_the_right_browser_approve`, without the build feature. Red because the rule still refuses everything. `a_released_program_speaks_of_no_questions` is turned round in the same way.

## What the spec leaves open

Each is followed as written here and settled with the PR that needs it. The first two read the spec more narrowly than its words, which is the safer side; the founder is told.

| Point | 🟡 Followed by default | PR |
| --- | --- | --- |
| "Turning it off is allowed from anywhere" (S-2) | As for `weavr remote off`: not from a terminal while it answers a teammate's question or a teammate may type in it | 4 |
| "It ends with remote access" (S-4) | It is taken away, not paused: after remote access is turned on again, each browser is off | 4 |
| The words of `status`, the form of `decided_by` | The words of `QuestionView`. When, and the browser's label or `null` for the computer; of two decisions on one question the item names the last | 3 |
| The error for a text too long for a message | `limit_exceeded`, which the channel has | 3 |
| `expires_at` | The earlier end of question and share, as the computer's card shows it (`question_ends`) | 5 |
| Who holds AC-6 | Both: the page offers no button, and the computer refuses `accept` and `send` with `not_allowed`. Declining and discarding stay possible | 6 |
| Who pays, without an agent | A text the owner writes asks no model; the page says so, and nothing is missing | the page |

## What changes for people who do not use it

Nothing. The switch is off for every browser, and the page shows its summary as today. The new fields in `remote.json` and `conversations.json` are optional.

**Going back.** Until PR 10 nothing is open. After it, closing `may_approve` again refuses every decision from a browser at once, and the inbox at the computer goes on as before. An older Weavr does not know the switch and lets no browser answer.

**New dependency.** None.

## Knowledge base

In PRs of their own. Before PR 5: `13`, that `remote` knows `conversation`, and the ADR that the module `remote` still needs. Before PR 10: an ADR for the choice in section 3 of the spec; `01`, `10`, `30`, `60` and `90` (OQ-13, OQ-21) for remote approval from a paired browser; and notes in `conversation-1`, `policy-1` and `remote-1` where this spec replaces them.
