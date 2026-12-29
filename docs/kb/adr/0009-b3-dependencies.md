# ADR-0009: Network and secure-store dependencies for B3

- **Status:** Accepted (delegated approval by the founder, 2026-12-21; the founder reviews in bulk) · amended by ADR-0029
- **Date:** 2026-12-21
- **Context:** B3 (account and link): login with GitHub (OQ-05), the device's outbound WebSocket connection, and keeping the device credential in the operating system's secure store (`identity-1` §3.1).

## Decision

| Package | Version | Licence | Why |
| --- | --- | --- | --- |
| `reqwest` (native-tls) | 0.13 | MIT/Apache-2.0 | Calls to the server |
| `tokio-tungstenite` (native-tls) | 0.30 | MIT | The local service's outbound WSS connection |
| `keyring` | 3.6 | MIT/Apache-2.0 | Keep the credential in the Windows Credential Manager and the macOS Keychain; on Linux in the kernel keyring (needs no extra library, is cleared on restart; the Secret Service comes in a later slice). The stable 3.x was chosen because version 4 was restructured |
| `futures-util` | 0.3 | MIT/Apache-2.0 | Reading and writing the WebSocket stream |

- The keyring of the kernel is no longer the only store on Linux: what lasts there is ADR-0029.
- TLS uses the operating system's library (Windows SChannel, macOS Security, Linux OpenSSL): the default cryptography back end of `rustls` needs cmake and nasm on Windows.
- The original record also chose the server's packages. The relay is a separate, closed service; only its protocol is described here.

## Consequences

- Building and running without an account does not depend on these packages: the server is a separate program, and network code on the device runs only after a login (WR-PRD-01, WR-ARC-03; related: ADR-0006).
- The `weavr` binary grows; this was accepted.
