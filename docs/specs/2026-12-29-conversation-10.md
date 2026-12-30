# Spec: What teammates write to each other is encrypted between their computers (`conversation-10`)

> Version: v2 · Slice: 10/? · Date: 2026-12-29 · Status: 🟡 v2 after one review; goal and the points marked ✅ decided by the founder (2026-12-29), details under delegated approval · Module: `conversation` (with `identity`, `protocol`, `relay`; surface: desktop app) · Step: B4
> Knowledge base: ADR-0028 · WR-PRD-01 · WR-ARC-02 · WR-SEC-03, WR-SEC-04, WR-SEC-06, WR-SEC-07, WR-SEC-14 · WR-CODE-13 – WR-CODE-18 · WR-UI-05, WR-UI-09 · ADR-0010, ADR-0023, ADR-0026 · threats 4, 5, 7, 22 · OQ-07

**Labels:** ✅ a decision, with its date · 🟡 a proposal of this spec, becomes ✅ when approved. What has no label is 🟡.

**In short:** Every computer makes a key of its own. A message leaves it locked for the computers of its readers, and shows them which computer wrote it. The server passes it on. A team has nothing to set up. Why it is done this way, the later slices and what a server that was taken over can still do stand in ADR-0028. This is the first slice.

The relay is a separate, closed service; only its protocol is described here.

## 1. Module boundary

### 1.1 Concepts owned

| Concept (code name) | According to `01` | Reason |
| --- | --- | --- |
| Sealed message (`sealed`) | New · proposed owner `protocol` | A form of the envelope's body |
| Team key (`team_key`) | New · proposed owner `identity` | It is made with the registration of a computer (criterion 1) |
| Known computers (`known_computers`) | New · proposed owner `identity` | The list, on this computer, of people's computers and their keys. Alternative `team`: it runs on the server, which is what this list guards against |
| Introduction (`introduction`) | New · proposed owner `identity` | A computer's word about the other computers of its account |

### 1.2 Boundary crossings

| # | Step in the flow | From → to | What | Shape |
| --- | --- | --- | --- | --- |
| G-1 | A computer links | `relay` → `identity` | Its public key goes out, those of teammates come in | Extension point (`EnvelopeHandler`) |
| G-2 | A message is sent or arrives | `conversation` → `identity` | Lock it for these people; open it, and say who wrote it | Query |
| G-3 | It is carried | `conversation` → `relay` | Sealed envelope | Command (`Link.send`) |
| G-4 | A person confirms a computer | surface → `identity` | Which one, or a code | Command |

G-2 needs a row in `13`: `conversation` knows `identity`. It makes no cycle.

### 1.3 Interfaces

| Interface | Shape | Meaning |
| --- | --- | --- |
| `Keys.seal`, `Keys.open` | Query | The private key never leaves `identity` |
| `Keys.computers`, `Keys.confirm`, `Keys.show_code`, `Keys.enter_code` | Query, commands | Section 3.2 |
| `Keys.take` | Command | What another computer sent for `identity` |
| `identity.computer.changed` | Event | For surfaces, and for messages that wait |
| `identity.note.due` | Event | Something for another computer. `conversation` carries it, because `identity` may not know `relay` |

Expected: `Link.send` and `EnvelopeHandler` of `relay`.

## 2. Problem, goal and scope

**Problem.** Messages between teammates are encrypted to the server and from it, but not for the server ([`60`](../kb/60-security.md), threat 4).

**Goal** (✅ 2026-12-29, decided by: founder). The server can neither read a message of a team nor write one in somebody's name. It works by itself, and whoever wants more certainty can get it.

**In scope.** Messages in every room, `@all` and commands in them; keys; new computers; comparing; moving over from today.

**Out of scope.** The later slices of ADR-0028; encrypting what a computer keeps on its own disk; hiding who writes to whom.

## 3. Behaviour

### 3.1 Keys

| # | Behaviour |
| --- | --- |
| K-1 | A computer makes one team key for each registration, without a question. The private key is only in the secure store. If it cannot be read, messages wait and the panel says why. If it is gone while the login is still there, no second one is made: the panel asks for a new login. That login makes a new registration, also where the server still accepts the one before; the list stays. A key that can be read again is named on a new link |
| K-2 | The key is deleted when its person logs out or removes the account here, and by K-3. That the server no longer accepts this computer deletes neither the key nor the list of K-4: it only means that a login is needed |
| K-3 | **A new login on the same computer.** The order is: the login is confirmed; its credential and its new key are stored; the earlier key introduces the new one (N-5, without a code, since both are here) and that is written down; only then the earlier key is deleted. The list of K-4 notes the earlier registration until then, so its key is found also when nothing else here knows that login any more. Neither key nor list goes when a login merely begins. If the service stops on the way, the next start goes on. 🟡 It has introduced the new one once every computer that gets messages from this account has confirmed it, and at the latest after 14 days, as long as a message waits; whoever was away longer sees a new computer (N-3), unless another one of the account told them meanwhile |
| K-4 | **The list of known computers belongs to the account and stays,** as its messages do: over a logout, a new login, a removal and a switch. It has nothing confidential in it. One file has a part for each account, so a switch moves nothing |
| K-5 | Where nothing that outlasts a restart was given the login of this registration, no key is made. That computer goes on as in 3.5 without a key, and says so. On Linux the keyring of the desktop lasts and that of the kernel does not (ADR-0029). One that was used and is locked or silent now is not "none": K-1 holds. If the login is given to a lasting store later on, the key is made then, and named on a new link |

