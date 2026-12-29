# Spec: What teammates write to each other is encrypted between their computers (`conversation-10`)

> Version: v1 · Slice: 10/? · Date: 2026-12-29 · Status: 🟡 Draft — waiting for the founder's approval (goal decided by the founder, 2026-12-29) · Module: `conversation` (with `identity`, `protocol`, `relay`) · Step: B4
> Knowledge base: WR-PRD-01 · WR-ARC-02 · WR-SEC-03, WR-SEC-04, WR-SEC-06, WR-SEC-07, WR-SEC-14 · WR-CODE-13 – WR-CODE-18 · WR-UI-05, WR-UI-09 · ADR-0010, ADR-0026 · threats 4, 5, 7, 22 · OQ-07, OQ-20

**Labels:** ✅ a decision, with its date · 🟡 a proposal of this spec, becomes ✅ when approved · ❓ an open question. What has no label is 🟡.

**In short:** Every computer makes a key of its own. A message leaves it locked for the computers of its readers, and shows them which computer wrote it. The server passes it on and can neither read it nor write one in somebody's name. A team has nothing to set up. Sections 3 and 4 decide this for everything teammates send each other; the rest is the first slice, the messages.

The relay is a separate, closed service; only its protocol is described here.

## 1. Module boundary

### 1.1 Concepts owned

| Concept (code name) | According to `01` | Reason |
| --- | --- | --- |
| Sealed message (`sealed`) | New · proposed owner `protocol` | A form of the envelope's body |
| Team key (`team_key`) | New · proposed owner `identity` | It is made with the registration of a computer and ends with it (criterion 1). Alternative `conversation`: other modules need it later |
| Known computers (`known_computers`) | New · proposed owner `identity` | The list, on this computer, of teammates' computers and their keys. Alternative `team`: it runs on the server, which is what this list guards against |
| Introduction (`introduction`) | New · proposed owner `identity` | A computer's word about the other computers of its account |

### 1.2 Boundary crossings

| # | Step in the flow | From → to | What | Shape |
| --- | --- | --- | --- | --- |
| G-1 | A computer links | `relay` → `identity` | Its public key goes out, those of teammates come in | Extension point (`EnvelopeHandler`) |
| G-2 | A message is sent or arrives | `conversation` → `identity` | Lock it for these people; open it, and say who wrote it | Query |
| G-3 | It is carried | `conversation` → `relay` | Sealed envelope | Command (`Link.send`) |
| G-4 | A person confirms a computer | surface → `identity` | Which one | Command |

G-2 needs a new row in the table of [`13`](../kb/13-modules.md): `conversation` knows `identity`. It makes no cycle.

### 1.3 Interfaces provided

By the part of `identity`:

| Interface | Shape | Meaning |
| --- | --- | --- |
| `Keys.seal`, `Keys.open` | Query | The private key never leaves `identity` |
| `Keys.computers`, `Keys.confirm`, `Keys.compare` | Query, commands | Who has which computers here, and how each is known; section 5.2 |
| `Keys.take` | Command | What a teammate's or own computer sent for `identity` |
| `identity.computer.unconfirmed`, `identity.computer.confirmed` | Event | For surfaces, and for messages that wait |
| `identity.note.due` | Event | Something for another computer. `identity` sends nothing itself, or it would have to know `relay`; `conversation` carries it |

### 1.4 Interfaces expected

`Link.send` and `EnvelopeHandler` of `relay`.

## 2. Problem, goal and scope

**Problem.** Messages between teammates are encrypted on the way to the server and on the way from it, but not for the server. Whoever takes it over reads them while they pass, and could make some up ([`60`](../kb/60-security.md), threat 4).

**Goal** (✅ 2026-12-29, decided by: founder: messages of the team are encrypted end to end). The server can neither read a message nor invent one. It works by itself at once, and whoever wants more certainty can get it.

**In scope.** Messages in every room, `@all` and commands in them; keys; new computers; comparing; moving over from today.

