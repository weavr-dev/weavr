# ADR-0033: The service may listen in the same network, for paired devices

- **Status:** Accepted
- **Date:** 2027-01-01
- **Decided by:** Founder
- **Related:** WR-ARC-04, WR-SEC-12, WR-SEC-13, WR-PRD-07, `remote-1`, `remote-6`

## Context

Until now a device only connects out, and the local service listens on no network. So a phone beside the computer reaches it over the server, and not at all while the internet is gone.

## Options

1. Leave it. The simplest rule, and the slow way.
2. Listen in the same network for everybody who shows a login. A login can be taken over, and the server would have a say about who comes in.
3. Listen in the same network only for devices that were paired, with the protected channel and the keys of `remote-1`.

## Decision

Option 3, with these limits:

- It is off at first and is turned on at the device.
- Only addresses of private networks are listened on and accepted.
- Nobody can pair this way. Nothing is announced in the network, and the server is not told.

Who wants only what there was has nothing to do: without the switch WR-ARC-04 and WR-SEC-12 hold as before.

## Consequences

- There is a port that somebody in the same network can find. What it reads before the handshake has to stay small, limited and tested with broken input.
- A browser cannot use the way: a page from an encrypted address may not connect to an unencrypted one.
- Updated files: `10` (WR-ARC-04), `60` (WR-SEC-12), `adr/README.md`.
