# Weavr documentation

**Status — in development.** These documents describe the intended behaviour. Part of it works today; the repository's README says which part. Commands and messages here are design examples.

Weavr brings two ways of working into one tool:

- **Local use, no account.** Manage terminal sessions with workspaces, tabs and panes. No sign-up.
- **Team use, with an account.** Log in, create a team and share sessions with it. Capabilities and the approval system decide what the other side can do.

These documents are kept in the public `weavr` repository, in English (ADR-0015). They cover the core, the CLI and the App. The relay and the web client are a closed service (ADR-0014); only their protocol is described here.

## Folders

| Folder | Content | When does it change? |
| --- | --- | --- |
| [`kb/`](kb/) | Knowledge base: product invariants, architecture, module boundaries, standards, decisions | Rarely; when a rule changes |
| [`kb/adr/`](kb/adr/README.md) | Architecture and product decision records | With each new decision |
| [`specs/`](specs/) | Design of module slices (`YYYY-MM-DD-<module>-<n>.md`) | In every slice |
| [`plans/`](plans/) | Implementation plan of an approved spec. Plans from before ADR-0015 were not carried over | In every slice |
| [`wiki/`](wiki/README.md) | The wiki that weavr.dev shows, for people who use Weavr or write mods. The Turkish pages are translations for users, like the message catalogs | When what people see or do changes |
| `notes/` | Research and experiment records from before a spec. Not decisions. Created with the first new note; earlier notes were not carried over | As needed |

**The knowledge base is the rule, code is the implementation.** If they disagree, the ✅ rule holds and the code is fixed. The knowledge base keeps only the "why and rule" information that seldom changes; the inside of a module is in that module's spec.

## Status labels

Every important item carries one of these labels.

| Label | Meaning | How is it applied? |
| --- | --- | --- |
| ✅ **Decision** | Approved. The date and who decided are written | A firm rule |
| 🟡 **Proposal** | Not approved yet | Followed by default, mentioned in the PR |
| ❓ **Open** | No decision. It has an `OQ-nn` id in [`90`](kb/90-open-decisions.md) | Ask before writing code |

## File map

| # | File | Content |
| --- | --- | --- |
| 00 | [Product](kb/00-product.md) | Purpose, ways of use, product invariants, out of scope |
| 01 | [Glossary](kb/01-glossary.md) | Terms, code names, the module that owns a concept |
| 02 | [Working guide](kb/02-working-guide.md) | Development flow, rules and limits for people and AI, Git, specs and reviews |
| 10 | [Architecture](kb/10-architecture.md) | Components, connections, architecture principles, where data lives |
| 11 | [Platforms and distribution](kb/11-platforms-and-distribution.md) | Surfaces, platform order, ways of running, updates |
| 13 | [Modules](kb/13-modules.md) | Module map, ownership, allowed dependencies, spec map |
| 14 | [Roadmap](kb/14-roadmap.md) | Steps, versions, the acceptance condition of each step |
| 30 | [Interface standards](kb/30-interface-standards.md) | Shared design rules for CLI, TUI and web |
| 50 | [Coding standards](kb/50-coding-standards.md) | Code, layer and contract rules, independent of language |
| 51 | [Rust standards](kb/51-rust.md) | Workspace, packages, errors, tests and tools |
| 54 | [Test strategy](kb/54-test-strategy.md) | TDD, test levels, required scenarios |
| 60 | [Security](kb/60-security.md) | Security and authorization principles, data classes, threat model |
| 90 | [Open decisions](kb/90-open-decisions.md) | Topics waiting for a decision (`OQ-nn`) |

Numbering: `0x` general, `1x` architecture, `3x` interface, `5x` code, `6x` security, `9x` tracking. A new file takes a free number in its range and is added to this table.

## Task → files to read

`01` and `02` are assumed to be read for every task.

| Task | Read |
| --- | --- |
| Getting to know the project | 00, 10, 14 |
| Writing or reviewing a module spec | 13, 10, the [spec template](specs/_template.md), earlier slices of the module |
| Grants, approval or sharing | 60, [`policy-1`](specs/2026-12-21-policy-1.md), [`policy-2`](specs/2026-12-22-policy-2.md) |
| Messages, delivery or the link | 10, 50 → Contract standards, [`protocol-1`](specs/2026-12-21-protocol-1.md) |
| Designing a command or a screen | 30, the module's spec |
| Writing code | 50, 51, 54, the module's spec and plan |
| Writing tests | 54, 51 → Tests, the spec of the module under test |
| Preparing a version or a release | 14, 11 |
| Proposing a decision or a rule | The update rules below, the [ADR index](kb/adr/README.md) |

## Topic → owning file

A rule is written only in the file that owns it. Other files do not repeat it; they refer to its id (for example "WR-SEC-03").

| Topic | Owner |
| --- | --- |
| Purpose of the product, ways of use, product invariants (`WR-PRD`) | `00` |
| Terms, code names, the module that owns a concept | `01` |
| Development flow, Git, PR, spec and review rules, what never enters the repository | `02` |
| Components, architecture principles (`WR-ARC`), where data lives | `10` |
| Surfaces, platform order, ways of running | `11` |
| Module responsibilities, allowed dependencies, spec map | `13` |
| Steps and versions | `14` |
| Interface rules (`WR-UI`) | `30` |
| Code and contract standards (`WR-CODE`) | `50` |
| Rust rules (`WR-RS`) | `51` |
| Test rules (`WR-TEST`) | `54` |
| Security and authorization principles (`WR-SEC`), threat model | `60` |
| Open decisions (`OQ`) | `90` |
| Details of the capability catalogue and approval modes | Specs of the `policy` module |
| Message envelopes and error codes | Spec of the `protocol` module |

## Update rules

1. The knowledge base changes like code, through a branch and a PR; nothing is written directly to `main`.
2. **The knowledge base has its own PR (🟡).** A PR that changes files in `docs/kb/` carries no spec, plan or code. A lasting decision from a spec enters the knowledge base in a separate PR after the spec is approved. The founding change is the only exception; there too, knowledge base and specs are in separate commits.
3. An architecture or product decision becomes a new record under `kb/adr/`. The old record is not deleted; its status becomes "Superseded by: ADR-nnnn".
4. Rule ids (`WR-…`) and open decision ids (`OQ-nn`) are not reused. A rule that is removed stays, struck through, with a note.
5. Every knowledge base file starts with a `Last updated` line.
6. A decision line carries the date and who decided: "✅ 2026-12-21, decided by: founder".
7. Everything here is in English (ADR-0015). What must never be written here is listed in [`02`](kb/02-working-guide.md#what-never-enters-the-repository).