### 3.2 Which computers are known

A computer on the list is known in one of these ways:

| Way | How it came about | Gets messages | May introduce and remove others of its account |
| --- | --- | --- | --- |
| From first sight | N-1, N-2 | Yes | Yes |
| By a code | N-5 at home, N-6 with a teammate | Yes | Yes |
| Introduced | N-5, by a computer that may | Yes | Yes |
| By a press | N-4 | Yes | **No** |
| Not confirmed | N-3 | No | No |
| Gone | N-7 | No | No |

| # | Behaviour |
| --- | --- |
| N-1 | **First sight.** Where there is no list for an account yet, and none by N-13, everybody in its teams and their computers are taken as the server names them. So are one's own other computers; a line names each of these for two weeks, or until it is compared or taken out, and teammates are not told of them before they were joined by a code (N-5). 🟡 The first day ends ten minutes after the list began, or with the link if that is sooner; whoever is named later is new (N-2, N-3). For a computer without a key it lasts until its key comes, at the longest until the last day (3.5); that holds also for a second computer of somebody whose key is known, and no line says it. Where a login under another name comes in the place of one that was here, that is a first day too, and a line says so |
| N-2 | **Somebody new** in a team is taken in the same way, and its room says so. 🟡 So is the first computer of somebody who is on the list and never had one there: they accepted an invite in the browser, and installed Weavr later. Not of whoever had one that is gone, not confirmed or left the list, nor of an account with the login of somebody else |
| N-3 | **A new computer of somebody known is not confirmed,** also if that person had left the team. Nor is one whose first key comes after the last day (3.5), nor anybody of another account that comes with a login that is known already. It gets no message. What it writes is not shown, not kept and not confirmed; the room has one line that says who it seems to be. Its messages wait at their writer and come once it is confirmed: this computer then begins a new link, by which the server tells the writer that somebody is here |
| N-4 | **By a press** (✅ 2026-12-29, decided by: founder). "It is elif" is offered only if the server names no other computer of elif that may introduce the new one. If there is one, the line says that elif can confirm it there. A server could stop naming that one so that the press is offered; then the room says that it is no longer named, and that is a reason to call. A press believes the server for the key; a code does not |
| N-5 | **One's own new computer.** The earlier ones ask "Is it yours?". The new one shows a code of 16 characters, and its owner types it into an earlier one. That one then introduces it to the computers of all teammates; for whoever is away the word waits, as a message does. The new one gets the earlier one's list right after the code, once. Before that it gets none of one's messages. 🟡 The list has whom the earlier one knows, and nobody whom it knows by a press alone or not for sure. 🟡 **Which of the two shows the code does not matter:** each gives the other its list, and only one that joins takes it. A computer joins from its login on, for 14 days by its own clock, if its list began with that login and not with one before (N-13). It does not any more once another one of the account knows it or was compared with it, or the server names no other one there. 🟡 **A list makes nothing better that stands here.** It adds people whom nobody named here so far. A key, a name or a computer that it has otherwise than the server said is not put right by it: nothing goes there, and a line says so, until people have compared. Nobody who is not confirmed becomes known by it. A computer that logs in again on a list from before, or is asked later than after 14 days, is compared as well and gets no list: people whom it has not met yet may have to be confirmed there. 🟡 A list that is not taken is compared all the same: another key in it than the one that stands here stops what goes to that computer, as if it were taken; another login counts only within those 14 days |
| N-6 | **Comparing** with a teammate: one computer shows a code, its owner reads it out on a call, the other types it. The two computers compare their keys, not the people. It covers these two and computers that one of them introduced, not others from first sight |
| N-7 | **Removing.** Whoever takes one of their computers out of the account has it told to all teammates' computers at once, by the computer at which they do it, and the room says so. 🟡 It is gone there with the press, also if the server does not list it, whatever the server answers or does not answer; the answer changes only what its person reads (`removed_here_only`). It counts even if the server goes on naming that computer, and over a restart. 🟡 A computer keeps the name under which it was first known here. Where the server has another one now, surfaces show both, and the question before the removal says both names and since when the computer is known. If two computers remove each other, in whatever order, both are not confirmed. Only comparing by a code brings one back |
| N-8 | An introduction or a removal counts only from a computer that may (table above), for its own account, and if it is newer than the last one from there. The earlier key of K-3 may introduce its successor also after the server stopped naming it. 🟡 In one's own account it gives no more than its writer has: whom a computer from first sight introduces is known from first sight too, reads along, and is not told to teammates (N-1), also over several steps. 🟡 Whose a computer is, the server's first word of it says: one that only an introduction or a removal gave to somebody gives way when the server names it for somebody else, for whom N-2 and N-3 hold then. 🟡 Each person has room on the list for 100 known computers, 100 that are not confirmed and 100 that are gone. What does not fit is left out for this person alone; an introduction that names more is refused as a whole. The first to go are removed ones that were never seen here, and those that were not named for the longest time; a new one that only the server names takes the place of no known one. That somebody had a key stays noted (3.5). A computer on the list can always be removed |
| N-9 | A computer that the server no longer names gets nothing more, and the room says so |
| N-10 | **Another key for a computer that is known is never taken.** Nothing goes to that computer, and the room says so |
| N-11 | The login of a person is that of the list, wherever a surface shows one to write to or beside a message; what the server calls them otherwise stands beside it, and the room says so. One that is not 1 to 39 letters, digits, `-` or `_` is not taken. 🟡 Once a list has begun, nobody writes alone to an account that is not on it. The surface sends the login that it showed along with a message to one person; where the list has another one there, the message is refused, also if the list came only afterwards |
| N-12 | Only a person confirms, compares and removes, at a computer (ADR-0010): no program in a terminal, no phone, no browser |
| N-13 | 🟡 **Another account with the same login on this computer.** Where an account has no list yet, but another account of the same server and login has one here (capital and small letters are the same), it goes on with that list instead of a first day, and the app can say so. Whoever was known stays so with the first key, and the account's own other computers are not confirmed. The earlier account keeps its own part and its key; on the new list it is somebody else with this login, not confirmed. Where several lists fit, the least trust in any of them counts. 🟡 That is settled when a link begins, before the server has said anything |
| N-14 | 🟡 The server finds people by their login. Where it is to do something for a person of the list whom it calls something else now, the surface shows both names before the yes, and sends that second one. A login that the server has for somebody else now, or that two people have, is refused |

