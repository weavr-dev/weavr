# ADR-0028: What teammates send each other is encrypted between their computers

- **Status:** Accepted (that it is done, and the points marked ✅) · Proposed (the rest, under delegated approval) · amended by ADR-0031: a locked message may wait at the server
- **Date:** 2026-12-29
- **Decided by:** Founder ("end-to-end encryption of the team's messages is critical for us, let us do it"; translated); points marked 🟡 are proposals
- **Related:** WR-SEC-04, WR-SEC-07, WR-SEC-13 · OQ-07, OQ-20 · threats 4, 5, 17, 22 · ADR-0010, ADR-0014, ADR-0023, ADR-0026 · `conversation-10`

## Context

Terminals in one's own browser are encrypted between the two ends (`remote-1`). Messages, questions and answers between teammates are encrypted to the server and from it, but not for the server. Whoever takes it over reads them while they pass, and could make some up ([`60`](../60-security.md), threat 4).

Three limits shape the answer. A team must have nothing to set up. The server keeps no messages: one that nobody could take waits at its sender, for up to 14 days. And we write no cryptography of our own.

## Options

### 1. One key for each computer, or one for each account

| Way | For | Against |
| --- | --- | --- |
| **Each computer has its own** | Never copied; a lost computer is taken out alone | A second computer has to be recognised |
| One for the account | Teammates see one key | It has to be carried to each computer, and a lost one loses it for all |

### 2. How a computer learns the keys of teammates

The server hands them out, and the server is what we guard against.

| Way | Effort | A server that lies |
| --- | --- | --- |
| Believe it each time | None | Not noticed |
| **Believe it once, then only what fits** | None | Noticed, unless it lied from the first day |
| **An earlier computer introduces a new one** | A code, typed once by its owner | Can neither add a computer nor give a false key for a real one |
| **Compare by a code** | A minute for two people who want it | Noticed, also one from the first day |
| A public log of all keys | None for people | Noticed only if somebody independent watches it. A service of its own |

### 3. How one message is locked for many

| | **A. A fresh key for each message, given to each computer** | B. Messaging Layer Security (RFC 9420) |
| --- | --- | --- |
| What it is | The text is locked once, and its key once for each reading computer, with a one-way message of the Noise framework | A standard for large groups, with a key of the group that changes |
| Cost | About 200 bytes for each computer: 2 KB for five people with two computers each | Small messages, but every change of the group has to reach everybody |
| Needs from the server | To pass on | To settle the order of changes and to keep key material for whoever is away |
| Away for days | The message waits at its sender, as today | Every change that was missed comes first |
| A stolen key | Opens recorded messages (point 5 below) | Protects older ones, and recovers |
| Crates | `snow`, here already: Apache-2.0 or MIT; one audit, by Trail of Bits, whose report is dated March 2024 | `openmls` 0.10 (MIT; an audit published in May 2026) or `mls-rs` 0.58 (Apache-2.0 or MIT). Several new packages each |
| Whose key is it? | Table 2 | The same question; the standard leaves it to others |

### 4. How a reader knows who wrote

| | **A. The lock proves it** (Noise pattern `K`) | B. A signature (Ed25519) |
| --- | --- | --- |
| Who can check | The reading computer | Anybody, also later |
| Made up by the server | Impossible | Impossible |
| Whoever has a **reader's** key | Can make up something to that reader | Cannot |
| Side effect | Nobody can prove to others what somebody wrote | Everybody can |
| New dependency | None | `ed25519-dalek` 3.0 (BSD-3-Clause) |

## Decision

