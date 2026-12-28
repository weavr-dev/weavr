# ADR-0026: The owner of a team command may let it run by itself

- **Status:** Accepted
- **Date:** 2026-12-28
- **Decided by:** Founder ("let us add that a command in the team's messages runs automatically, as a switch"; translated); the points marked 🟡 are proposals
- **Related:** ADR-0013, ADR-0018, WR-SEC-03, WR-SEC-06, WR-SEC-10, WR-SEC-14, `conversation-8`

## Context

A teammate writes `/review` to somebody, and that person's app shows a card with a button. Until now nothing reached an agent before the button was pressed. An owner who trusts their team presses each time without looking, and one who is away finds that nothing was done.

ADR-0018 already lets an owner answer questions of a teammate without reading them first. A command is work and not a question, so that record does not cover it.

## Options

1. **Always a press.** The safest, and not what the founder wants.
2. **A switch for each command.** What is let go is one file with instructions, in one terminal.
3. **A switch for each person, or for all commands.** Simpler to explain, but one yes then covers commands that are made later.

## Decision

Option 2. Each command has a switch, off at first. A command runs by itself only in a certain terminal, never in "the one in front".

- 🟡 The words of the message stay data (WR-SEC-06): the agent gets them in quotation marks, after Weavr's own words that say who wrote and that it is no order of the owner.
- 🟡 At most 10 in an hour, from all commands together.
- 🟡 A terminal that is shared live asks its owner as before.
- 🟡 What went is said in a notice and at the message.
- 🟡 Nothing of the choice leaves the computer.

## The price

Text that somebody else wrote reaches an agent with the permissions of its owner before a person has read it, and it asks for work. Everybody in the owner's teams can cause that, and so can somebody who took over a teammate's account. What is left as protection: the owner chose the command, its instructions and the terminal; the agent's own questions before it changes something, which Weavr never answers (WR-SEC-10); the limit; and the list of what was done. It does not cover an agent that its owner lets work without such questions. The words beside the switch say so.
