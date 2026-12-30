# ADR-0031: A locked message may wait at the server for a computer that is away

- **Status:** Accepted (points 1, 2 and 5) · Proposed (the rest, under delegated approval)
- **Date:** 2026-12-30
- **Decided by:** Founder; points marked 🟡 are proposals
- **Related:** WR-ARC-05, WR-SEC-07 · OQ-06 · threat 4 · ADR-0014, ADR-0028 · `conversation-12`

## Context

ADR-0028 locks what teammates write to each other between their computers. It was made on the ground that the server keeps no messages: one that nobody could take waits at its writer's computer, for up to 14 days. So two people whose computers are never on at the same time do not reach each other, and a message written in the evening arrives only when its writer comes back.

A message that is locked can be kept by somebody who has no key to it. One that is not locked could be read there, and is not touched by this record.

## Options

| Way | For | Against |
| --- | --- | --- |
| Leave it at the writer | Nothing is stored at the server | Both computers have to be on together |
| **Hold what is locked, for a short time** | It arrives as soon as the reader is there | The server has content for the first time, although locked, and knows for longer who wrote to whom |
| Hold everything until it is read | Nothing is ever lost at the writer's | A lasting store of messages, also of those that anybody at the server could read |

## Decision

1. ✅ 2026-12-30, decided by: founder. **The server may hold a locked message for a computer that is away, for three days at most.** It deletes it as soon as that computer said that it is done with it.
2. ✅ 2026-12-30, decided by: founder. **People are told before it begins:** the privacy page says that a message may wait, in which form, and that the server keeps meanwhile who wrote it and when, for which people and computers it is and in which team, and that these can be read there.
3. 🟡 **Only what is locked, and only if the writer's computer asks for it.** What is not locked, questions, answers and shares are never held.
4. 🟡 **The writer's computer keeps its copy** until a reader's computer said that it has the message. The server is a help and no archive: if it loses everything, only time is lost. The end after 14 days stays.
5. ✅ 2026-12-30, decided by: founder. **A sign below one's own message says how far it came.** Who has it and who read it is kept at the writer's computer and is not shown for now.
6. 🟡 **Who may get it is asked again right before it goes:** both computers, and both people in that team. Who leaves takes with them what is held for them and from them.
7. 🟡 **It has limits, and full means as before.** Nothing makes room for something newer, and the message waits at its writer.

## Consequences

- Good: two people reach each other who are never there together. A second computer of one's own misses nothing while it is off.
- Price: whoever copies the server's data has the locked messages of up to three days. They open only with the key of a reader's computer, which is not there; but a lock that turns out to be weak would open them later, too. Before, somebody had to record them in passing.
- Price: who wrote to whom and when stands at the server for up to three days, not only for a moment.
- A computer takes messages that were locked up to four days ago instead of one. So a server that was taken over can hold one back for longer. It still cannot change, invent or repeat one.
- WR-ARC-05 and the data classes in [`60`](../60-security.md) name this as the one exception.

[ADR index](README.md) · [Security](../60-security.md)
