# Spec: Messages of the team on one's own phone (`conversation-9`)

> Version: v1.1 · Slice: 9/? · Date: 2026-12-29 · Status: 🟡 Asked for by the founder (2026-12-28); approved under delegated approval (2026-12-29) but for Q-1. v1.1, one's own commands in the list of the phone (3.3, `own` in section 4, AC-11), asked for by the founder 2026-12-29; details under delegated approval · Module: `conversation` (with `policy`, `remote`; surface: mobile app)
> Based on: WR-ARC-02, WR-SEC-03, WR-SEC-06, WR-SEC-07, WR-SEC-14, WR-CODE-15, WR-CODE-18, WR-UI-07 – WR-UI-09, ADR-0010, ADR-0026

**In short:** The phone shows and writes the messages kept on its owner's own computer, through the encrypted stream that shows terminals. It works while that computer is on. The server keeps nothing.

## 1. Module boundary

No new concept beside those of [`conversation-4`](2026-12-25-conversation-4.md). `conversation` keeps and sends messages, `policy` holds the switch (`Policy.may_message`, new), `remote` carries both.

| # | What crosses | From → to | Shape |
| --- | --- | --- | --- |
| G-1 | Rooms, messages, people | Computer → its owner's phone | The stream of [`remote-1`](2026-12-22-remote-1.md) §3.8 |
| G-2 | A new message, and "read" | Phone → computer | The same stream |
| G-3 | That message | Computer → server → readers | `talk`, unchanged |

## 2. Problem, goal and scope

**Problem.** Whoever is away from the desk neither reads nor answers their team. **Goal.** Read, answer, and see on the phone whether it arrived.

**Out of scope.** Notifications (section 7); every computer off; making team commands; giving a message to an agent from the phone; the web client.

## 3. Behaviour

### 3.1 The switch

A paired phone can type into every terminal, but cannot write to a team: programs in a terminal are refused (ADR-0010). So messages are a new power. They reach people in the owner's name, and may start work at teammates (ADR-0026).

| # | Behaviour |
| --- | --- |
| S-1 | "May read and write messages of my teams" is a switch for each paired browser or phone, at the computer. It is off for every one, as in [`conversation-6`](2026-12-26-conversation-6.md) |
| S-2 | Only a person at the computer turns it on; anybody may turn it off. Before that it says what is allowed, and advises against a browser on this computer, which an agent here could use to write to people (WR-SEC-14) |
| S-3 | It ends when turned off, with the pairing and with remote access; at once, also on an open screen |
| S-4 | The computer asks `policy` before each request and each thing it sends. A stream for a share has none of this: a request on one ends it |

### 3.2 Reading and writing

| # | Behaviour |
| --- | --- |
| M-1 | The rooms are those of the desktop app: each team, then each person, with the number of unread messages and no text |
| M-2 | A room opens with its newest messages; scrolling up brings older ones. New ones appear as they come |
| M-3 | What was shown is read at that computer too. What came meanwhile stays unread, and so does an older message that the phone was never sent. As at the desk, reading closes the card of a called command; its buttons stay below the message |
| M-4 | One's own message says "Sending" (it has not left the computer), "Waits for Deniz" (none of their computers has it), "Arrived", "Given up", or why it was refused |
| M-5 | The people of a team are listed. Who is there now is not said, because nobody is told that (`conversation-4` R-4) |
| M-6 | The phone gives each message its id. If the connection breaks, the text stays in the field, and the phone looks for that id when it is back. Pressing again makes no second message, also through another computer |
| M-7 | The writer is the account. The owner's own computer shows "from Pixel 8" beside the message; teammates are not told |

### 3.3 What words in a message mean

| Written on the phone | Meaning |
| --- | --- |
| `@name`, `@all` | As at the computer. `@` offers them |
| `/review` | As at the computer: `/` offers what teammates show, then one's own, marked as one's own, whether teammates see them or not. Picking one's own names oneself |
| One's own command | As at the computer: the rules of `conversation-4` C-3 say whether it is called. It runs without a press only if its owner allowed that ([`conversation-8`](2026-12-28-conversation-8.md) B-5) and the desktop app is open (Q-2) |
| `example/shop#12` | Can be pressed, and opens GitHub. A bare `#12` is plain text, as today. `#` opens no list: that comes from `gh` in the desktop app |