**Out of scope.** The other slices of section 3.1; encrypting what a computer keeps on its own disk; hiding who writes to whom.

## 3. The whole

### 3.1 The slices, in their order

| # | Slice | What it decides |
| --- | --- | --- |
| 1 | `conversation-10`, this one | Keys, messages, new computers, comparing, moving over |
| 2 | `conversation`: questions and answers | Locked in the same way. The owner's computer opens a question and compares its writer with the person of the share in its **own** copy, so nobody can make up "Elif asks". The first question of somebody who is new waits for its owner, whatever the share says. An answer is locked for the computer that asked, and names its question |
| 3 | `policy`: a share belongs to the computer that gave it | Answers OQ-20: that computer's copy is the source. The server's word can narrow or end a share, never make or widen one. A share is tied to the account and its known computers, not to a login. Taking back holds here first, whatever the server says |
| 4 | Names of shared terminals, descriptions, states and names of commands | Locked for those who may see them. The price: pages that come from the server, and the phone's list of what teammates share, can no longer name them by themselves |
| 5 | `team`: joining and leaving | An invite carries a key, so the inviter's computer recognises the newcomer and introduces them. A removal is told by the computer of whoever removed |
| 6 | `identity`: keys that renew themselves | Limits what a stolen key opens (4.5) |

Slices 1 and 2 come first because they carry the text. Approvals need no slice: they are given at the owner's computer, or as [`conversation-6`](2026-12-26-conversation-6.md) designs it in a browser paired with it, and in neither case is the server believed.

### 3.2 What the server sees

| What | Today | After slice 1 | After all |
| --- | --- | --- | --- |
| Text of messages, with names and commands in it | In transit | No | No |
| Questions and answers | In transit | In transit | No |
| Names, descriptions and states of shared terminals; names of commands | Yes | Yes | No |
| Who writes to whom, when, from which computer, and about how long it is | Yes | Yes | Yes |
| Who is in which team, their computers and the names of these; what is shared with whom | Yes | Yes | Yes |

### 3.3 What a server that was taken over can still do

| It could | What comes of it |
| --- | --- |
| Hold messages back | They stand as waiting at their sender. It cannot say "arrived" for a reader |
| Send an old message again | It is refused (M-5) |
| Add a computer to somebody's account | It gets nothing, and nothing starts by its messages, before it is confirmed (N-3) |
| Wait until somebody really has a new computer, and name a false key for it | With a code it is noticed. A teammate who presses "It is elif" without one does not notice it (N-4) |
| Add an invented person to a team | Everybody reads "mert is new in the team". That person gets what is written to everyone from then on, and nothing that was written to one person. Slice 5 closes this |
| Hide that somebody was removed | Computers that did not hear of it go on writing to them. Slice 5 |
| **Give false keys from the first day** | It can stand between two people, read and change everything, and nobody sees it until they compare. The price of having nothing to set up. Somebody who takes the server over **later** finds the right keys already known |

## 4. The choices

### 4.1 One key for each computer, or for each account

| Way | For | Against |
| --- | --- | --- |
| **Each computer has its own** | Never copied; a lost computer is taken out alone; fits logins and accounts as they are | A second computer has to be recognised |
| One for the account | Teammates see one key | It has to be carried to each computer, and a lost one loses it for all |

**Recommendation: each computer,** and one for each account on it, so nobody can tell that two accounts share a computer by their keys. It is kept in the system's secure store, beside the login.

### 4.2 How a computer learns the keys of teammates

| Way | Set-up | A server that lies |
| --- | --- | --- |
| Believe the server each time | None | Not noticed |
| **Believe it once, then only what fits** | None | Noticed, unless it lied from the first day |
| **An earlier computer introduces a new one** | A code, typed once by its owner | Cannot add a computer, nor give a false key for a real one |
| **Compare by a code** | A minute for each two people who want it | Noticed, also one from the first day |
| A public log of all keys | None for people | Noticed only if somebody independent watches the log. A service of its own |

