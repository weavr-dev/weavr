# Spec: The question is asked on top of the screen (`conversation-2`)

> Version: v1 · Slice: 2/? · Date: 2026-12-22 · Status: 🟡 Implemented at the founder's request (2026-12-22) under delegated approval · Module: `conversation` (surface: `tui`)
> Based on: WR-SEC-04, WR-SEC-06, WR-SEC-08, OQ-19

## 1. Problem and goal

An incoming question is seen only with `weavr inbox`. The owner should handle question and answer from the screen they are on. The inbox stays as the history.

## 2. Behaviour

| # | Behaviour |
| --- | --- |
| C-1 | When a question arrives, a card appears in the interface: who, which session, the question, `[Yes]` `[No]`. If the question does not fit on the card, `[Read]` comes first instead of `[Yes]`. The bell rings |
| C-2 | The card does not take the keyboard: what is typed keeps going to the terminal, and approval cannot be given by mistake. `Ctrl+B q` opens the dialog; its first selected row is "Later" |
| C-3 | After acceptance the card shows the stage: thinking, reading files, writing the answer |
| C-4 | When the draft is ready the bell rings and the card becomes `[Read and send]`. The dialog shows the whole draft: Send this answer, Write my own answer (one line), Do not send it. Once decided, the card changes at once |
| C-5 | With several questions, the card shows the oldest and how many are left |
| C-6 | A coloured `[●]` stays on the pane and the workspace of a shared session. The right-click menu can stop the sharing |
| C-7 | The asker sees only "waiting for approval"; the agent's stage is not sent to them |

## 3. Decisions (🟡)

D-1 ~~The question is not typed into the agent's live terminal, and the agent does not ask for the approval.~~ **The first half is superseded by ADR-0013:** an accepted question goes to the open agent. The reasons given here were that a "yes" coming from inside the agent cannot count as the owner's word (OQ-19), and that text from outside would enter a live agent with full permissions (WR-SEC-06). The second half stays: the approval is asked by Weavr's card, on one screen, never by the agent.

D-2 The stage is not written to disk.

## 4. Acceptance

AC-1 while the card is open, keys go to the session, and Enter does not approve · AC-2 Yes → stage → draft → Send, end to end on one screen · AC-3 the card of a question whose grant was revoked goes away · AC-4 the sharing sign goes away when the grant ends.
