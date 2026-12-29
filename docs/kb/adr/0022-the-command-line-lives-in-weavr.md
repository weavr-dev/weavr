# ADR-0022: The command line lives in the `weavr` repository

- **Status:** Accepted
- **Date:** 2026-12-26
- **Decided by:** Founder
- **Related:** supersedes the repository `weavr-cli` in ADR-0014 · OQ-04 (closed), WR-RS-04

## Context

ADR-0014 gave the command line and the terminal interface a repository of their own, `weavr-cli`. The work never moved there. It went on in `apps/weavr` of the `weavr` repository, and `weavr-cli` was filled from it by an export. It has no releases and nobody installed from it: weavr.dev and its installers take the core and the command from the builds of `weavr`. Between two exports it fell behind, and whoever found it first saw old code and had to be sent elsewhere with a change.

## Options

1. **Go on with the export.** A second copy to care for, without a use.
2. **Move the work to `weavr-cli`, as ADR-0014 meant it.** Core and command are built, tested and released together; every change that touches both would need two pull requests in the right order.
3. **Keep the command line in `weavr` and archive the other repository.**

## Decision

Option 3. The command line and the terminal interface live in `weavr`, under `apps/weavr`. `weavr-cli` is archived: it can still be read, and a note at its top leads to `weavr`.

## What of ADR-0014 stays valid

| Of ADR-0014 | Now |
| --- | --- |
| The row `weavr-cli` in its table, and with it the number of four repositories | **Superseded.** `weavr` holds the core and the command line; `weavr-app` and the closed repository are as they were |
| 1 and 2: the interfaces talk to the core only over the local channel, and hold no server connection, no credentials and no policy decisions | Valid, for the command line too. One repository is no reason to reach into the core |
| 3: a fix in the core needs no change in the command line or the app, and the other way round | Valid |
| 4: command line and core are installed together, app and core are installed together | Valid |
| 5: the relay and the web client are closed source | Valid |
| The local channel is versioned (WR-CODE-13, WR-CODE-18) | Valid. The app is released on its own, and a running service can be older than the command that was installed after it |

## Consequences

- The boundary between command and core is no longer a boundary between repositories. The tests of `apps/weavr` keep it: of our packages the command may use only `weavr-client` and `weavr-types`, and nothing for the network.
- The name of the package stays `weavr-cli`, and the command stays `weavr` (OQ-04). Only the repository goes.
- The licence of what was published in `weavr-cli` does not change (ADR-0003).
- Links to `weavr-cli` lead to an archived page; new texts point to `weavr`.
- Updated files: `10`, `51`, `adr/README.md`, status of ADR-0014.