1. **Each computer has its own key,** one for each account on it, in the system's secure store (🟡).
2. **The three ways in bold together** (🟡): known from first sight, then introduced or compared by a code. A teammate who is known and has no earlier computer waits for one press of each reader (✅ 2026-12-29, decided by: founder). Such a press believes the server for the key, so a computer confirmed only by it introduces and removes nobody. What was once learnt outlasts a new login; otherwise a server could bring the first day back.
3. **Way A for the lock** (🟡). Way B is made for groups of thousands. In a team of ten it brings state that can get out of step, it wants a server that orders and keeps, and it does not solve table 2.
4. **The lock proves the writer; no signatures** (🟡). Everything planned is checked by the computer it is meant for: messages, questions, answers and introductions; and a share by the computer that gave it. The price: whoever once got hold of a reader's key can, together with the server, make up messages and introductions for that reader until that registration ends. A signature is needed only if somebody who was not there has to check later.
5. **No renewing keys at first** (✅ 2026-12-29, decided by: founder). A stolen key of a reader opens what was sent to that computer, if somebody also recorded it. A stolen key of a writer opens nothing older. The computer keeps the newest 2,000 messages readable anyway.
6. **No falling back.** Once a key of a person is known, nothing goes to them or comes from them unlocked. For the others it ends two weeks after the first release (✅ two weeks: 2026-12-29, decided by: founder); the day stands in the program itself (🟡).
7. **Work begins by itself only for a proven computer** (🟡): one whose card the owner has pressed once, for a team command (ADR-0026). Questions follow the same thought in their slice.
8. **It goes out without waiting for an outside review, and says nothing of what the server cannot do** until the last day has passed and there was one (✅ 2026-12-29, decided by: founder).

### The slices, in their order

| # | Slice | What it decides |
| --- | --- | --- |
| 1 | `conversation-10` | Keys, messages, new computers, comparing, moving over |
| 2 | `conversation`: questions and answers | Locked in the same way. The owner's computer compares who asks with the person of the share in its own copy. The first question from a computer that is new to it waits for its owner, whatever the share says. An answer is locked for the computer that asked |
| 3 | `policy`: a share belongs to the computer that gave it | OQ-20: that computer's copy is the source. The server's word can narrow or end a share, never make or widen one. A share is tied to an account and its known computers. Taking back holds at the computer first |
| 4 | Names, descriptions and states of shared terminals; names of commands | Locked for those who may see them (✅ 2026-12-29, decided by: founder). Pages that come from the server then say "a terminal of elif"; the phone can get the names through its owner's computer |
| 5 | `team`: joining and leaving | An invite carries a key, so the inviter's computer recognises the newcomer and introduces them. A removal is told by the computer of whoever removed |
| 6 | `identity`: keys that renew themselves | Limits point 5 |

Approvals need no slice: they are given at the owner's computer or in a browser paired with it (`conversation-6`), and are no envelope between accounts.

## Consequences

**What the server sees**

| What | Until now | After slice 1 | After all |
| --- | --- | --- | --- |
| Text of messages, with names and commands in it | In transit | No | No |
| Questions and answers | In transit | In transit | No |
| Names, descriptions and states of shared terminals; names of commands | Yes | Yes | No |
| Who writes to whom, when, from which computer, and about how long it is | Yes | Yes | Yes |
| Teams, members, computers and their names; what is shared with whom | Yes | Yes | Yes |

**What a server that was taken over can still do**

| It could | What comes of it |
| --- | --- |
| Hold back or send again | A message held back waits at its writer; one sent again is not taken |
| Add a computer to somebody's account, or name a false key for a real new one | It gets nothing and starts nothing before it is confirmed. A code notices a false key; a press does not |
| Add an invented person to a team | Its room says "mert is new in the team". That person reads what is written to everyone from then on, and nothing written to one person. Slice 5 |
| Hide that somebody was removed from a team | Their computers go on getting what is written to everyone. Slice 5 |
| **Give false keys from the first day** | It can stand between two people, read and change everything, until they compare. The price of having nothing to set up |
| Change the page in a paired browser | As before (`remote-1`): what such a page can reach at that computer is not covered here |

**Good.** It works by itself, without a new dependency, and phones and browsers need no key, because they get messages through their owner's own computer (`conversation-9`).

**To watch.** The secure store Weavr uses on Linux does not outlast a restart, so such a computer has no key until that is solved. (Since ADR-0029 this holds only where no keyring of a desktop is, such as on a server.) The size of a message grows with the number of computers. Every rule about who counts as known is as important as the lock.

**Updated files:** `01`, `13`, `60`, `90`, `adr/README.md`. The page for people about what the server sees changes with the release, within point 8.
