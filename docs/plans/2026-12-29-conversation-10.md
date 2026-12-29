# Plan: What teammates write to each other is encrypted between their computers (`conversation-10`)

> Spec: [`conversation-10`](../specs/2026-12-29-conversation-10.md) · Decisions for all slices: ADR-0028 · Date: 2026-12-29 · Status: 🟡 delegated approval

Nine pull requests after the documents. Each one is green alone, and until the last one no release does anything new.

**What keeps it closed.** In `weavr` everything that locks, opens or publishes a key stands behind the Cargo feature `lock-messages`, off by default, as other closed parts did before. The check in `checks.yml` that keeps such features out of a release gets its name, and builds and tests with it apart. Without the feature `hello` names neither `sealed.1` nor a key. The app shows only what a service sends, so it needs no switch of its own.

## Order

```mermaid
flowchart LR
  P1[1 contracts] --> P2[2 relay]
  P1 --> P3[3 lock]
  P1 --> P4[4 keys and list]
  P1 --> P8[8 app]
  P3 --> P5[5 messages]
  P4 --> P5
  P3 --> P6[6 new computers]
  P4 --> P6
  P6 --> P7[7 comparing]
  P2 --> P9[9 opening]
  P5 --> P9
  P7 --> P9
  P8 --> P9
```

**Side by side:** 2, 3, 4 and 8 after 1; then 5 and 6. 5 and 6 both touch `daemon.rs`; whoever is second takes in the first. **The relay goes out first:** 2 is running before 9 is merged. 7 may also follow 9, but has to be released before the last day; then its words and its button are left out until it is there.

## The pull requests

### 1. `weavr`: the two contracts

- **Files:** `crates/protocol/src/sealed.rs` (new), `crates/protocol/src/lib.rs`, `crates/protocol/contract/v1/*.json`; `crates/client/src/messages.rs`, with the next number of the local contract.
- **First red test:** `the_sealed_envelopes_read_the_same_at_both_ends`: each new example is read and written back the same. Then: a message without the new fields reads as before (AC-22).
- **Leaves working:** everything; nobody uses the types yet.

### 2. The relay (closed service)

- **What:** `sealed.1`, `computers`, `sealed_talk`, `sealed_note`, `key_check`: R-1 to R-7 of the spec, against the examples of 1.
- **First red test:** a box for a computer that belongs neither to a reader nor to the writer is dropped alone: the others are passed on, and a message without any box left gets a receipt and no error (`boxes.json` of 1). Then the second key of a computer, a note without a common team, and that nothing of a message is stored or logged.
- **Leaves working:** every program of today; none names the feature.
- **Before it goes out:** tried with programs from before.

### 3. `weavr`: the lock

- **Files:** `apps/core/src/team_keys/mod.rs`, `lock.rs` (new); `apps/core/src/remote_access/noise.rs`, whose key exchange and check for weak keys both use from then on.
- **First red test:** `a_published_vector_of_k_opens` (AC-2). Then AC-3, AC-4, and the time for 100 boxes in a release build, written into the pull request.
- **Leaves working:** everything; the module has no caller yet.

### 4. `weavr`: keys, and the list of known computers

- **Files:** `apps/core/src/team_keys/known.rs`, `key.rs` (new); `credentials.rs`, `logins.rs`, `daemon/account.rs`, `daemon/background.rs`, `link.rs`.
- **What:** K-1, K-2, K-4, K-5, N-1 to N-3, N-9 to N-11. The key has a place of its own in the secure store, under its registration. What today forgets an account does not touch it: it goes only by the two ways of K-2. The list notes an earlier registration whose key still waits for its introduction. So the order in which credentials, shares and pairings go stays as it is.
- **First red test:** `ac_16_a_registration_that_the_server_ended_keeps_the_list_and_the_key`. Then the table of 3.2 (AC-10), a changed key, a switch, a stop at each write, AC-23.
- **Leaves working:** login, logout and switching as before; their tests pass unchanged, with and without the feature.

