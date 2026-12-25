# Plan: Names, commands and emojis while writing to the team (`conversation-5`)

> Spec: [`conversation-5`](../specs/2026-12-26-conversation-5.md) · Date: 2026-12-26 · Status: 🟡 delegated approval

Three pull requests. The first carries the contract; the app works without the server's part and offers no commands then (AC-8).

## 1. Core (`weavr`)

| Step | First red test | Then |
| --- | --- | --- |
| Envelope | `crates/protocol`: the contract example `talk-commands.json` is read; a body with 51 names, or a name with a space, is not | `Kind::TalkCommands`, `TALK_COMMANDS`, `TalkCommandsBody { names, to }` with one check of a name that core and server share |
| Local contract 15 | `crates/client`: the request and the list with `commands` are read; an older list without it is, too | `Request::TalkCommands { names }`, `TalkList.commands` |
| Keeping and sending | `apps/core/src/talk.rs`: names go on a link, on a change and to an account that is back, and not to a server without the feature | Own names and those of teammates in `talk.json`, by account and device |
| Taking in | A word of a device replaces its last one; after 30 days without one it is gone; one not stamped by the server is passed over | |
| Who may | `apps/core/tests/talk.rs`: a program in a terminal is refused (AC-9) | The gate that `TalkSend` has |

## 2. Server

Carries `talk_commands` as R-1 to R-3. First red test: a teammate's linked device gets the names, somebody outside the team none (AC-4).

## 3. Desktop app (`weavr-app`)

| Step | First red test |
| --- | --- |
| Field | Enter with a list open picks and does not send (AC-1). Then: rows, cursor and selection by whole signs (AC-10) |
| What fits | `crates/model`: which list belongs to the text before the cursor, what is in it and what a pick writes (AC-2, AC-3), without a window |
| Names and emojis | W-1, W-3, W-5 in a window |
| How it looks | Heads, days and what is set off, decided in `crates/model`; then drawn and looked at in a real window |
| Commands | The switch (N-1, AC-6), the names from the service, W-2 and W-6; needs contract 15 |

## Going back

Each part can be taken out alone. An older app or service reads the files of the new one: the fields it does not know are passed over.
