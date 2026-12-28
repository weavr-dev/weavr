# Plan: Messages of the team on one's own phone (`conversation-9`)

> Spec: [`conversation-9`](../specs/2026-12-29-conversation-9.md) · Date: 2026-12-29 · Status: 🟡 delegated approval

The relay does not change: it carries the stream without reading it, and `talk` as before.

1. **`weavr`, one pull request**, in this order:
   - The contract: example files for both ends, the messages of section 4, the feature `messages.1`. First red test: every example is read and written back the same, and what says nothing of messages stays as it was (AC-10).
   - The rule: `Policy.may_message`, the switch kept for each paired device, its end with the pairing and with remote access. First red test: the permission matrix (AC-2), then AC-1.
   - The stream: rooms, pages, changes, writing, reading. First red tests: AC-3, AC-4, AC-5, AC-7.
   - The surfaces: the request and the state of the switch, `weavr remote messages`, the settings of the terminal interface, help and wiki. First red test: from inside a session `on` is refused and `off` works.
2. **`weavr-mobile`**, beside 1, against the same example files: AC-8, AC-9 and the phone's part of AC-5.
3. **`weavr-app`**, after 1: the switch, and "from Pixel 8" beside a message (AC-6).

Going back: revert. An older service passes over the new fields of its files; a phone without `messages.1` says that the computer needs a newer Weavr.