**Recommendation: the three in bold together.** The log is not worth its upkeep at this size.

### 4.3 How one message is locked for many

| | **A. One key for each message, given to each computer** | B. Messaging Layer Security (RFC 9420) |
| --- | --- | --- |
| What it is | The text is locked once with a fresh key, and that key once for each reading computer, with a one-way message of the Noise framework | A standard for large groups, with a key of the group that changes |
| Cost | About 200 bytes for each computer: 2 KB in a team of five with two computers each | Small messages, but each change of the group has to reach everybody in the same order |
| Needs from the server | To pass on | To order the changes and to keep key material for those who are away. Ours keeps nothing of a message. Whoever was away for days has to catch up with every change first |
| Stolen key | Opens recorded messages (4.5) | Protects older ones, and recovers |
| Crates | `snow`, here already; Apache-2.0 or MIT; its authors name one audit | `openmls` 0.10 (MIT; audited in 2026, one finding of low severity was open then) or `mls-rs` 0.58 (Apache-2.0 or MIT). Several new packages each, both before 1.0 |
| Who hands out the right keys | Section 4.2 | The same question, unanswered by the standard |

**Recommendation: A.** B is made for groups of thousands. In a team of ten it brings state that can get out of step, and it does not solve the harder part, 4.2. Section 6.3 says how a large team fits into A.

### 4.4 How a reader knows who wrote

| | **A. The lock itself proves it** (Noise pattern `K`) | B. A signature (Ed25519) |
| --- | --- | --- |
| Who can check it | The reading computer | Anybody, also later |
| A made-up message | Impossible without the key of the writer or of that reader | Impossible without the writer's key |
| If a reader's key is stolen | The thief can make up messages **to that reader** | Cannot |
| Side effect | Nobody can prove to a third person what somebody wrote | Everybody can |
| New dependency | None | `ed25519-dalek` 3.0 (BSD-3-Clause) |

**Recommendation: A.** Whoever has a reader's key sits at that computer already. Everything planned here is checked by the computer it is meant for: messages, questions, answers, introductions; and a share by the computer that gave it. A signature is needed only if somebody who was not there has to check later, as with a public log.

### 4.5 When a key is stolen

With 4.3 A a stolen **sender's** key opens nothing that was sent earlier. A stolen **reader's** key opens what was sent to that computer, if somebody also recorded the locked messages. Whoever has the computer finds the newest 2,000 messages there anyway. **Recommendation:** accept this for now; slice 6 renews keys regularly.

## 5. Behaviour of the first slice

### 5.1 Keys

| # | Behaviour |
| --- | --- |
| K-1 | A computer makes its team key when it is logged in and has none, without a question. The private key is only in the secure store. If it cannot be kept there, messages stand still and the panel says why; nothing else is affected |
| K-2 | The key belongs to one registration for its whole life. It goes with a logout, a removal or a removed account. It is not the key for browsers |
| K-3 | If a login takes the place of an earlier one on the same computer, the earlier key introduces the new one before it is deleted |
| K-4 | The known computers are in a file of the account in the state folder, without anything confidential. Another account on this computer has its own |

### 5.2 Which computers are known

