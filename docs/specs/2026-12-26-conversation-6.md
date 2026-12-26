# Spec: Answering a teammate's question from one's own browser (`conversation-6`)

> Version: v1 · Slice: 6/? · Date: 2026-12-26 · Status: ✅ Approved (2026-12-26, decided by: founder) · Module: `conversation` (with `policy`, `remote`; every surface)
> Based on: WR-ARC-02, WR-SEC-03 – WR-SEC-08, WR-SEC-13, WR-SEC-15, WR-UI-03, WR-UI-04, WR-UI-06, WR-UI-09, WR-UI-11, ADR-0010, ADR-0013, ADR-0018

The recommendations in section 7 were approved as they stand (✅ 2026-12-26, decided by: founder). The relay and the web client are a closed service; only their protocol is described.

## 1. Problem and goal

Elif asks Deniz's agent something while Deniz is out with a phone. The browser says that a question waits, and Deniz can do nothing about it. A terminal opened there is no way round: commands from inside a session cannot pass the gates (ADR-0010).

Goal: Deniz reads it on the phone and decides at the same gates as at the computer. Nobody else can, not even with Deniz's login.

**Out of scope.** Approving work (`task`), sharing, asking from the browser, approving from another computer of the owner, notifications while no page is open, messages between people, the mobile app.

## 2. Boundary

`policy` holds the rule: the switch of each browser, and the query `Policy.may_approve` (new), which `remote` asks before every decision. `remote` takes questions from `conversation` and hands decisions to the `Inbox` commands that every surface calls. For that it would have to know `conversation`; this makes no cycle. "Remote access" and "paired browser" are words of [`remote-1`](2026-12-22-remote-1.md) (🟡).

## 3. How the computer trusts the decision

| | A. The paired channel of `remote-1` | B. Through the server, as [`conversation-1`](2026-12-21-conversation-1.md) assumed |
| --- | --- | --- |
| Whom the computer trusts (OQ-13) | A browser whose key it stored at pairing, and its own switch | The server's word that this is the owner |
| What the server can read (OQ-13) | Nothing more than today; never a draft | The question again, and the unapproved draft |
| Encryption between accounts (OQ-07) | Not touched: a released answer travels as every answer does today | Drafts of real work would have to wait for it |
| What identifies a browser (OQ-21) | Its paired key. Nothing waits in a tab, so nothing is lost with one. Asking from a browser stays open | An id for browsers and a way to deliver to them have to be designed first |
| A stolen login (threat 16) | Gains nothing. With a paired browser it can answer, but that can type into every terminal already | Reads questions and drafts, and approves them |
| A server that turns against its users (threat 4) | Has no key; a changed page acts only while a paired browser has it open | Can make up an approval at any time |

**Recommendation: A.** Only A keeps out a stolen login, and it needs no new encryption. Its price: the owner has to turn on remote access and pair the browser first. OQ-13 would be closed for `ask`, and OQ-21 for approval.

A replaces what `conversation-1` and `policy-1` say of remote approval, and adds two requests to the closed list of `remote-1`. Its limits stay: the page comes from the server, and nothing goes out before the independent review (WR-SEC-13).

## 4. Behaviour

### 4.1 The switch

| # | Behaviour |
| --- | --- |
| S-1 | It is set **for each paired browser**, at the computer. It is off for every one, also for one paired later (WR-SEC-03) |
| S-2 | Only a person at the computer turns it on (ADR-0010): no program inside a session and no browser can. Turning it off is allowed from anywhere |
| S-3 | Before that, the computer says what this browser will be able to do: read questions, and answers before they leave; accept, decline, write and send in your name. Not: share, give work, change settings. So can whoever holds it while you are logged in. It advises against a browser on this computer, which an agent here could use |
| S-4 | It ends when it is turned off, with the pairing, and with remote access; at once, also for an open page |

### 4.2 What the browser sees

| The page | It shows |
| --- | --- |
| Not connected | Who asks, which terminal and computer, and the time left, as today. In a paired browser also "Read and answer"; in another one, that it has to be paired first |
| Connected, switch off | The same, and how to turn it on at the computer |
| Connected, switch on | Also how each question stands. Text and draft come only when the owner opens one |

- B-1 The page connects when the owner presses, never by being opened, because each connection shows in an open Weavr window.
- B-2 The text stays in the open page. It is not stored, and titles and notices do not have it (WR-UI-09).
- B-3 An open question shows what WR-UI-03 asks for, and who pays (WR-SEC-15). Until all of it is there, nothing can be approved.

### 4.3 The gates

The approval mode of the share decides, as at the computer:

- `manual`: accept or decline. Beside "Accept" stands that the answer then goes by itself.
- `manual-both`: the same, and later read the answer, then send, edit or discard it. Beside "Send" stands that a delivered answer cannot be taken back (WR-UI-11).
- `auto-intake`: only the answer. `auto`: nothing, except what every mode leaves to the owner.

In every mode:

