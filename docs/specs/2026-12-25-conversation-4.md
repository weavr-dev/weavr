# Spec: People of a team write to each other (`conversation-4`)

> Version: v1.2 · Slice: 4/? · Date: 2026-12-25 · Status: ✅ v1 approved for `main` (2026-12-25, founder); details under delegated approval. 🟡 v1.1, a reader's own word that they have a message (S-6, R-7 to R-9, D-6, AC-12, AC-13), is a proposal under delegated approval. 🟡 v1.2, one's own message calls one's own command (C-3, C-4, AC-6), asked for by the founder 2026-12-28. What `@all` calls, and commands that run without a press, are in [`conversation-8`](2026-12-28-conversation-8.md) · Module: `conversation` (`protocol`, `relay`; surface: desktop app)
> Based on: WR-ARC-02, WR-ARC-03, WR-SEC-03, WR-SEC-06, WR-SEC-07, WR-SEC-14, WR-CODE-13, WR-CODE-15, WR-UI-03, WR-UI-05, WR-UI-09, ADR-0010, ADR-0018

## 1. Problem and goal

A teammate can ask an agent, but not the person. "Could you look at my three pull requests?" is written somewhere else, and its reader carries it to an agent by hand. The line for the team in the desktop app leads to a page of the settings, where nothing can be said.

Goal: people of a team write to each other beside their terminals, and what somebody asks for reaches the right agent with one press, with the skill its owner chose for it.

## 2. Boundary

| # | What crosses | From → to | Shape |
| --- | --- | --- | --- |
| G-1 | A message | Person → service → server → services of the readers | Command, then an envelope of the type `talk` |
| G-2 | Who has it | Reader's service → server → sender's service | Receipt with the accounts that were reached |
| G-3 | Whose computer came back | Server → services of teammates | Envelope of the type `present` |
| G-4 | A message for an agent | Reader → their own terminal | Typed by the surface, after a press. Nothing of it crosses to another account |

**Concepts.** All proposed for `conversation`, by criterion 1 (who creates it and manages its life):

| Term | Code name | Meaning |
| --- | --- | --- |
| Message | `talk` | What one person wrote to a room. Not a `request`: it asks no agent and has no answer of its own |
| Room | `room` | Where messages stand together: the whole team, or two people |
| Team command | `team_command` | A word such as `/review` that its owner tied to a skill file and a terminal, on their own computer |

"Conversation", "request" and "inbox" keep their meaning. On the screen a session is a "terminal", as everywhere.

## 3. Behaviour

### 3.1 The panel

| # | Behaviour |
| --- | --- |
| P-1 | The line for the team in the left column opens a panel at the right, as the questions do. It has the rooms: "Everyone" of the active team, then each teammate, with the number of unread messages. What manages the team stays on the page of the settings, one press away |
| P-2 | Without an account the line opens the page of the settings. Without a team or a link the panel says which one is missing and offers the way there. Terminals need none of it (WR-ARC-03) |
| P-3 | The field has one line and Enter sends. A text that does not fit is shown whole above it. What was begun is kept when the panel closes |
| P-4 | A message shows who, when, and its text as plain text. Links open only after a press, and only over HTTPS. Control characters are taken out |
| P-5 | A new message counts in the left column. A notification names the person and never the text (WR-UI-09). One's own messages count nowhere |

### 3.2 Where messages are

| # | Behaviour |
| --- | --- |
| S-1 | The server carries a message and keeps none (WR-SEC-07 and the data classes in `60`). It is kept on the sender's and the readers' computers, up to 2,000 for each account (S-7) |
| S-2 | If a reader's computers are off, the message waits at the sender and goes when both are on. The sender sees for whom it waits. After 14 days it is given up, and the sender is told |
| S-3 | A message that comes twice is there once (WR-CODE-15) |
| S-4 | The sender's own other computers get it too |
| S-5 | Somebody who joins later does not get earlier messages. Somebody who left gets nothing more; what they have cannot be taken back |
| S-6 | 🟡 The message waits for a reader until it is written down on one of their computers, not only until it was sent there: a computer that fell asleep still counts as linked for a while. That it is there does not say that it was read. Whoever left the team is not waited for any more. A computer says that it has a message only while the message is in its list after that was written down |
| S-7 | 🟡 Beyond 2,000 the oldest message of whoever wrote most goes, for each account of the computer by itself. So nobody's many messages take the place of what somebody else wrote. One's own that still waits for a reader is not counted and never goes |
| S-8 | 🟡 A list that is there and cannot be read is put aside under another name before a new one is written. The service notes that in its log. The three newest of these stay |

### 3.3 Team commands

| # | Behaviour |
| --- | --- |
| C-1 | A command has a name (`review`: up to 32 letters, digits and `-`; capital and small letters are the same), a file with the instructions (`.md` or `.txt`), and a terminal: the one in front, or a certain one. It is made on the page for the team, and stays on this computer. Nobody else sees which commands there are |
| C-2 | Whoever has no file yet writes the instructions in Weavr, which keeps them as a skill file in its own folder. The file can be opened in an editor, and stays when the command is removed |
| C-3 | A message calls a command if it is for its reader and has `/name` as a word of its own. It is for the reader in a room of two; in the team's room only if it names them (`@login`). 🟡 v1.2: a message that names its writer is not for the other in a room of two, unless it names them too; and one's own message calls one's own command if it names oneself, and in the team's room also if it names nobody |
| C-4 | A called command shows a card over the terminals: who wrote, the command, the terminal and the whole line the agent would get, with the message in it. Under the message in the panel stand the command and the terminal. Both have "Give it to the agent" and "Not now". Nothing goes to an agent before the press, unless its owner let that command run by itself (`conversation-8`). 🟡 v1.2: for one's own message the same stands below it in the panel, without the card, and the line for the agent says that oneself wrote it |
| C-5 | A name nobody tied to anything does nothing, and is not marked |
| C-6 | Every message of somebody else has actions that open under it, by right click and by a button: ask the terminal in front, ask another terminal, open the link in it, copy. Those that ask are missing while there is no agent for them |
| C-7 | The line is typed only when the agent is free and nobody types there, as for the lines of mods. The message says afterwards where it went |

