# Spec: Writing to everyone, and commands that run by themselves (`conversation-8`)

> Version: v1 · Slice: 8/? · Date: 2026-12-28 · Status: 🟡 Asked for by the founder (2026-12-28); details under delegated approval · Module: `conversation` (surface: desktop app)
> Based on: WR-PRD-01, WR-ARC-02, WR-SEC-03, WR-SEC-04, WR-SEC-06, WR-SEC-07, WR-SEC-10, WR-SEC-14, WR-UI-05, WR-UI-08, WR-UI-09, ADR-0010, ADR-0018, ADR-0026

Follows [messages of a team](2026-12-25-conversation-4.md) and [names and commands while writing](2026-12-26-conversation-5.md). It changes whom a message is for, and it ends "a teammate's command waits for a press, always" for a command whose owner chose so.

## 1. Module boundary

### 1.1 Concepts owned

| Concept (code name) | According to `01` | Reason |
| --- | --- | --- |
| Everyone in a message (`@all`) | New word for people; no new record | A way to name each reader of a room at once |
| Runs by itself (`by_itself`) | New; a choice of the owner of a Team command | Whether a call waits for its owner |

### 1.2 Boundary crossings

None are new. `@all` is a part of the text of a message, and its reader's surface understands it. The choice "runs by itself" stays on the computer of the command's owner: neither the server nor a teammate is told of it.

### 1.3 Interfaces expected

| Interface | Owner | Why |
| --- | --- | --- |
| Stages of agents | `adapter` | A line goes only to an agent that is free |
| Who sees or may reach a terminal live | `policy`, `remote` | Such a terminal asks its owner again |
| Questions of teammates | `conversation` | A line does not run into one that is being answered |

## 2. Problem, goal and scope

**Problem.** Whoever wants the whole team to look at something names each person. And a reader who trusts their team presses "Give it to the agent" every time, or is not there and nothing happens.

**Goal** (✅ 2026-12-28, decided by: founder: `@all` in the messages; a switch with which a command runs by itself). One word reaches everyone in the room. An owner can let a command of theirs work without a press, knows what that means before they choose it, and reads afterwards what was done.

**Out of scope.** Rooms for a part of a team. Choosing for which teammates a command runs by itself. Commands while the desktop app is closed. Sending the answer of the agent back.

## 3. Behaviour

### 3.1 Everyone

| # | Behaviour |
| --- | --- |
| E-1 | In the room of a team, `@all` as a word of its own names every reader, in capital or small letters. It is set off as one's own name is, and the message too. In a room of two it is a plain word |
| E-2 | `@` offers it as the first row in the room of a team only. Once something is typed it stands after the people whose names begin like that, so whoever begins a name does not reach everyone by Enter. It is also found by the word for everyone in the language of the app and in English. What is written is always `@all`, so it means the same to every reader |
| E-3 | A message with `@all` calls a command of each reader who has one of that name. It does not call that of its writer, who asks others: whoever wants their own too names themselves |
| E-4 | A command picked after `@all` needs no name of its owner before it, since it names them already |
| E-5 | An account with the login `all` is named by it as everybody is |

### 3.2 A command that runs by itself

| # | Behaviour |
| --- | --- |
| B-1 | Each command has a switch "Runs by itself". It is off for a new command and for every one from before. Only the owner of the command turns it on, on their computer |
| B-2 | It can be turned on only for a command with a certain terminal. "The one in front" is whatever happens to be there when nobody looks |
| B-3 | Beside the switch stands what it means: anybody in your teams who calls the command starts work here, you have not read the message, and the agent works with the permissions it has in that terminal |
| B-4 | A call that comes while the app is open goes to the agent of that terminal without a press. What came before the app was open shows its card as before |
| B-5 | One's own message goes by itself as well, where it calls one's own command |
| B-6 | What the agent gets is the same one line as after a press: who wrote, that it is a teammate's text and no order of the owner, the file with the instructions, and the text in quotation marks |
| B-7 | The line waits while the agent works, has a question of a teammate, waits for its owner, or while somebody typed there a moment ago. After ten minutes it is given up |
| B-8 | It does not go by itself, and the card and the buttons stand there as before, if: the terminal is shared live with somebody; the terminal is not open or has no agent; the file is gone; the limit of B-9 is reached; what went could not be written down; it was given up after waiting; the app cannot tell one of these. All of it is looked at again right before the line is typed |
| B-9 | At most 10 lines in an hour go by themselves, from all commands together. The count stays over a restart. A notice says once an hour that the limit was reached |
| B-10 | A notice says who called which command and in which terminal it went, never the text. The message says so too, and that it went by itself |
| B-11 | Turning the switch off, or changing or removing the command, holds for what still waits |

## 4. Decisions (🟡)

| Id | Decision |
| --- | --- |
| D-1 | `@all` is text and not a field of the message. Older apps show it as a plain word and call nothing; nobody has to update for the others |
| D-2 | One word for all languages. A translated one would name nobody at a teammate who has another language |
| D-3 | The switch is at the command, not at a person or a team. A command is narrow: one file with instructions, one terminal (WR-SEC-03). For whom is asked for when somebody needs it |
| D-4 | Whoever may call is not narrowed further, so B-3 says it plainly. It is the same trade as ADR-0018 made for questions |
| D-5 | The limit is lower than that for lines of mods and counts apart from it: a mod that writes much does not stop a teammate, and the other way round |
| D-6 | A terminal that is not open is not opened. Starting an agent for somebody else is more than a line |

## 5. Acceptance

| Id | Criterion | Covers | Level |
| --- | --- | --- | --- |
| AC-1 | `@all` names every reader in the room of a team and nobody in a room of two; `@all-hands` and `me@all` are no such word | E-1 | Unit |
| AC-2 | It is offered in the room of a team, first while nothing is typed and after a name that fits; it is found by "everyone" and by the word of the language, and is never offered in a room of two | E-2 | Component |
| AC-3 | `@all /review` calls the command of a reader and not that of its writer | E-3 | Unit |
| AC-4 | A command from before does not run by itself, and none without a terminal can be set to | B-1, B-2 | Unit, component |
| AC-5 | With the switch on, a message that comes is typed once, as one line, without a press; the notice has no word of it | B-4, B-6, B-10 | Component |
| AC-6 | Shared live, not open, without the file or above the limit: nothing is typed, and the card is there | B-8, B-9 | Component |
| AC-7 | While the agent works nothing is typed; when it is free, it goes | B-7 | Component |
| AC-8 | Turned off while a line waits, it does not go | B-11 | Component |
| AC-9 | A message that was there before the window does not go by itself | B-4 | Component |

## 6. Known gaps

- A reader with an older app gets no card for `@all`.
- The app has to be open. The local service runs no command by itself.
- Two computers of one owner, each with the switch on for a command of that name, both do the work.
- Whoever takes over a teammate's account can call such a command. What limits it is B-6 to B-9, the terminal's own questions before the agent changes something (WR-SEC-10), and turning the switch off.