### 3.3 Messages

| # | Behaviour |
| --- | --- |
| M-1 | A message is locked for every computer of its readers and of its writer that gets messages. The room, the times and the text are inside |
| M-2 | It is locked anew each time it is sent. One that waited reaches a computer that was confirmed meanwhile. Who joins the team later is no reader of it |
| M-3 | A reader's computer opens it with the key that the list has for the writer's computer. Who wrote is taken from the list, room and times from inside, never from what the server adds. A message to one person has to name this account as its reader, or come from another computer of this account. 🟡 One to everybody has to come from somebody whom the server last named in that team; otherwise it is not taken and waits at its writer. 🟡 A message can be faster than the list that names its writer's computer, or its key. It is then kept as it came, locked and in memory only: at most 100 of them, for ten minutes, and where there are more, the first one goes of the computer that has most. With the next list it goes through everything a message goes through that comes then; that the server names a key opens nothing by itself. Of a computer that waits for a confirmation nothing is kept (N-3). A teammate's message is confirmed only once it is written down, so it comes again if this computer ends before that |
| M-4 | What cannot be opened or breaks M-3 is not shown and not confirmed. The room says so at most once an hour for each person. Such a line goes after a day, and what is said of clocks or of something that was not locked as soon as a locked message of that person is taken. That somebody is new, has another login or a computer that the server no longer names is said for two weeks. 🟡 Another login is news once: as long as the server says the same one, nothing is said again |
| M-5 | Inside stand the time it was written, which decides its place, and the time it was locked. One locked more than a day after this computer's clock, or more than four days before it, is not taken, and the room says that the clocks differ. It comes again when it is sent again. An id is remembered for 20 days, longer than one could still be taken, so no message is there twice. 🟡 Four days and 20 instead of one and 16: [`conversation-12`](2026-12-30-conversation-12.md) L-1, L-2 |
| M-6 | Only a note of a reader's computer makes "arrived". It goes out only for a message that found its place there ([`conversation-4`](2026-12-25-conversation-4.md) S-6, S-7). What the server says about it decides whom to try again, and nothing else. Whoever the server names as no longer in the team is shown as that, not as reached |
| M-7 | That a message is missing is seen by its writer: it waits. Its reader is not told of gaps, because a second computer that was off rightly misses some |
| M-8 | **A command runs by itself (ADR-0026) only for a computer, with its key, whose card its owner has pressed "Give it to the agent" on here before.** Until then each call shows the card. This holds for one's own other computers too, and anew after a new login there. What is not locked never runs by itself. What is written at this computer, or on a phone through it, stays as it is. 🟡 A message that came more than an hour after it was written shows the card, whoever wrote it (`conversation-12` L-3) |
| M-9 | More than 100 reading computers: the message is refused |