What a message starts is decided where it is read. Links are HTTPS only, and open after the address was seen.

### 3.4 Which computer

| # | Behaviour |
| --- | --- |
| C-1 | Computers of one account do not have the same messages: one that was off may have missed some, and each has its own unread ones. So the phone shows **one** computer's, names it, and mixes nothing |
| C-2 | It asks the one used last here, if that is on, paired and allowed; otherwise the first such by name. If several are, a press on the name changes |
| C-3 | It changes by itself only when the list is opened, never in an open room |
| C-4 | The stream opens with Messages, never with the app, because the computer shows a sign for a connected phone. Terminals share it. It closes after 30 seconds in the back |

### 3.5 What stays on the phone

Nothing. Messages and begun texts are in memory only. They go when the account changes or the app ends, messages also when the stream closes. They are in no file, log, error report or backup, and hidden in the system's list of open apps.

## 4. Contract

Inside the encrypted channel. The computer names `messages.1` in `features` of `welcome`, only to its owner. Without it the phone says to update Weavr there. Nothing is sent before `talk_open`.

| Phone → computer | Fields | Reply |
| --- | --- | --- |
| `talk_open` | `id` | `ok`, then `talk` now and at each change |
| `talk_page` | `id`, `room`, `before` (an `n`, or `null` for the newest) | `talk_page` |
| `talk_people` | `id`, `team` | `talk_people` |
| `talk_write` | `id`, `team`, `room`, `message_id`, `text` | `ok` |
| `talk_read` | `room`, `up_to` (the highest `n` shown) | — |
| `talk_close` | — | — |

| Computer → phone | Fields |
| --- | --- |
| `talk` | `allowed` (the switch), `carried` (`yes`, `no`, `unknown`: does the server take messages), `rooms[]`, `truncated`. Always whole; no rooms while the switch is off |
| `talk_page` | `id`, `room`, `messages[]` (oldest first), `more` |
| `talk_change` | `room`, `messages[]`: new or changed ones of the room whose newest page was asked for last |
| `talk_people` | `id`, `team`, `people[]`: `account`, `login`, `commands[]`; `own[]`: the names of all one's own commands, if any |

- **A room:** `room`, `team`, `name`, `to_all`, `unread`, `last_at` or `null`.
- **A message:** `n`, `from`, `mine`, `text`, `at`, `unread`; one's own also `message_id`, `state` (`sending`, `waiting`, `arrived`, `given_up`, `refused`), `waits_for[]` (the logins that are known), `why` if refused, `written_on` if from a phone. 🟡 Also `sign` (`here`, `server`, `arrived`, `read`, `late`, `given_up`), which says the same by the reader who is furthest behind ([`conversation-12`](2026-12-30-conversation-12.md) 4.1); not there from an older computer, and where only words can say it.
- **`n`** numbers a message for as long as the stream lasts, rising as they come. Messages stand by the second of `at`, then by `n`: one that waited stands where it was written.
- **`message_id`** is `msg_` and 32 hexadecimal digits. The same id with the same text is answered `ok` and not sent again; with another text it is `invalid_request`.
- **Errors:** `limit_exceeded`, `not_found`, or `refused` with a `reason`: `not_allowed`, or the one the computer's own surfaces get.

| Limit | Value |
| --- | --- |
| A message from a phone | The whole JSON message fits into 8 KiB; the phone counts along |
| A page | 50 messages, fewer if 256 KiB are full, never a part of one |
| Pages, lists of people | One of each at a time, 60 a minute together |
| Writing | 10 a minute, from all paired devices of a computer together |
| `talk`, `talk_change` | Once a second each, at most 50 messages in one; the others follow |
| Rooms; people of a team | 300; 200 |
| One's own commands | 50 shown and 50 others. They stay whole; commands of teammates are left out first |

## 5. Commands and screens

