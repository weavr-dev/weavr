# Spec: Names, commands and emojis while writing to the team (`conversation-5`)

> Version: v1.1 · Slice: 5/? · Date: 2026-12-26 · Status: 🟡 asked for by the founder (2026-12-26); details under delegated approval. v1.1, one's own commands in the list (W-2, W-6, D-1), asked for 2026-12-28 · Module: `conversation` (`protocol`, `relay`; surface: desktop app)
> Based on: WR-ARC-02, WR-ARC-03, WR-SEC-03, WR-SEC-06, WR-SEC-07, WR-CODE-13, WR-CODE-15, WR-UI-03, WR-UI-05, WR-UI-09, ADR-0010

## 1. Problem and goal

People of a team can write to each other ([`conversation-4`](2026-12-25-conversation-4.md)), but the field is one bare line. Nobody finds out that `@name` addresses somebody, or that a teammate has a command such as `/review`: it has to be told somewhere else. The messages stand below each other as plain rows.

Goal: whoever types `@`, `/` or `:` sees what fits and picks it, and a conversation can be read at a glance.

## 2. Boundary

| # | What crosses | From → to | Shape |
| --- | --- | --- | --- |
| G-1 | The names of the commands a person shows | Surface → their service | Command |
| G-2 | The same names | Service → server → services of teammates | Envelope of the type `talk_commands` |
| G-3 | The names teammates show | Service → surface | Part of the list of messages |

No new concept: a team command (`team_command`) stays its owner's, on their computer. Only its name can be shown.

## 3. Behaviour

### 3.1 While writing

| # | Behaviour |
| --- | --- |
| W-1 | `@` at the beginning of a word opens the people of the room's team, without oneself, those whose name begins with what was typed first. The one that is picked is written as `@login` with a space after it |
| W-2 | `/` at the beginning of a word opens the commands that readers of the room show, each with its owner, and after them one's own, marked as one's own, whether teammates see them or not. In a room of two the readers' are that person's. In the room of a team, picking one also names its owner before it unless the message does already, since only then it calls anything. One's own names its owner in every room. So of two with the same name the one that was picked is called, and no other |
| W-3 | `:` at the beginning of a word and two letters open emojis by their names. A button opens them all, by kind, with a search and the ones used last. The names are in the language of the app, and the English ones always fit too |
| W-4 | While something can be picked: ↑ and ↓ choose, Enter and Tab take it, Escape closes the list and keeps the text. Enter sends only when no list is open. The list closes when nothing fits any more. A click picks, too |
| W-5 | Buttons for `@`, `/` and the emojis stand below the field, so nobody has to know the signs. Each writes its sign at the cursor and opens its list |
| W-6 | If nobody shows a command and there is none of one's own, `/` says so in one line and leads to the page where one's own are made |
| W-7 | The field grows with the text up to six rows. Shift+Enter begins a new row, Enter sends (P-3 of the slice before had one row) |

### 3.2 How a conversation looks

| # | Behaviour |
| --- | --- |
| L-1 | Each person has a circle with the first letter of their name, in a colour that stays theirs. What one person writes within five minutes stands below one head. A line names each new day |
| L-2 | A name addressed with `@` and a command that somebody shows are set off in the text. One's own name is set off more strongly, and so is the message that has it |
| L-3 | A message of up to three emojis and nothing else is drawn larger |
| L-4 | None of it changes what a message is: somebody else's text, which does nothing by itself |

### 3.3 Which names teammates see

| # | Behaviour |
| --- | --- |
| N-1 | Each command has a switch "Teammates see its name". It is on for a new one, and the form says what is seen. For a command made before this slice it is off, since it was made under the promise that nobody sees it; the list says so and one press shows it |
| N-2 | Teammates see the name only, never the file, the instructions or the terminal |
| N-3 | A name that is shown allows nothing. What calls a command and what happens then stay as they are: its owner presses, or nothing goes to an agent |
| N-4 | The server carries the names and keeps none (WR-SEC-07). A reader's computer keeps the last ones it heard, so that a list is there while their owner is away. It forgets those of a computer it has not heard of for 30 days |
| N-5 | A command that is removed or no longer shown leaves the lists of teammates at once, or when their computer is linked again |

### 3.4 What the server does for a client

| # | A client may rely on |
| --- | --- |
| R-1 | `talk.commands`, a feature of its own beside `talk`, in `hello` and in `welcome`. Without it on either side nothing below is sent |
| R-2 | `talk_commands`, from a device: body `names`, up to 50, each up to 32 letters `a`–`z` in either case, digits and `-`; and `to`, one account, or nothing for every teammate. The names are all that this computer shows now; an empty list is allowed and means none |
| R-3 | It reaches the linked devices that named the feature, of accounts that share a team with the sender now. The sender is the server's word, never the client's. Nothing is answered when it was carried. What is malformed is refused with `invalid_envelope`; above a limit for each account it is refused with `limit_exceeded` |
| R-4 | A service sends its names when it is linked, when they change, and to an account of which `present` says that it is back. What comes replaces everything known of that device of that account |

## 4. Decisions (🟡)

| Id | Decision |
| --- | --- |
| D-1 | A list shows the readers' commands and one's own. v1 left one's own out, because a message called only the command of whoever read it. Somebody who had made one then read that there is none. So one's own message can call it now (C-3 of the slice before), and the offer leads somewhere |
| D-2 | This ends "nobody else sees which commands there are" (C-1 of the slice before) for names whose owner shows them. The founder asked for it: a command that nobody knows of is not used |
| D-3 | A type of its own instead of a field in a message: whoever has not written yet has commands, too, and a message stays as it is for older clients |
| D-4 | Setting the names is a person's, as writing is (ADR-0010) |
| D-5 | Emojis are characters of the text. Those that are joined out of several with a joining sign are not offered: the cleaning of texts takes the sign out, because it can hide things, and the parts would stand alone |

## 5. Acceptance

AC-1 with a list open, Enter and Tab pick and send nothing; after Escape Enter sends · AC-2 what is picked after `@` is recognised as naming that person, for every login, and in an address such as `me@example` no list opens · AC-3 a command picked in the room of a team calls it at its owner, also if the message named nobody before · AC-4 names reach teammates and nobody else, and an account that left the team gets none · AC-5 the file, the instructions and the terminal of a command are in no envelope · AC-6 a command from before is not shown until its owner turns it on · AC-7 a removed command leaves a teammate's list, also if their computer was off meanwhile · AC-8 with an older service or server everything else works, and `/` offers nothing instead of something wrong · AC-9 a program in a terminal cannot set the names · AC-10 a text of six rows and an emoji go through the server and stand at the reader as they were written; the cursor never stands inside a sign · AC-11 lists, buttons and picked rows are said by a screen reader, and everything can be done without a mouse

## 6. Known gaps

- Reactions to a message, files, pictures, editing and deleting.
- Emojis joined out of several signs (families, professions, some flags) fall apart into their parts.
- The command line, the terminal interface and the browser show no messages yet.
- What a command does is told by its name alone.