### 3.4 Phone, browser, notices

- A phone or browser shows and writes messages through its owner's own computer ([`conversation-9`](2026-12-29-conversation-9.md)). That computer locks and opens; they need no team key and no newer version. A message whose readers have all left reads there as given up. A phone in the list of an account is no reader. 🟡 The phone has no words for what is not locked yet, and the service has no language: the sign 🔓 stands before the text of such a message, and behind the name of a room to which one would go so. Whoever is not on the list yet is not among the people for a phone.
- A notification for a person's phone has no text and no name ([`notify-1`](2026-12-28-notify-1.md)). One on the computer names the person of the list, as M-3.

### 3.5 Moving over

**The last day** of messages that are not locked is two weeks after the first release that locks them (✅ two weeks: 2026-12-29, decided by: founder). It stands in the program, which refuses them afterwards without an update, so nobody can prolong it by holding releases back.

| | Until the last day | Afterwards |
| --- | --- | --- |
| No computer of a reader has a key | As before, readable for the server. The field says so before sending | It waits until one has a key |
| One of them has a key | Locked for those that have one, nothing for the others | The same |
| 🟡 It comes from a new computer without a key, and no key of this person was ever known here | Shown with a mark, and nobody is asked about that computer: it is one more login on a system that keeps none, or an older Weavr | Refused, with a line |
| Something not locked comes from a person without a known key | Shown with a mark, under the login of the list. 🟡 From an account that is not on the list, once one has begun: not shown | Refused, with a line |
| It comes from a person with one | Refused, with a line | The same |
| A computer that was known without a key gets one | Taken as it is | N-3, with words of its own |
| The server does not name `sealed.1` | As the first row, if that reader is on the list and no key of theirs is known, or if nobody was ever named here to this person; otherwise it waits | It waits |

- **A computer that cannot keep a key (K-5)** takes what is not locked from everybody until the last day, with the mark, and never lets it start a command: nothing else can reach it. Only its own system decides that it is one, never the server, and not a store that does not answer or a key that is lost.
- What is written there goes unlocked to everybody until the last day. If the same person has another computer with a key, everybody would refuse it, so it waits.
- What comes unlocked in the name of one's own account is not shown and gets no line: it is one's own message to somebody without a key, and the locked copy is beside it. That copy goes to one's own other computers also where no reader gets a box.
- 🟡 **What was named once counts on every later link.** Whether anybody was ever named here is asked of the lists of all accounts with this server and login (N-13), not of the link that stands. A second person with a login that is known already gets nothing unlocked, also without a computer.
- So **once a key of a person is known, nothing goes to them or comes from them unlocked,** whatever a setting or the server says. An older second computer of theirs is silent until it is updated.

**How the day is set.** The pull request that opens the feature for releases writes it into one place in the source: the planned day of the release and fourteen days. A build with the feature and without a day fails. The check before a release refuses the first one if fewer than ten days are left, or 🟡 more than 21, which would be a wrong month or year. A later release has the same day, or an earlier one that is not over yet; a later one is refused. 🟡 Once the day is over it stays in the source as it was. It stands there once, comments included. Only the service knows the day; surfaces show what it says.

**Which clock counts.** It is over when the latest of these is past the last day: the computer's clock, the server's time in `welcome`, the day the program was built, and the time inside a message that was taken. Once over, that is written down and stays. So a clock that is behind does not keep the old way open. One that is ahead ends it early, which is less convenient and not less safe.

## 4. Contract

### 4.1 The lock

