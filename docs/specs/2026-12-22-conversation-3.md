# Spec: The question goes to the open agent (`conversation-3`)

> Version: v1 · Slice: 3/? · Date: 2026-12-22 · Status: 🟡 Implemented at the founder's request under delegated approval · Module: `conversation` (`adapter`, `tui`)
> Based on: ADR-0013

| # | Behaviour |
| --- | --- |
| L-1 | After "Yes" the question is written to the agent open in the session. If the agent is busy or the owner is typing, it waits in line; the card says so. One question at a time per session |
| L-2 | When the agent finishes, the answer goes by itself, the bell rings, the card says it was sent and lets the owner read it; `weavr inbox show` shows it later too |
| L-3 | The answer, and that the turn is over, are read from the record the agent keeps itself (Claude Code, Antigravity, OpenCode). An answer read from the screen, for an agent whose record is not known, does not go by itself: it waits for the owner's approval with a warning. If the question cannot be found on the screen, nothing is sent and the owner is told |
| L-4 | If the owner steps in, or the agent stops without an answer, nothing is sent |
| L-5 | If no agent is open in the session, none is started; the owner is told and the question stays on the card |
| L-6 | For an agent whose input row is not recognized (Codex until `adapter-14`), and for automatic acceptance, the earlier read-only way and the approval before sending remain |
| L-7 | The text the agent gets: Weavr's sentence, then `<WR id><User/><Q/><Time/></WR>` |
| M-1 | The sign of a shared pane is only a red `●` |
| M-2 | Right click on a tab: share, stop sharing, end the terminals in the tab (asks for confirmation with their number) |
| M-3 | Every pane title has a `≡` menu button. While an agent is open, a right click inside the pane opens the Weavr menu, whose first row is "Paste" |
| P-1 | A new name, a session that closed and the agent's state show on the other side within a few seconds |

Acceptance: at least one test per row; also an end-to-end trial with real agents (2026-12-22: Claude Code 2.1.355, Antigravity 1.6.2, OpenCode 2.0.32; in a pane of 58 columns an answer of 45 lines went out complete; an answer stopped with Esc was not sent in Claude Code and Antigravity, and OpenCode 2.0.32 wrote `interrupted` into its record when its own server was told to stop a turn, 2026-12-23; there the Esc key itself was not tried).
