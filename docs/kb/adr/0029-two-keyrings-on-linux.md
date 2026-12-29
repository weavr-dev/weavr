# ADR-0029: On Linux a desktop's keyring keeps what the kernel's forgets

- **Status:** Accepted (the dependencies) · Proposed (the rest, under delegated approval)
- **Date:** 2026-12-29
- **Decided by:** Founder (the dependencies `secret-service` and `zbus`); points marked 🟡 are proposals
- **Related:** WR-PRD-01, WR-SEC-07 · threats 5, 10 · ADR-0009, ADR-0028 · `identity-1`, `conversation-10` K-1, K-5

## Context

Weavr keeps a login, this computer's key for browsers and its key for the team in the secure store of the system. On Linux that was the keyring of the kernel (ADR-0009). It is on every computer and is empty after a restart. So people logged in again after each restart, and such a computer could have no key for encrypted messages.

Desktops such as GNOME have a keyring that lasts, the Secret Service, reached over D-Bus. Servers and containers have none. One that is there can be locked, or not answer.

## Options

| Way | For | Against |
| --- | --- | --- |
| The combined store of `keyring` 3.6 | No code of our own | In 3.6.3 it asks the desktop alone: it does not find today's logins and fails without D-Bus. It opens a window before anybody can look, and waits without a limit |
| `dbus-secret-service` | Few packages | Brings the C library libdbus. Linked dynamically, Weavr would not start without it. Compiled in, its licence is AFL-2.1 or GPL-2.0-or-later, and no check sees advisories for it |
| `secret-service` 4, as `keyring` 3.6 can use it | Pure Rust | Bound to `zbus` 4, which has open advisories and gets no repair |
| **`secret-service` 6 with `zbus` 6, directly** | Pure Rust, MIT or MIT/Apache-2.0, no open advisory at the time of the decision | 29 more packages in the Linux build; young versions |
| Nothing | Nothing to maintain | A login ends with every restart, and Linux has no encrypted messages |

## Decision

1. ✅ 2026-12-29, decided by: founder. Weavr uses `secret-service` and, below it, `zbus`. 🟡 On Linux only, directly and not through `keyring`, in version 6 of both.
2. 🟡 **A login goes into both keyrings.** The kernel's is asked first. What the desktop was given is noted by its name in the state folder, before it is given.
3. 🟡 **Out of reach is a state of its own.** A keyring that was used and is locked, silent or gone is neither "nothing is stored" nor "lost". Nothing is replaced and no account is forgotten because of it. That something is not there is believed only from a keyring that is open.
4. 🟡 **A key for the team is never in the kernel's keyring.** Where nothing that lasts was given anything at the login, no such key is made.
5. 🟡 **No window that its person did not cause.** A question for the password of the keyring can appear only while somebody logs in, logs out or changes the account.
6. 🟡 **Every call has a limit:** 5 seconds, or 25 where a person is asked. It has a thread, a runtime and a connection of its own, which end with it. At most four are on their way, those included that something holds up. After a silence nobody asks for 10 seconds. The start of the service waits for none of them.
7. 🟡 **A login from before is given to the desktop** at the next start of the service at which its keyring is open. What a logout could not delete is marked, and deleted then too.

## Consequences

- Without D-Bus or without a keyring everything is as before. Nothing has to be installed.
- `keyring` stays for Windows, macOS and the keyring of the kernel.
- The service for Linux grows from 14.7 to 18.0 MB.
- A program under the same user can read the keyring of the desktop while it is open, as it can on the other systems (ADR-0010, threat 5).
- `zbus` and the packages below it are followed closely: an advisory stops a pull request (`deny.toml`).
- To take it back, the module for the desktop is removed. Logins then last until the restart again.
- Tried with GNOME's keyring. Others, such as KWallet and KeePassXC, are not tried.
- Updated files: `60`, ADR-0009, ADR-0028, `adr/README.md`.

[Decision records](README.md)
