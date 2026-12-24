# ADR-0018: The owner chooses at each gate, and only the open agent answers

- **Status:** Accepted
- **Date:** 2026-12-24
- **Decided by:** Founder ("four choices: approve the question and the answer, only the question, only the answer, or full permission"; "never run an agent in the background for this"; both translated)
- **Related:** ADR-0005, ADR-0013 (point 3 replaced), WR-SEC-06, WR-SEC-08, WR-SEC-14, `policy-3`

## Context

ADR-0013 sent an accepted question to the open agent, but kept a separate read-only run for questions nobody had seen. So one setting changed two things at once: whether the owner is asked, and which agent answers. And an owner who trusts a teammate fully had no way to say so.

## Options

1. **Keep the separate run for unseen questions.** The safest for the owner's files, but it is another agent without the open one's context, on the owner's plan, and the founder does not want it.
2. **Four choices, all answered by the open agent.** Clear, but an unseen question reaches an agent that has the owner's permissions.
3. **Four choices, without full permission.** Withholds what the founder asked for.

## Decision

Option 2. The intake gate and the release gate are each held by the owner or open: `manual-both` (both held), `manual` (only the question), `auto-intake` (only the answer), `auto` (neither). No agent is started for a teammate's question.

- Unknown names mean `manual-both`. The earlier `auto-accept` counts as unknown, so no grant from before becomes wider.
- `manual` keeps the meaning it has had since ADR-0013: the owner accepts the question and the answer goes by itself. A new share starts with it, and shares from before do not change.
- All other protections of ADR-0013 stay, in every mode.

## The price

With `auto-intake` and `auto`, text written by somebody else reaches an agent with the owner's permissions before a person has read it. With `auto`, the answer also leaves unread. What is left as protection: the grant names who may ask and ends when the owner says, Weavr's sentence in front of the question, the agent's own permission prompts, the limit of 30 questions an hour, and the list of questions, which shows everything that was asked and answered. The share window says this before it is saved.