### 5. `weavr`: messages

- **Files:** `apps/core/src/talk.rs`, `apps/core/src/talk/sealed.rs`, `talk/last_day.rs` (new), `daemon.rs`, `remote_access/messages.rs`.
- **What:** M-1 to M-9, 3.5 and 4.4; `may_run`, and what the owner has pressed once.
- **First red test:** `ac_19_with_a_known_key_nothing_leaves_unlocked` with a server that denies the key. Then AC-17, AC-7, AC-6, AC-14, AC-18, AC-20.
- **Leaves working:** messages as today. With the feature: two computers that know each other from first sight write to each other, tried against the relay of 2.

### 6. `weavr`: one's own new computer, a press, removing

- **Files:** `apps/core/src/team_keys/joining.rs` (new), `devices.rs`, `daemon.rs`, `daemon/person.rs`; `apps/weavr/src/team.rs`, `commands.rs`, `messages.rs`, `help.rs`, and the catalogs.
- **What:** K-3, N-4, N-5, N-7, N-8, N-12, the notes and the code; `weavr team computers`, `weavr team confirm`, `weavr devices confirm`.
- **First red test:** `ac_12_a_computer_confirmed_by_a_press_introduces_nobody`. Then AC-13, AC-15, AC-16 whole, AC-24.
- **Leaves working:** `weavr devices remove` as before; without the feature the new commands say that this version does not have them.

### 7. `weavr`: comparing with a teammate

- **Files:** `team_keys/joining.rs`, `apps/weavr/src/team.rs`, help and catalogs.
- **First red test:** `ac_11_comparing_does_not_vouch_for_a_computer_only_the_server_named`.
- **Leaves working:** all of 6.

### 8. `weavr-app`

- **Files:** the copy of the client crate in `core/`; `crates/model/src/talk.rs`, `calls.rs`; `src/ui/talk.rs`, `talk_view.rs`, `team_view.rs`, `going_on.rs`; `locales/en.json`, `tr.json`.
- **What:** the lines of section 5 with their buttons, the list in Settings → Team, the code in both directions; `may_run` before a command goes by itself, and `TalkGiven` after a press.
- **First red test:** a call with `may_run: false` shows its card although the command runs by itself. Then: without the field, from a service that does not decide it, everything works as today; AC-26 in both languages; the panel in a small window and with the keyboard alone.
- **Leaves working:** with today's service nothing looks different.

### 9. `weavr`: opening it

- **Files:** `checks.yml`, the Cargo features, `apps/core/src/talk/last_day.rs` (the day), `ci/release.py` and its test (AC-21); the pages for people `what-the-server-sees` and `team-messages`, in both languages, within what section 5 of the spec allows to be said.
- **First red test:** `ci/test-release.py`: a first release with fewer than ten days left, and a later one with a later day, are refused.
- **Before it is merged:** 2 is running; 8 is released; AC-1, AC-8, AC-16 and AC-17 were tried with two accounts and three computers against the real relay, one of them with the version of before.
- **Merging it is releasing it,** because every build of `main` is released. So the day is written in right before: fourteen days later. If the merge is late by more than four days, the check asks for a new day. The founder says yes to this one.

## Afterwards

- **The last day passes** without a release. A later pull request takes out what only served the time before it, and `talk` in the relay last.
- **The sentence that the server cannot read messages** is a pull request of its own, after the last day and after a review (D-4 of the spec).
- Slice 2, questions and answers, uses 3, 4, 6 and 7 as they are. A store for Linux that outlasts a restart comes before it.

## Going back

Before 9: revert; nothing of it was in a release. After 9: a version without the feature cannot open what others lock, and its key would still be known, so its owner's messages would wait. So a fault is repaired forward. A release that has to be taken back is followed by one that keeps opening and locking, never by one from before.
