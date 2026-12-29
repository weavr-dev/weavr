# Somebody else's browser: examples and test vectors

What a second implementation of [`remote-2`](../../../../docs/specs/2026-12-24-remote-2.md) checks itself against. The messages, frames and records are those of [`remote-1`](../../../../docs/specs/2026-12-22-remote-1.md) (§3.3 and §3.8); only what is written here is different. Copy both files as they are.

**Watching is open, typing is not** (D-8 of the spec). Every computer lists `remote.share.1` among its features. That says nothing about typing: a grant that holds `control` opens nothing at a released program.

## What is different

- **The call.** `remote_open` has a new field, `grant_id`. Without it, or with `null`, the call is for the owner's own browser, as before. It is sent only to a computer that lists `remote.share.1`: one from before this field ignores it and takes the call for the owner's own. Nobody gets in that way, because the browser's prologue is another one and the handshake fails, but the teammate would not learn why.
- **The refusal.** `remote_refuse` has one more reason, `ended_by_owner`: nothing is shared by the grant the call names, because it ended or there never was one. The relay closes the browser's side with the code of the same name, 4007. Only a call with a `grant_id` is answered so, which a relay from before this word never makes. The others mean what they mean there: `no_sign` that no window is open that could show who is watching, `limit_exceeded` that there were too many calls.
- **The prologue** has the purpose `share` and a fifth line, the grant's id. UTF-8, lines end with `\n`, none after the last one:

  ```text
  weavr-remote/1
  share
  <account id of the computer's owner>
  <device id>
  <grant id>
  ```

- **Both handshakes have this prologue.** The first time, with the code of the sharing: `Noise_XXpsk0_25519_AESGCM_SHA256` in frames of kind `0x02`. Coming back later without the code: `Noise_IK_25519_AESGCM_SHA256` in frames of kind `0x01`. The owner's own browsers keep `pair` and `connect`.
- **Ids are checked before they go in:** a known prefix, then only letters, digits, `-` and `_`. A line end in an id would run into the next line.

Unchanged: the key made from the code is `SHA-256("weavr-remote/1 pair-code\n" + code)`, with the code as 16 upper-case characters without dashes.

**The prologue separates channels in the handshake, and only there.** In Noise it goes into the hash that every handshake message is sealed with, not into the keys of the two directions. So a side that goes on after a handshake message did not open has no protection left: it closes.

**The prologue proves no right.** It makes both ends agree on what the channel is for, so a server cannot connect an honest browser to another sharing or to the owner's own access unnoticed. Everybody can work it out, and a changed browser can write any grant's id into it. So the computer looks for the browser's key, and for the code, only among those of the grant the call names, never among another grant's or the owner's own.

## `messages.json`

The call, the features of a computer that can do this, both refusals, and `state` as a teammate gets it: the one terminal, no workspace, no folder.

## `vectors.json`

The form is that of `remote-1/vectors.json`, with `grant_id` and `refused_prologues` added. `connect` is the handshake for coming back, `pair` the one with the code. `frame_hex` includes the kind byte, `record_hex` is the record before it is sealed, `payload` is text.

| Value | How it was made |
| --- | --- |
| Private keys | 32 bytes that count up: the browser's from `81`, its one-time key from `a1`, the computer's from `41`, its one-time key from `c1`. Never use them for anything else |
| The computer's key | The one of `remote-1`, on purpose: it is the same computer, and its owner's access must stay apart from a sharing all the same |
| Ids | `acc_`, `dev_` and `grt_` with 12 bytes that count up from `01`, `11` and `41` |
| Code | Made up, in the alphabet of pairing codes |
| Everything else | Follows from these. Nothing else in a handshake is random, so every implementation that lets a test set the one-time keys gives the same bytes |

To make them again: run each handshake with these keys, the prologue above and the payloads in the file; seal the records in their order, with a counter from 0 for each direction. They were made with an engine written on AES-GCM, SHA-256, HMAC and X25519 alone, which first had to give every byte of `remote-1/vectors.json`. `snow`, with the computer's own code around it, then gave the same frames.

**What must fail.** `refused_prologues` has the prologue of another grant and the two of the owner's own access.

1. A computer that expects one of them does not open the browser's first message, in either handshake.
2. A browser that started with one of them does not open the computer's answer.
3. As in `remote-1`: a frame with its last byte changed, a record given twice, and two records that changed places do not open.