[Noise, revision 34](https://noiseprotocol.org/noise_rev34.html), AES-256-GCM and SHA-256, all from crates that are here.

| Part | What it is |
| --- | --- |
| **Box**, one for each reading computer | One message of `Noise_K_25519_AESGCM_SHA256` from the writer's team key to the reader's. 112 bytes |
| Its prologue | UTF-8, joined by `\n`, none at the end: `weavr-team/1` · purpose (`talk`, `note`) · team id, or `-` · account and device of the writer · account and device of the reader · message id |
| What is in the box of a message | The key of the content (32 random bytes, for one sending only) and the SHA-256 of the locked content |
| **Content** | AES-256-GCM with that key, a nonce of 12 zero bytes, no additional data. Inside: a line of JSON (`to_all`, or `to` with one account; `written_at`, `locked_at`), `\n`, the text |
| **Note** | A box that holds a JSON message itself: `kept` (`message_id`, of a message or a note); `introduction` (`n`, a number that rises; `here[]` with `device`, `name`, `key`; `gone[]`); `known` (`people[]` as in `computers`), once from the computer of the same account that was just compared, within five minutes; whoever does not join confirms it and takes nothing (N-5) |
| **Check** | The three messages of `Noise_XXpsk0_25519_AESGCM_SHA256`. The pre-shared key is the SHA-256 of `weavr-team/1 code`, `\n` and the 16 characters; the prologue has the purpose `check` and account and device of both, the one that types first. The lasting keys in it are the team keys, and each side compares the one it received with its list. A code lives five minutes, for five attempts and one success, as in [`remote-1`](2026-12-22-remote-1.md) |

A public key with which every exchange gives zero is refused: when it is published, when it is learnt, when locking and when opening. Another version of the lock has another name in the prologue; a program takes the names it knows, not a list from the server.

### 4.2 Envelopes

Both sides name the feature `sealed.1` in `hello` and `welcome`. The types are new (WR-CODE-18); `talk` stays as it is for the time of 3.5.

| Envelope | Direction | Body |
| --- | --- | --- |
| `hello` | Device → server | New field `team_key`, the public key |
| `computers` | Server → device | For one team, or for the own account: `people[]` with `account`, `login`, `computers[]` (`device`, `name`, `key` or `null`); `more`. After `welcome` and at each change, always the whole |
| `sealed_talk` | Device → server | `to` (accounts, always named), `content`, `boxes[]` (`device`, `box`) |
| `sealed_talk` | Server → reader | `content`, and the one `box` of this computer |
| `key_check` | Device → server → device | `device`, `step` (1 to 3), `data` |
| `sealed_note` | Device → server → device | `device`, `box`; `by`, the earlier registration, only for K-3 |

Whoever types a code does not know at which computer it is shown. So their computer begins a check with each of the other's that is linked; one that shows no code does not answer, and only the one that shows it counts attempts.

**A client may rely on:**

| # | |
| --- | --- |
| R-1 | The server carries all this and keeps none, except the public key of each computer |
| R-2 | A message goes only between people who are in that team now; a note or a check only between computers of one account or of teammates; to each computer only its own box |
| R-3 | A box for a computer that belongs neither to an account in `to` nor to the writer, now, is dropped alone; the others are passed on. A message of which no box is left is answered with the receipt, like one whose readers are gone, and never with an error that would end it for good: its writer locks it again for whoever has not confirmed |
| R-4 | The first key of a computer stays. Another one is not taken; the link goes on, and `computers` names the first |
| R-5 | A `computers` that could not be delivered is sent again; a client does not work with an old one until its next link |
| R-6 | The receipt is that of [`conversation-4`](2026-12-25-conversation-4.md): `sent`, with `on_the_way`, `missing` and `gone`. It tells what was passed on |
| R-7 | The limit for notes is not lower than that for the messages they answer; what is above a limit goes at a later turn |

### 4.3 Limits and errors

Text 8 KiB, as before, checked at both ends. 100 boxes, so that an envelope stays below 64 KiB. A note 16 KiB; a longer list goes in several.

| Code | When |
| --- | --- |
| `key_unreadable` | The secure store does not answer |
| `key_lost` | It has no key for this registration any more: log in again |
| `list_unreadable` | The list of known computers cannot be read, so nobody can tell who has a key: messages wait, and nobody is confirmed |
| `not_sent_here`, `no_key_here` | This computer cannot keep a key: its person has another one that does; the last day is over |
| `server_too_old` | The server does not name `sealed.1`, and a key is known |
| `not_confirmed` | All computers of this person wait for a confirmation |
| `reader_too_old` | After the last day: this person has no computer with a key |
| `too_many_computers` | M-9 |
| `person_not_known` | 🟡 A message to one person who is not on the list yet (N-11) |
| `other_person` | 🟡 The list has another login for whom it is than the one that was shown (N-11) |
| `login_changed` | 🟡 A login that does not say to the server whom somebody means here (N-14) |
| `computer_not_confirmable` | 🟡 A press for a computer for which none is offered (N-4) |
| `code_not_accepted` | 🟡 No computer took the code within ten seconds |
| `nobody_to_compare` | 🟡 No computer is there that could take a code |
| `key_not_kept` | 🟡 A code at a system that keeps no key (K-5) |
| `removed_here_only` | 🟡 A computer was taken out here and teammates are told, but the server did not do it (N-7) |

### 4.4 Between the service and its surfaces

The service decides what a message may start.

| Part | New |
| --- | --- |
| Request for the messages | `sealed`: this surface knows what follows |
| A message | `account`, who wrote it, from the list of known people and never from what the server adds; `locked`; `may_run` (M-8); `left[]`, readers who are no longer in the team |
| The list | `lines[]`: which case of section 5, the person, the computer's name. 🟡 `own_logins[]`: other logins by which teammates know the person of this computer, none of them somebody else's. `@name` and a command are for this person also under one of these |
| 🟡 `TalkSend` | `login`: under which the surface showed the one person it is for |
| 🟡 A member of a team | `login` is that of the list; `called`: what the server calls them now, if that differs, or `called_is_another` where it is the login of somebody else here; `known: false`: not on the list yet |
| `TalkGiven` (`message`, `account`) | The owner has pressed "Give it to the agent" for it. The account of its writer goes with it, because two people's messages can have the same id. Where the service does not know it, it is absent, and the press counts only for that one message |
| `Computers`, `ComputerConfirm`, `CodeShow`, `CodeEnter` | Section 3.2. 🟡 Of each computer also `before`, its first name if the server has another one now, and `since_ms`, since when it is on the list |

An app that does not send `sealed` cannot tell what may run. It does not get messages that have a word beginning with `/` and may not run; it gets them once it is updated. A newer app beside an older service works as before: `may_run` is then absent, which says that the service does not decide it, and only `false` shows the card.

## 5. Commands and screens

- `weavr team computers [--json]`: the people of the team, their computers, and in which way of 3.2 each is known.
- `weavr team confirm @elif`, with the name of the computer if several wait; `weavr team compare @elif` shows a code, with `--enter` it takes one; `weavr devices confirm "Laptop"` takes the code that the laptop shows; 🟡 `weavr devices code` shows it there, says where to type it, and waits until it was taken, used up or over; `weavr devices remove` as before, with N-7. All are refused inside a session with `3`.
- **App:** a line in the room for each case, with its button. Settings → Team has the list. The terminal interface has none of it in this slice.

| Case | What people read |
| --- | --- |
| Not locked, until the last day | Not encrypted for mert: Weavr is old there, or cannot keep a key. |
| 🟡 The same for everybody: the server does not name `sealed.1`, and nobody was ever named here | Not encrypted: Weavr's server cannot do that yet. |
| The same at this computer (K-5) | Not encrypted: this computer does not keep a key over a restart. |
| The same, and one's own account has a computer with a key | What you write here is not sent: this computer does not keep a key over a restart. Use your other computer. |
| The same, afterwards | Nothing can be sent or received here: this computer does not keep a key over a restart. Use another computer. |
| Not locked, afterwards | mert cannot get this yet: Weavr is old there, or cannot keep a key. |
| Refused, as not locked | mert wrote something that was not encrypted. It is not shown. Weavr has to be updated there. |
| Somebody new | mert is new in the team. |
| A new computer, and elif has another | elif has a new computer: Laptop. elif can confirm it at Desktop. |
| A new computer, and elif has no other | Somebody writes as elif from a new computer: Laptop. Call elif and ask. [It is elif] [Compare by a code] |
| A first key after the last day | Weavr was updated at mert's computer Desktop. Call mert and ask. [It is mert] [Compare by a code] |
| Another account with a known login | Another account calls itself elif. Call elif and ask. [It is elif] [Compare by a code] |
| Another login of a known account | elif is now called elif-k. |
| A computer was removed | elif has removed the computer Laptop. |
| The server no longer names one | elif's computer Desktop is no longer in the server's list. |
| One's own new computer | A new computer is logged in to your account: Laptop. Is it yours? [Yes, type its code] [Log it out] |
| At that computer | Type this code at one of your other computers, and messages come here too: 7K3M-Q2XV-9TBD-H4NE |
| Compared | This computer and elif's Desktop were compared by a code. |
| 🟡 The code shown here was used up by five wrong ones | This code does not work any more. |
| 🟡 N-13 | This account came with another number. The people known here stayed known. Your other computers have to be confirmed anew. |
| 🟡 One's own other computer, from first sight | Your account also has the computer “Laptop”, and it gets your messages. If it is not yours, log it out. |
| 🟡 A first day in the place of a known account | This computer knows nobody yet under this account: the computers of your teammates are taken as the server names them now. |
| 🟡 Taken out here, and not by the server | “Laptop” gets no more messages from here, and your teammates' computers are told so. But the server did not log it out of your account. |
| Another key | The key of elif's computer Desktop is not the one we know. Nothing is sent there. Tell elif, not in Weavr. |
| Cannot be opened | Something came in elif's name that elif's computer did not send. It is not shown. |
| The list cannot be read | 🟡 Weavr cannot read here which computers are known, so messages wait. The page "If something goes wrong" says what helps. |
| Clocks | The clocks here and at elif's computer differ by more than a day. The message comes when they are right. |

**What is not said yet** (✅ 2026-12-29, decided by: founder). Until the last day has passed **and** somebody independent has reviewed this, no screen and no page says that the server cannot read messages. A locked message shows nothing. The sentence that messages pass through the server and are not kept there stays; it is true either way.

The words come from the catalogs, in English and Turkish.

## 6. Decisions

| Id | Decision | Status |
| --- | --- | --- |
| D-1 | Messages of the team are encrypted end to end; keys, lock and proof of the writer as in ADR-0028 | ✅ goal: 2026-12-29, decided by: founder · 🟡 the rest |
| D-2 | A person who is known, without an earlier computer, waits for one press (N-4) | ✅ 2026-12-29, decided by: founder · 🟡 "without an earlier computer" is read as: had one, and no other can confirm the new one. Who never had one is taken as somebody new (N-2) |
| D-3 | The last day is two weeks after the first release, and stands in the program | ✅ two weeks: 2026-12-29, decided by: founder · 🟡 how |
| D-4 | It is released without waiting for a review, and claims nothing before one | ✅ 2026-12-29, decided by: founder |
| D-5 | A computer confirmed by a press introduces and removes nobody; own ones from first sight are not introduced | 🟡 |
| D-6 | What an unconfirmed computer writes is held back and not marked: its text could ask for the very press it needs | 🟡 |
| D-7 | No new dependency for the lock. The store on Linux has its own: ADR-0029 | 🟡 |
| D-8 | Of a computer that cannot keep a key, of one's own account, of a lost key, how long a line stays, and `list_unreadable`, `not_sent_here` and `no_key_here`: as in 3.1, 3.3, 3.5, 4.3 and 5 | 🟡 2026-12-29, found while building the messages |

No question is open: those of v1 are answered by D-2 to D-4 and ADR-0028.

## 7. Acceptance criteria

| Id | Criterion | Based on | Test level |
| --- | --- | --- | --- |
| AC-1 | Marked text in a message to one person, to everyone and with a command is in no byte the server gets, no log and no notification | M-1, WR-SEC-07 | Privacy; end to end |
| AC-2 | The boxes agree with the published vectors of `K`; our own vectors are contract examples | 4.1 | Contract |
| AC-3 | A box fails with one changed bit, another reader, writer, team, id or purpose, and with another content. Nothing is shown, nobody is told "arrived", and the line of M-4 comes once in an hour | M-3, M-4 | Core |
| AC-4 | The zero key and one of small order are refused in `hello`, in `computers`, when locking and when opening | 4.1 | Core |
| AC-5 | A server that names another writer, login, room or time changes nothing in what is shown; a message for one person that reaches another is not shown | M-3, N-11 | Component |
| AC-6 | The same id twice is there once, also when its first copy has left the list. Locked just within and just beyond four days before and one day after, with the clock wrong at the reader and at the writer; once it is right, the message comes | M-5, WR-TEST-02 | Core |
| AC-7 | With `reached`, `on_the_way` or `gone` in the server's receipt, and no note, nothing reads as arrived; `gone` has its own words | M-6 | Component |
| AC-8 | Two readers with two computers each and an own second one: all five open it, no other does. 100 computers are reached, 101 refused | M-1, M-9 | Component |
| AC-9 | A message that waits reaches a computer confirmed meanwhile and nobody who joined later; a second computer that was off hears of no gap | M-2, M-7 | Component |
| AC-10 | Each way of the table in 3.2 with each of its two rights; an older introduction after a newer one; a computer that is gone and still named, also after a restart | 3.2 | Core |
| AC-11 | An own computer that only the server named, and one that it introduced, also over two steps, and then comparing: the other side does not confirm them | N-1, N-6 | Component |
| AC-12 | "It is elif" is not offered while the server names another computer of elif that may introduce; once it stops naming that one, the room says so. After a press that computer introduces and removes nobody | N-4, N-8 | Permission matrix |
| AC-13 | Removing tells teammates although the server goes on naming the computer. Two that remove each other are both not confirmed, in either order | N-7 | Component |
| AC-14 | An unconfirmed computer gets no box; its text is in no answer to a surface or a phone; after the confirmation its message comes | N-3 | Permission matrix |
| AC-15 | A false key for a new computer: with a code nothing is confirmed and the line for another key stands there. A code after a success, after five minutes, after five attempts; several computers of the other person, one of which shows it; a `known` that comes a second time or later | N-5, N-6, 4.1 | Component |
| AC-16 | The server ends the registration, and a new login follows: the list is as before, a changed key gives N-10, teammates confirm the new registration by itself. The same after a stop at each step of K-3 | K-2 – K-4 | Component |
| AC-17 | Two calls of a command without a press run nothing, from a new person, a known one and an own other computer. After one press the next runs; after a new login there it does not; what is not locked never does | M-8 | Component |
| AC-18 | An app from before gets no message with a command that may not run | 4.4 | Contract |
| AC-19 | Each cell of the table in 3.5. A known key and a server that denies it: nothing unlocked leaves or is shown | 3.5 | Component |
| AC-20 | The last day, the day after, and each of the four clocks alone past it; once over, also with the clock set back | 3.5, WR-TEST-02 | Core |
| AC-21 | A build with the feature and no day fails; a later day than in the release before is refused, 🟡 and so are a first one with more than 21 days, an earlier day that is over already, another day after the last one is over, and a file in which the day stands twice | 3.5 | Check of a release |
| AC-22 | An older program, server and phone work until the last day as before | WR-CODE-18 | Contract |
| AC-23 | Without a lasting store no key is made and the screen says so. A store that is locked makes nothing lost and nothing new, and its key is named once it can be read. A lost key asks for a login. Without an account no key is made and nothing connects | K-1, K-5, WR-PRD-01 | Component; path without an account |
| AC-24 | From inside a session, a phone and a browser nothing can be confirmed, compared or removed | N-12 | Permission matrix |
| AC-25 | R-1 to R-7 | 4.2 | Component |
| AC-26 | Each case of section 5 and each code of 4.3 has its words in both languages, and command and app show the same list. No text says what section 5 holds back | Section 5 | Component |
| AC-27 | After a login that confirms another account with the same login: known people and keys are as before, another key gives N-10, own other computers and the earlier account are not confirmed, and the earlier part and key are unchanged. The same after a stop at each write. Another login or another server gets a first day of its own | N-13 | Core; component |
| AC-28 | 🟡 A computer that was there first, in every way in which it could still count as one that joins (alone in the account; beside one that never answers; one that answered; its own list late, or empty at first; logged in anew; switched away and back): a code in either direction leaves every key there, and everybody who is not confirmed, as they were. More than 14 days after its login it takes nothing at all | N-5 | Core |
| AC-29 | 🟡 After any number of introductions and removals by one person, the server's list for everybody else is taken as before; a computer that was removed is gone; whoever had a key gets nothing unlocked | N-8, 3.5 | Core |
| AC-30 | 🟡 A computer that somebody's introduction or removal named first, and the server then for somebody else, is that one's | N-8 | Core |
| AC-31 | 🟡 Taking a computer out, whether the server does it or refuses: gone here, and teammates are told | N-7 | Component |
| AC-32 | 🟡 A server that gives a member the login of somebody else: every surface shows the login of the list, and a message to the one is not taken for the other. Of two links that say different things, in either order and over a restart, neither opens a way for something unlocked, out or in | N-11, M-3, 3.5 | Component |
| AC-33 | 🟡 A list that is not taken, with another key for a computer than the one here: nothing goes there, nobody is added and nobody becomes known | N-5 | Core |
| AC-34 | 🟡 The first computer of somebody who never had one is taken, and the room says that they are new; every other new one waits | N-2, N-3 | Core |
| AC-35 | 🟡 The server exchanges the names of two computers: the list and the lines show both names of each, and the question before a removal says them too | N-7 | Core |
| AC-36 | 🟡 A message that comes before the key of its writer is there with the key: at one's own other computer alone, and at a teammate's. Not if that computer then waits for a confirmation, its person is not in the team, or ten minutes are over; and one computer that writes much takes no place of another one | M-3, N-3 | Component; end to end |
| AC-37 | 🟡 Somebody of whom no key was ever known writes from a new computer without one: shown with its mark until the last day, refused after it, and never where a key was known | 3.5 | Component |

## 8. What a review has to look at

Above all 3.2 and 3.5: every way in which a computer becomes confirmed or something could leave unlocked. Then `K` and `XXpsk0` with these prologues, point 4 of ADR-0028, what is left after a logout, and whether people understand what they press.

## 9. Known gaps

- **Lies from the first day** are seen only by comparing, an invented person only by the line in the room. ADR-0028 has the whole list.
- **Reinstalling, or losing the state folder, is a new first day** for that computer.
- **Linux without a keyring of a desktop,** such as a server, has no key; the login is lost there with a restart in the same way. After the last day messages stand still there. No app for Linux is published yet, so this concerns phones that read through such a computer.
- A stolen computer can introduce others, and remove the honest ones, until its owner removes it. The rooms show both; comparing puts it right. If its word that an honest one is gone comes after its own removal, both are not confirmed (N-7), so this holds also after its owner took it out.
- A computer that is removed on the web is no longer named by the server. No computer tells teammates so; only taking it out at a computer does.
- 🟡 Where the list of the earlier computer has another name for somebody than the server says now, as after a change of their login, they wait for a press or a code at the new computer.
- An account that is kept here and not in use has no key until somebody switches to it. After the last day its teammates have to confirm it.
- A team whose members have more than 100 computers with keys cannot write to everyone.
- 🟡 The bound of 100 counts every computer of a person. The server lets an account have 20, so five such accounts in a team can bring it there.
- 🟡 **An earlier version of Weavr** put in place of one that locks reads the messages but not what they were locked with, and sends unlocked what still waits. No release goes back (AC-21), and the update installs none that is older; by hand it is possible.
- 🟡 Shares, requests and the names above shared terminals still have the login that the server says.
- 🟡 One's own other computer is not waited for. What was written while it was off does not come there later, and what came too early for its list (M-3) is lost there if it ends before that list. The message stands at the computer where it was written, and at the readers.
- 🟡 A message that finds no place at its reader (M-6) waits at its writer, who does not learn why.
- What is confirmed at one of somebody's computers is not known at their others. The length of a message can be guessed.
- Harmful software under the owner's user reads the messages and can change the list, as with everything in the state folder.

[Documentation index](../README.md) · [Modules](../kb/13-modules.md) · [Security](../kb/60-security.md)