| # | Behaviour |
| --- | --- |
| N-1 | **First sight.** When this computer first learns of a team, it takes everybody in it, and their computers, as the server names them. So it does with one's own other computers, and shows these once |
| N-2 | **Somebody new.** Who joins later is taken in the same way, and the room of the team says "mert is new in the team" |
| N-3 | **A new computer of somebody known is not confirmed,** with or without a key, also if that person had left the team. It gets no message. What comes from it is shown with a mark, starts nothing, and is not passed on to phones. It is confirmed by an introduction (N-5) or by its reader (N-4) |
| N-4 | **By its reader.** Who asked elif by another way presses "It is elif". That is quick, and believes the server for the key. Comparing by a code (N-6) believes nobody |
| N-5 | **Introduction.** When a new computer logs in to one's own account, the earlier ones ask "Is it yours?". The new one shows a code, and its owner types it into the earlier one. Then the earlier one tells all teammates' computers which computers its account has, with their keys, and which it has no more. This waits for whoever is away, as a message does. The new one gets the list of known computers from the earlier one, and that counts more than what the server named. Before that it gets none of one's messages either |
| N-6 | **Comparing.** Two people who want to be sure: one computer shows a code, its owner reads it out on a call, the other types it. The computers compare their keys, not the people. It is the way browsers are paired in [`remote-1`](2026-12-22-remote-1.md): 16 characters, five minutes, five attempts, one use. It covers all computers that these two introduced. If the keys differ, N-9 holds |
| N-7 | An introduction counts from a confirmed computer of the same account only, and only if it is newer than the last one from there. What it says is gone stays gone, also if the server goes on naming it |
| N-8 | A computer that the server no longer names gets nothing more |
| N-9 | **Another key for a computer that is known is never taken.** Nothing goes to that computer, and the room says so |
| N-10 | The name of a person belongs to the account here. If the server names the account differently, or another account comes with a name that is known, the room says that too |
| N-11 | Only a person confirms or compares, at a computer (ADR-0010): no program in a terminal, no phone and no browser. Nothing is confirmed by a setting or for everybody at once |

### 5.3 Messages

| # | Behaviour |
| --- | --- |
| M-1 | A message is locked for every confirmed computer of its readers and of its writer. The room, the time and the text are inside, and with the text every name and command |
| M-2 | It is locked when it is sent, not when it is written. One that waited reaches a computer that was confirmed meanwhile. Those who join later are no readers of it, as today |
| M-3 | A reader's computer opens it only with the key it knows for the computer that is named as the writer's. Who wrote, which room and when are taken from inside and from the known computers, never from what the server adds |
| M-4 | What cannot be opened, or says something else inside than outside, is not shown and not confirmed. The room says at most once an hour that something came in elif's name that elif's computer did not send |
| M-5 | A message is taken once. One that is more than 15 days old, or more than a day ahead of this computer's clock, is refused. The ids of all others are remembered until they would be too old |
| M-6 | "Arrived" is said by a reader's computer, locked for the writer's. The server's own word that somebody has it no longer counts |
| M-7 | Whether a message is missing is seen by its writer: it waits. The reader is not told of gaps, because a second computer that was off misses some rightly |
| M-8 | A command runs by itself (ADR-0026) only for a locked message from a confirmed computer. A plain one of step 1 shows its card. The first call of somebody who came to the team after the switch was turned on shows its card once, whatever the switch says |

### 5.4 Phone, browser, notices

- **Checked:** a phone or browser shows messages through its owner's own computer, in the channel of `remote-1`, and writes through it ([`conversation-9`](2026-12-29-conversation-9.md)). That computer locks and opens. They need no team key and no newer version. A phone in the list of an account is no reader.
- A notification for a person's phone says that an agent finished or waits, without a text ([`notify-1`](2026-12-28-notify-1.md)). One on the computer names the person, as before, now by M-3.
- This does **not** hold for the names of shared terminals: phone and browser get them from the server (slice 4).

### 5.5 Moving over

What is accepted is fixed in the program. No setting and no word of the server changes it.

| | Step 1: a version that can do both | Step 2: a later version |
| --- | --- | --- |
| Reader with a key | Locked | Locked |
| Reader whose Weavr is older | As today, readable for the server. The field says it before sending: "Not encrypted for mert" | The message waits: "mert has to update Weavr" |
| A plain message arrives | Taken only from a computer whose key was never known, and marked | Refused |
| A computer gets its first key | Taken as it is, if it was there without one | As N-3 |
| The server does not pass on locked messages | As the reader without a key, if no key is known yet; otherwise it waits | It waits |

- In both steps: **once a key of a person is known, nothing plain goes to that person, and nothing plain is taken from the computer that has it.** An older second computer of theirs gets no messages until it is updated.
- In step 1 a message for everyone goes locked to some and plain to others. The server can read it then, and the field says so.
- Until step 2 a server that was taken over can claim that somebody still has an old version. That is why step 1 is short (Q-2).
- The server is renewed first; then step 1 is released.