- **Computer:** the switch at each paired device under Settings → Remote access, in both interfaces; `weavr remote messages on <device>`, `off [<device>]`; `weavr remote` names those that may.
- **Phone:** "Messages" on Home, between "Waiting for you" and "Computers". Without a number: no computer is asked before a press.

```text
Messages   computer's name → teams → people, each with its unread ones
Room       name → messages → state of one's own → field with @ and /
```

| State | What the phone says |
| --- | --- |
| No computer paired | How to pair one |
| None is on | Messages are on your computers, and none is on |
| Remote access or the switch is off | Where to turn it on at that computer |
| Older Weavr | To update it there |
| No team, or the server takes no messages | Which of the two |
| Connection lost | That it connects again; the field keeps its text |

## 6. Decisions and open questions

| Id | Question | Decision or proposal |
| --- | --- | --- |
| D-1 | Where are messages kept? | ✅ On computers, not on the server (`conversation-4` S-1, 2026-12-25, founder) |
| Q-1 | Is pairing enough, or is there a switch? | 🟡 A switch for each device, off at first (3.1). Built so, and asked of the founder; `Policy.may_message` alone holds what is so at first |
| Q-2 | May a message from the phone call one's own command? | ✅ 2026-12-29, delegated approval: yes, as at the computer. The phone can type that line into the terminal already. |
| Q-3 | Does the computer show that it was the phone? | ✅ 2026-12-29, delegated approval: yes, only the owner's own |
| Q-4 | One computer at a time, or mixed? | ✅ 2026-12-29, delegated approval: one. Mixing needs computers that give each other what they missed |
| Q-5 | Does it wait for an independent review, as `conversation-6` does? | ✅ 2026-12-29, delegated approval: no. WR-SEC-13 is about terminals; the server sees these messages in transit already |

## 7. Later slices

**A notification for a message.** The server knows already who writes to whom. A notification would tell Google, and for an iPhone Apple, that one came, and with a name from whom. It needs a third kind in [`notify-1`](2026-12-28-notify-1.md), sent by the computer, which alone knows what was read; a switch of its own; and the founder's decision. Proposal: "Somebody wrote to you.", without a name.

**The web client.** The same contract and switch serve it. But its page comes from the server, and a changed page could read older messages, which the server does not have.

## 8. Threats

- **A stolen, unlocked phone** reads what that computer keeps and writes in the owner's name until the pairing or the switch ends.
- **A stolen login** gains nothing without the paired key.
- **An agent that uses a paired browser on the same computer** cannot be told from its owner. S-2 only lowers that risk.

## 9. Acceptance

| Id | Criterion | Based on | Level |
| --- | --- | --- | --- |
| AC-1 | Off for old and new pairings; from inside a session `on` is refused and `off` works; turned off, an open screen gets nothing more | S-1 – S-3 | Component |
| AC-2 | Only an owner's stream with the switch on reads or writes; a share's stream never hears of `messages.1` | S-4 | Permission matrix |
| AC-3 | Pages join without a gap or a double, also when a message arrives late | M-2 | Core |
| AC-4 | What came after `up_to`, and what this stream was not sent, stays unread; the rest is read at the computer too | M-3 | Core |
| AC-5 | A break before, during or after a press leads to one message or none | M-6 | Component |
| AC-6 | A message from the phone calls what one from the computer calls; no envelope names the phone | 3.3, M-7 | Core |
| AC-7 | Each state of M-4 and each limit, at its value and one above | M-4, 4 | Contract |
| AC-8 | With two computers nothing is mixed; each state of section 5 has its words in both languages | 3.4, 5 | Component |
| AC-9 | No text is in a file, log, backup or the list of open apps | 3.5 | Component; by hand |
| AC-10 | Older computers and older phones work as before | WR-CODE-18 | Contract |
| AC-11 | The owner's phone gets all of their own command names, also hidden ones, while its switch is on. A hidden name is in no envelope, and a change of hidden ones alone sends none | 3.3, WR-SEC-03 | Core; end to end |

## 10. Known gap

Reading on the phone marks nothing at the owner's other computers.
