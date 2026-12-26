# Plan: People of a team write to each other (`conversation-4`)

> Spec: [`conversation-4`](../specs/2026-12-25-conversation-4.md) v1.1 · Date: 2026-12-25 · Status: ✅ Approved for `main` (2026-12-25, founder); details under delegated approval. 🟡 PR 4 and 5 are a proposal under delegated approval

The order below is also the order of the pull requests. Each one is green alone. Until the server names the feature `talk`, a service sends no message and the panel says so.

| PR | Where | What | First red test | Acceptance |
| --- | --- | --- | --- | --- |
| 1 | This repository | The envelopes `talk` and `present`, the store of the service, the commands for a surface | `what_nobody_took_waits_and_goes_when_its_reader_is_back` | AC-1 to AC-5, AC-9, AC-10 |
| 2 | The server | Carrying, the check of the members, the limit, who is back | `a_message_reaches_the_team_and_names_who_was_away` | AC-1, AC-2, AC-4 |
| 3 | The desktop app | The panel, the actions of a message, team commands, the card | `a_command_shows_a_card_and_nothing_goes_to_the_agent_before_the_press` | AC-6 to AC-8, AC-11 |
| 4 | This repository | A reader's service says that it has a message, and the sender's waits for that | `a_reader_is_waited_for_until_their_computer_has_it` | AC-12, AC-13 |
| 5 | The server | `on_the_way`, `gone`, and passing the word on | `a_reader_has_a_message_when_their_device_says_so` | AC-12, AC-13 |

**Order of release.** The server first, then the service and the app together. An older service gets no such envelope, and an older server is said to be one, so no order breaks anything. The same holds for PR 4 and 5: without `talk.kept` on both sides everything is as before.

**Data.** A new file `talk.json` beside the others of the service, and the commands in the settings of the app. Nothing that exists changes. Going back: an older version does not look at them.

**New dependency.** None.
