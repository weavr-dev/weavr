# Decision records (ADR)

Architecture and product decisions are kept here. Each record tells one decision: what the problem was, which options were considered, what was chosen and what followed.

- A new record starts from the [template](0000-template.md) and takes the next number.
- An accepted record is not changed. If the decision changes, a new record is opened and the status of the old one becomes "Superseded by: ADR-nnnn". If only part of it is replaced, the old text stays and a note names the new record.
- The number may be temporary in a PR; it becomes final right before merging, from the next free number on `main`.

| # | Decision | Status |
| --- | --- | --- |
| [0001](0001-account-is-optional.md) | An account is optional; local use needs none | Accepted |
| [0002](0002-platform-order.md) | Platform order: CLI and web, then desktop, mobile last | Accepted |
| [0003](0003-apache-2-license.md) | Licence Apache-2.0 | Accepted · scope narrowed by 0014 |
| [0004](0004-development-flow.md) | Development flow: spec → plan → TDD → PR; nothing goes directly to `main` | Accepted (`main` rule, splitting into modules and specs) · Proposed (the rest) |
| [0005](0005-capability-grant-approval.md) | Sharing is limited by the trio of capability, grant and approval mode | Accepted (principle) · Proposed (details) |
| [0006](0006-technology-stack.md) | Technology stack: Rust, Clap, Ratatui, GPUI, Flutter, SQLite | Accepted |
| [0007](0007-ctrl-c-unsafe-exception.md) | One `unsafe` exception for Ctrl+C | Accepted |
| [0008](0008-handle-inheritance-unsafe-exception.md) | A second `unsafe` exception for inheriting standard handles | Accepted |
| [0009](0009-b3-dependencies.md) | Network and secure-store dependencies for B3 | Accepted · amended by 0029 |
| [0010](0010-calling-process-identity.md) | Identity of the calling process on the local channel | Accepted under delegated approval |
| [0011](0011-the-weave.md) | The Weavr logo: The Weave | Accepted |
| [0012](0012-signpath-code-signing.md) | Windows code signing with the SignPath Foundation | Superseded by 0021 |
| [0013](0013-questions-go-to-the-live-agent.md) | An accepted question goes to the agent open in the session | Accepted · point 3 superseded by 0018 |
| [0014](0014-four-repositories.md) | Four repositories and the process boundary; the server is closed source | Accepted · the repository `weavr-cli` superseded by 0022 |
| [0015](0015-documentation-in-the-repository.md) | The documentation lives in the repository, in English | Accepted |
| [0016](0016-no-window-for-your-own-browser.md) | Your own browser opens no window on the computer | Accepted |
| [0017](0017-automatic-updates.md) | Automatic updates | Accepted · amended by 0023, 0024 |
| [0018](0018-the-owner-chooses-at-each-gate.md) | The owner chooses at each gate, and only the open agent answers | Accepted |
| [0019](0019-mods-run-in-a-sandbox.md) | Mods run inside the app, in a sandbox, with permissions their owner sees | Accepted · amended by 0024 |
| [0020](0020-windows-libraries-unsafe-exception.md) | An `unsafe` exception for where Windows looks for libraries | Accepted |
| [0021](0021-builds-are-proven-by-attestations.md) | Builds are proven by attestations; Windows files stay unsigned for now | Accepted · amended by 0023 |
| [0022](0022-the-command-line-lives-in-weavr.md) | The command line lives in the `weavr` repository | Accepted |
| [0023](0023-an-update-needs-two-places.md) | An update is installed only if weavr.dev and GitHub name the same file | Accepted |
| [0024](0024-a-daily-count-without-an-identifier.md) | A daily count, only after a yes and without an identifier | Accepted (what is sent, only after a yes) · Proposed (details) |
| [0025](0025-remote-is-a-module.md) | Reaching a terminal from a browser is a module of its own | Proposed |
| [0026](0026-a-command-may-run-by-itself.md) | The owner of a team command may let it run by itself | Accepted (the switch) · Proposed (details) |
| [0027](0027-a-package-for-the-taskbar.md) | A package of its own for the calls to the taskbar | Accepted |
| [0028](0028-the-team-is-encrypted-between-its-computers.md) | What teammates send each other is encrypted between their computers | Accepted (that it is done, and what the founder decided in it) · Proposed (the rest) · amended by 0031 |
| [0029](0029-two-keyrings-on-linux.md) | On Linux a desktop's keyring keeps what the kernel's forgets | Accepted (the dependencies) · Proposed (the rest) |
| [0030](0030-instructions-of-a-teammate.md) | A teammate's instructions reach an agent only after its owner read them | Accepted (points 1 to 4) · Proposed (the rest) |
| [0031](0031-a-locked-message-may-wait-at-the-server.md) | A locked message may wait at the server for a computer that is away | Accepted (points 1, 2 and 5) · Proposed (the rest) |
| [0032](0032-windows-stays-awake-unsafe-exception.md) | An `unsafe` exception for keeping Windows awake | Accepted |
| [0033](0033-the-service-may-listen-in-the-network.md) | The service may listen in the same network, for paired devices | Accepted |