- B-4 As at the computer, the owner can write the answer themselves, and an answer read from the screen always waits. Without an agent that can answer, "Accept" is not offered.
- B-5 A text written in the browser has to fit into the 8 KiB of one message; the page counts along. A longer draft can be sent as it is. One too long for a message to the browser is not shown in part: the page says to answer at the computer.

### 4.4 When something goes wrong

| Case | What happens |
| --- | --- |
| The tab closes before a press | Nothing was decided. A text being written is lost |
| The connection breaks after a press | It was done once or not at all. The page repeats no press; it connects again and shows how things stand |
| The tab closes after "Accept" | The agent goes on. The answer leaves by itself or waits, as the mode says |
| Two press at once | The first one counts. The other reads who decided, and where |
| The text changed since it was shown | Refused; the new text has to be approved anew |
| The share ended, or the asker cancelled | Refused with that reason (WR-SEC-04) |

### 4.5 What the computer shows afterwards

- A-1 An open interface changes the card at once: "Accepted from Chrome · Android".
- A-2 If none was open, the next one says once how many questions a browser decided, and leads to them.
- A-3 `weavr inbox`, also with `--json`, keeps when and where each decision was made: here, or in which browser.

## 5. Contract

All of it is inside the encrypted channel, for the owner's own browser. A teammate's browser gets none of it; a request from one ends its stream.

| Message | Fields |
| --- | --- |
| `welcome`, to the browser | New, if any: `features`, a list with `questions.1` |
| `questions`, to the browser | `allowed` (the switch); `items`, empty while it is off. Sent after `state` and at each change, always whole |
| `open`, from the browser | `id`, `request_id`. Answered with `question`: `id`, `request_id`, `rev`, `text`, `draft` or `null`, `from_screen` |
| `decide`, from the browser | `id`, `request_id`, `rev`, `decision` (`accept`, `decline`, `send`, `discard`); `text` with `send`, if written or edited. Answered with `ok` or `error` |

An item (at most 50, oldest first) has `request_id`, `rev`, `session_id`, `name` of the terminal, `from`, `from_device`, `agent` or `null`, `way` (can an agent answer), `approve_answer`, `status`, `created_at`, `expires_at`, and `decided_by` if any. One that ended stays for a minute.

`rev` changes with everything that happens to a question, so nobody approves a text they did not see. `error` gets the code `refused` with a `reason`: `not_allowed`, `changed`, or the one the computer's own surfaces get.

Without `questions.1` the page shows the summary and says to update Weavr at the computer. An older page passes over what it does not know.

## 6. Commands and screens

- `weavr remote-approval on <browser>`, `off [<browser>]`; `weavr remote` names the browsers that may answer.
- Settings, "Remote access", in the terminal interface and the app: "May answer questions" at each paired browser.
- Web: `QuestionsPage` → `WaitingList` → `QuestionCard` (text, `AnswerEditor`, buttons). States: connecting, off, not paired, offline, too old, decided elsewhere.

## 7. Decisions and open questions

| # | Question | Recommendation (🟡) |
| --- | --- | --- |
| D-1 | Paired channel, or through the server? | The paired channel (section 3), without a fallback |
| D-2 | One switch for each browser, or one for the computer? | For each: a phone may answer, an old laptop may not. It costs one more press |
| D-3 | Which capabilities? | Only `ask`. Work is approved at the computer; watching and typing have no gate |
| D-4 | May a phone answer without reaching the terminals? | Not in this slice: pairing gives both. A narrower pairing would be a slice of `remote` |
| D-5 | Should "Accept" in a browser always show the answer before it goes? | No: the share decides that, on every surface alike (ADR-0018) |

## 8. Acceptance

AC-1 the switch is off for every new pairing; command and Settings do the same and show S-3 first; from inside a session `on` is refused and `off` works · AC-2 permission matrix: a decision passes only with remote access on, a paired browser, its switch on and a request for `ask`; the computer refuses all else, whatever the page shows · AC-3 with the switch off no text and no draft enters the channel; with it on, only of a question that was opened · AC-4 the server can read nothing of the channel, and has no draft before its release · AC-5 each mode ends as at the computer, also without an agent, with an answer from the screen and with one's own text · AC-6 with one field of WR-UI-03 missing nothing can be approved · AC-7 a changed draft is refused; of two decisions at once one counts, and the other reads who and where · AC-8 a connection cut before, during and after a press leads to one decision or none · AC-9 each end of S-4, and the end of the share (WR-SEC-05), stop the next decision on an open page · AC-10 the computer names browser and time in the card, the list and `--json`, also when no interface was open; no log has the text (WR-SEC-07) · AC-11 an older page, an older computer, and the lengths of B-5 at their limits · AC-12 end to end with a real browser, at 390 pixels and with the keyboard alone

## 9. Known gaps

- Nobody is told on a phone whose page is closed.
- An agent that uses a paired browser on the same computer cannot be told from the owner (threat 15). S-1 and S-3 only lower that risk.