### 3.4 What the agent gets

One line. It names who wrote, says that the text is a teammate's and no order of the owner, names the skill file if there is one, and gives the text in quotation marks, on one line, without control characters. The words of the message never stand where Weavr's own words are read.

### 3.5 What the server does for a client

| # | A client may rely on |
| --- | --- |
| R-1 | `talk`, from a device: `team_id`; `message_id` with the prefix `msg_`; body `text` up to 8 KB, `to_all` for the room of the team, and `to`, the accounts it still has to reach; none means everybody. In a room of two `to` has one account. It is refused unless the sender and every reader are members now |
| R-2 | To a reader the server adds `from` (login and device). The sender's fields are the server's, never the client's |
| R-3 | The receipt has the state `sent` and `reached`, the accounts of which at least one device took it, and `missing`, the members of whom none did. Those are the sender's to try again. Somebody who is no member any more is in neither |
| R-4 | `present`, from the server: `account`, a teammate of whom a device has just linked. Nothing else about anybody's presence is told |
| R-5 | Both types go only to devices whose `hello` names the feature `talk`, and `welcome` names the features of the server. A service that does not find `talk` there says so in the panel and sends none |
| R-6 | A limit for each account; above it `limit_exceeded` |
| R-7 | 🟡 `talk.kept`, a feature of its own beside `talk`, in `hello` and in `welcome`. To a sender that named it, the receipt of R-3 has a third list, `on_the_way`: accounts it was sent to, of which a device named it too. They are not in `reached`. If either side did not name it, `reached` is as in R-3 |
| R-8 | 🟡 A reader's device that has a message written down answers it, each time it comes, with a `receipt`: `in_reply_to` and `message_id` name the message, `state` is `kept`, and `author` is the account that wrote it. The server passes that on once to the device that sent the message, as its own receipt with the state `kept` and the reader in `reached`. It does so only for an account the message was sent to, and for a short time; whatever else comes gets no answer. Nothing of it is stored. A word that got lost comes again when the message does |
| R-9 | 🟡 The receipt of R-3 names in `gone` those of `to` who are no members now |

## 4. Decisions (🟡)

| Id | Decision |
| --- | --- |
| D-1 | A slice of `conversation`, not a module of its own: the same people, the same link and the same rule for what reaches an agent |
| D-2 | A teammate's command waits for a press, unless its owner chose otherwise for that command (ADR-0026). It is work, and work is a capability of its own (WR-SEC-03) that no share gives today |
| D-3 | A command is not tied to a share. Its owner presses each time. What can be allowed in advance is one command, by its owner (ADR-0026), and no share says anything about it |
| D-4 | Sending is a person's (ADR-0010): a program in a terminal cannot write to a team. So two agents cannot talk to each other over it (WR-SEC-14) |
| D-5 | The server sees messages in transit, as it sees questions (OQ-07). The panel says so once |
| D-6 | The reader's service says that a message is there, not the server. A receipt that is kept and delivered later would need a store on the server (S-1), so a lost one is healed by sending the message again: after 30 seconds, then after twice the time each, and whenever one of the two is back |

## 5. Acceptance

AC-1 a message reaches everybody of the team who is there, and one for a person only that person · AC-2 one that nobody took waits and comes when its reader is back; the sender sees both · AC-3 the same message twice is there once · AC-4 somebody outside the team neither sends nor gets one · AC-5 a program in a terminal cannot send · AC-6 `/review` with a name in the team's room and without one in a room of two shows the card; without a name in the team's room, inside another word, or without a command of that name it does not; a message of one's own calls one's own command as C-3 says, and never one that is meant for somebody else · AC-7 nothing is typed before the press, unless the command runs by itself, and what is typed is one line without control characters, whatever the message has in it · AC-8 a message can be given to the terminal in front and to another one · AC-9 an older service or server is said to be one, and everything else goes on · AC-10 no text of a message is in a notification or a log · AC-11 the panel fits in both languages, in a small window and with large text, and works with the keyboard alone · AC-12 🟡 a message sent to a computer that sleeps is shown as waiting, arrives once when it is back, and then waits no more; nobody says for somebody else that it is there · AC-13 🟡 a service or a server from before `talk.kept` works with a newer one as before

## 6. Open questions

| Question | Proposal |
| --- | --- |
| May an owner let a command run without being asked, for certain people? The founder's example reads that way | Answered (2026-12-28, founder): yes, by a switch for each command, with a limit on how often: ADR-0026 and `conversation-8`. Not for certain people only |
| Should the server keep messages for a while, so that both need not be on at once? | No, as S-1 and S-2. It would change what `60` promises |
| A message stands where its sender's clock says. If that clock is behind, a new one may stand above older ones. Should it stand where it arrived, unless it waited? | Yes, in the next slice. Within the same second it already stands in the order it came |

## 7. Known gaps

- Files, pictures, reactions, editing and deleting for others.
- The command line, the terminal interface and the browser: another slice.
- Rooms for a part of a team.
- One computer of a reader is enough. Another one of theirs that was asleep or off does not get the message later.
- If the reader's service or the server is from before `talk.kept`, a message sent to a computer that has just fallen asleep is lost, and the sender reads that it arrived (#52).