## 6. Contract

### 6.1 The lock

Nothing is invented. [Noise, revision 34](https://noiseprotocol.org/noise_rev34.html), from `snow`; AES-256-GCM and SHA-256 as `remote-1` uses them already.

| Part | What it is |
| --- | --- |
| **Box**, one for each reading computer | One message of `Noise_K_25519_AESGCM_SHA256` from the writer's team key to the reader's. 112 bytes |
| Its prologue | UTF-8, joined by `\n`, none at the end: `weavr-team/1` · purpose (`talk`, `note`) · team id, or `-` · account and device of the writer · account and device of the reader · message id |
| What is in the box of a message | The key of the content (32 random bytes, for one sending only) and the SHA-256 of the locked content |
| **Content** | AES-256-GCM with that key, a nonce of 12 zero bytes, no additional data. Inside: a line of JSON (`to_all`, or `to` with one account; `sent_at`), `\n`, the text |
| **Check** | The three messages of `Noise_XXpsk0_25519_AESGCM_SHA256`. Its pre-shared key is the SHA-256 of `weavr-team/1 code`, `\n` and the 16 characters; its prologue has the purpose `check` and both computers, the one that types first |
| **Note** | A box that holds a small JSON message itself: `kept` (`message_id`, of a message or an introduction) or `introduction` (`n`, a number that rises; `here[]` with `device`, `name`, `key`; `gone[]`), or `known`, to one's own computers only (`people[]` as in `computers`) |

A box opens for one reader, one writer, one message and one purpose only. The hash ties it to the one content, so no reader can pass on another text as the writer's. A public key that makes every exchange zero is refused, as in `remote-1`. Another version of the lock gets another name in the prologue; a program accepts the names it knows and no list from the server.

### 6.2 Envelopes

Both sides name the feature `sealed.1` in `hello` and `welcome`. The types are new, because a changed meaning gets a new name (WR-CODE-18). `talk` stays as it is for step 1.

| Envelope | Direction | Body |
| --- | --- | --- |
| `hello` | Device → server | New field `team_key`, the public key |
| `computers` | Server → device | For one team, or for the own account: `people[]` with `account`, `login`, `computers[]` (`device`, `name`, `key` or `null`); `more`. After `welcome` and at each change; always the whole |
| `sealed_talk` | Device → server | `to` (accounts, always named), `content`, `boxes[]` (`device`, `box`) |
| `sealed_talk` | Server → reader | `content`, and the one `box` of this computer |
| `key_check` | Device → server → device | `device`, `step` (1 to 3), `data` |
| `sealed_note` | Device → server → device | `device`, `box`; `by`, an earlier registration, only for K-3 |

The receipt of the server is that of [`conversation-4`](2026-12-25-conversation-4.md): `sent`, with `on_the_way`, `missing` and `gone`. It says what was passed on, not what arrived.

**What the server does for a client:** it carries these and keeps none. It passes a message only between people who are in that team now, a note or a check only between computers of one account or of teammates, and to each computer its own box only. It takes the first key of a computer and refuses another. It still checks membership, form, size and frequency. It cannot check what is inside.

### 6.3 Limits and errors

| Limit | Value |
| --- | --- |
| Text | 8 KiB, as before; checked by the writer's and the reader's computer |
| Boxes in one envelope | 100, so that an envelope stays below 64 KiB. For more computers the same content goes in several, with the same id |
| A note | 16 KiB; a longer list goes in several |
| Frequency | A limit for each account; what is above it goes at a later turn |

| Code | When |
| --- | --- |
| `key_unreadable` | The secure store does not give or keep the key |
| `server_too_old` | The server does not name `sealed.1`, and a key is known |
| `not_confirmed` | Nobody can be reached: all computers of this person wait for a confirmation |
| `reader_too_old` | Step 2: this person has no computer with a key |

## 7. Commands and screens

- `weavr team computers [--json]`: the people of the team, their computers, and how each is known: "from the first day", "introduced by elif's desktop", "confirmed by you", "compared", "not confirmed".
- `weavr team confirm @elif`: names the computer, says to ask by another way first, and asks. `weavr team compare @elif` shows a code; with `--enter` it takes the one that the other side shows. `weavr devices confirm "Laptop"` takes the code that the laptop shows. All are refused inside a session with `3`.
- **App**, messages: a line in the room for each case below, with its button. Settings → Team: the same list as the command.
- **Terminal interface:** it has no messages. Its team window has the list and the question "Is it yours?".

| Case | What people read |
| --- | --- |
| Under the field | Encrypted. Only computers of the readers can open it. |
| An old version, step 1 | Not encrypted for mert: Weavr is old there. |
| An old version, step 2 | mert gets this once Weavr is updated there. |
| Somebody new | mert is new in the team. |
| A new computer of a teammate | elif writes from a new computer. Ask elif by another way whether that is so. [It is elif] [Compare by a code] |
| One's own new computer | A new computer is logged in to your account: Laptop. Is it yours? [Yes, type its code] [Log it out] |
| At that new computer | Show this code to one of your other computers, and messages come here too: 7K3M-Q2XV-9TBD-H4NE |
| Comparing worked | You and elif have compared. Nobody stands between you. |
| Another key | The key of elif's computer is not the one we know. Nothing is sent there. Tell elif, not in Weavr. |
| Not from its writer | Something came in elif's name that elif's computer did not send. It is not shown. |

"By another way" means a call or a visit, for the code too: in Weavr the wrong person might answer. The words come from the catalogs, in English and Turkish.

## 8. Decisions

| Id | Decision | Status |
| --- | --- | --- |
| D-1 | Messages of the team are encrypted end to end | ✅ 2026-12-29, decided by: founder |
| D-2 | One key for each computer and account (4.1) | 🟡 |
| D-3 | Known from first sight, then introduced by a code or confirmed by a press; comparing for whoever wants it; no log (4.2) | 🟡 |
| D-4 | A fresh key for each message, given to each computer by Noise `K`; not Messaging Layer Security (4.3) | 🟡 |
| D-5 | The lock proves the writer; no signatures (4.4) | 🟡 |
| D-6 | Two steps, fixed in the program; nothing falls back (5.5) | 🟡 |
| D-7 | No new dependency. `snow` gives AES-GCM and the key exchange, `sha2` is here | 🟡 |
| D-8 | The server stores no messages, locked ones neither. That one waits at its sender stays as it is | 🟡 |

## 9. Acceptance criteria

| Id | Criterion | Based on | Test level |
| --- | --- | --- | --- |
| AC-1 | Marked text in a message to one person, to everyone and with a command is in no byte the server gets, in no log and in no notification | M-1, WR-SEC-07 | Privacy; end to end |
| AC-2 | The boxes agree with published test vectors of `K`; our own vectors are in the contract examples | 6.1 | Contract |
| AC-3 | A box fails with one changed bit, another reader, writer, team, id or purpose, and with another content; so does a content whose box is of another message. Nothing is shown and nobody is told "arrived" | M-3, M-4 | Core |
| AC-4 | A server that names another writer, login, room or time changes nothing in what is shown | M-3, N-10 | Component |
| AC-5 | The same message twice is there once, also when its first copy has left the list; one is refused just beyond 15 days and just beyond a day ahead, and taken just before | M-5, WR-TEST-02 | Core |
| AC-6 | Without a note from a reader's computer a message waits, whatever the server says | M-6 | Component |
| AC-7 | With two readers of two computers each and an own second one, all five open it and no other does. Above 100 computers everybody gets it once | M-1, 6.3 | Component |
| AC-8 | Each row of N-1 to N-10: first sight; somebody new; a new computer before and after an introduction and a press; an older introduction after a newer one; one from an unconfirmed computer; one gone that the server still names; another key for a known computer | 5.2 | Core |
| AC-9 | A server that gives a false key for a new computer: with the code of N-5 or N-6 nothing is confirmed and the line for another key stands there. A code does not work a second time, after five minutes or after five wrong attempts | N-5, N-6, WR-TEST-02 | Component |
| AC-10 | An unconfirmed computer gets no box. What it writes has the mark, calls no command, reaches no phone | N-3, M-8 | Permission matrix |
| AC-11 | From inside a session, from a phone and from a browser nothing can be confirmed or compared | N-11 | Permission matrix |
| AC-12 | A command that runs by itself shows its card at the first call of somebody new, and goes by itself afterwards; for a plain message it always shows it | M-8 | Component |
| AC-13 | Each cell of the table in 5.5. A known key and then a server that denies it, or does not name `sealed.1`: nothing plain leaves | 5.5 | Component |
| AC-14 | An older program, an older server and an older phone work with step 1 as before | WR-CODE-18 | Contract |
| AC-15 | A new login on the same computer is confirmed at teammates by itself; after a logout the secure store has nothing left; two accounts have two keys and two lists | K-2 – K-4 | Component |
| AC-16 | Without a key store: messages say why, terminals and questions go on. Without an account no key is made and nothing connects | K-1, WR-PRD-01 | Component; path without an account |
| AC-17 | The server refuses a second key for a computer, a box for a computer that belongs neither to somebody in `to` nor to the writer, and a note between people without a team in common | 6.2 | Component |
| AC-18 | Command, app and terminal interface show the same list. Each case of section 7 and each code of 6.3 has its words in both languages | Section 7 | Component |

## 10. What an outside review has to look at

1. The use of `K` with these prologues, of `XXpsk0` for the code, and that the hash ties box and content together.
2. Whether 4.4 A is enough for everything planned, above all introductions and shares.
3. The rules of 5.2 as a whole: every way in which a computer becomes confirmed.
4. The table of 5.5: that no word of the server leads to plain text once a key is known.
5. Random numbers, the secure store of each system, and what is left in memory and files after a logout.
6. The words of section 7: whether people understand what they confirm.

## 11. Open questions

| # | Question | Proposal | Related open decision |
| --- | --- | --- | --- |
| Q-1 | A teammate has a new computer and no earlier one that introduces it. Does writing to it wait for a press, or does it go on with a notice? | It waits. One press for each teammate, once. With a notice only, a server could add a computer for itself and read on. A press can be mistaken where a code cannot (N-4) | OQ-07 |
| Q-2 | How long after step 1 does step 2 come? | Two weeks, once nearly all computers have step 1. Whoever has not updated then gets messages only after the update | OQ-07 |
| Q-3 | Shall the server not see the names of shared terminals either, if web pages then show "a terminal of elif"? | Yes, as slice 4. The phone can get the names through its owner's computer | OQ-07, OQ-18 |
| Q-4 | Does somebody independent review it before it is released? | It may be released without, because it takes nothing away. Weavr says that the server cannot read messages only after step 2 and a review | OQ-07 |
| Q-5 | Is it accepted for now that a stolen key opens recorded older messages? | Yes, until slice 6 | OQ-07 |

## 12. Known gaps

- **Lies from the first day** are seen only by comparing, an invented person only by the line in the room, until slice 5.
- **Linux.** The secure store there may lose the login at a restart of the computer (`remote-1`), and the key with it. Each restart would then be a new computer that teammates have to confirm. This has to be solved before step 2.
- A stolen computer can introduce others until it is removed. Whoever loses one looks at the list of their computers afterwards.
- What is confirmed at one of somebody's computers later is not known at their other ones.
- A computer whose clock is more than a day ahead is not heard: its messages wait until the clock is right.
- The length of a message can be guessed.
- Harmful software under the owner's user reads the messages and can change the list of known computers, as with everything in the state folder.

[Documentation index](../README.md) · [Modules](../kb/13-modules.md) · [Security](../kb/60-security.md)
