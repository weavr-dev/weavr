# ADR-0013: An accepted question goes to the agent open in the session

- **Status:** Accepted · point 3 superseded by: ADR-0018
- **Date:** 2026-12-22
- **Decided by:** Founder ("the question should go straight to the agent in the terminal it is meant for"; "once the question is accepted, you should not wait to send the answer"; both translated)
- **Related:** WR-SEC-04, WR-SEC-05, WR-SEC-06, WR-SEC-08, WR-SEC-10, OQ-19

## Context

Until now an accepted question was answered by a separate, read-only agent run on a copy of the conversation, and the answer waited for a second approval. The founder does not want this: there is already an agent open in the terminal.

## Decision

1. A question the owner accepts is written to the agent open in that session. No new agent is started.
2. Accepting passes both gates: when the answer is ready, it goes by itself.
3. Automatic acceptance (`auto-accept`) is excluded: there no person sees the question, so the read-only run and the approval before sending stay as they are (🟡).

## Protections

- Only the local service writes to the session; the local channel has no "write to a session" request (OQ-19).
- It writes only if the agent's input row is **seen to be empty**. If the agent's template does not describe that row, nothing is written.
- The question starts with Weavr's own sentence, control characters are removed, and it goes as a single paste.
- The grant and its time are checked again right before writing and right before sending.
- An answer that goes by itself is read only from the agent's own record; an answer read from the screen waits for the owner's approval.
- If the turn is interrupted, nothing is sent.

## The price

The live agent runs with the owner's permissions; the text of the question may lead it to use a tool. The answer leaves before the owner reads it. The card says this before the owner accepts.
