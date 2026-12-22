# 02 · Working guide

> Last updated: 2026-12-22 (v1.1) · The same rules apply to people and to AI contributors.

## Purpose

Whoever does the work, with whatever tool, the result must follow the same architecture and the same rules. The biggest risk is that gaps get filled with assumptions that look reasonable and are wrong. This guide closes those gaps.

## Development flow (ADR-0004)

**No production code is written before the spec and the plan are approved.**

Rules here without a ✅ are 🟡 proposals: they apply by default and become final with the founder's approval. Splitting the work into modules and specs, the `main` rule (✅ 2026-12-21, decided by: founder) and public documentation in English (✅ 2026-12-22, decided by: founder, ADR-0015) are explicit decisions.

```mermaid
flowchart LR
  A[1. Brainstorm] --> B[2. Spec<br/>docs/specs/]
  B --> C{Approved?}
  C -- no --> A
  C -- yes --> D[3. Plan<br/>docs/plans/]
  D --> E{Approved?}
  E -- no --> D
  E -- yes --> F[4. TDD<br/>red → green → tidy]
  F --> G[5. PR and review]
```

| Step | What happens | Output |
| --- | --- | --- |
| 1. Brainstorm | The need, the options and the trade-offs are discussed. For module work this starts with the module boundary ([`13`](13-modules.md)) | A clear need |
| 2. Spec | What will be done and why, using the [template](../specs/_template.md) | `docs/specs/YYYY-MM-DD-<module>-<n>.md` |
| 3. Plan | How it will be done: the order of PRs and the first red test of each step | `docs/plans/YYYY-MM-DD-<module>-<n>.md` |
| 4. Development | The plan is carried out step by step, tests first ([`54`](54-test-strategy.md)) | Code and tests |
| 5. PR | Reviewed against the spec and the plan | PR |

**Approval** is the founder's explicit yes. When a second maintainer joins, changes to permissions, the protocol and distribution also need an independent review.

**Exception.** Work that does not change behaviour (a typo, an obvious one-line fix, a dependency update) needs no spec. The PR says "no spec needed: <reason>".

**Exploration code.** Throwaway code written to test an assumption (a spike) is outside this flow and does not enter `main`. What was learned goes to `docs/notes/`; the lasting code is written again with TDD.

## What never enters the repository

This holds for code, documents, examples, commit messages and PR text, in every public Weavr repository.

| Never | Why, or instead |
| --- | --- |
| Credentials: keys, certificates, environment files, connection details of a live system | They belong in the operating system's secure store or in protected release settings |
| Server internals: the relay's and the web client's source, hosting, addresses, deployment, database and operations | That part is closed (ADR-0014). Public documents describe only what a client sends, receives and may rely on. The public addresses are weavr.dev and app.weavr.dev |
| Personal data, customer data, real terminal output or real project paths | Use fictional people and synthetic data |
| Instruction and settings files of a particular AI tool or editor | Rules for everyone live in this guide |
| Names, text or code of other products we looked at for ideas | Describe our own behaviour in our own words. Supported providers and declared dependencies may of course be named |

If one of these gets in, do not only delete it: tell a maintainer at once, because history keeps it. A credential that was exposed is replaced.

## Rules

### Knowledge and decisions

1. **Do not invent.** If a rule, a threshold or a behaviour is not in the knowledge base, do not assume it. Ask the founder; if there is no answer, record it in [`90`](90-open-decisions.md) as an open decision and mark the code with its id: `TODO(OQ-06): waiting time of an approved answer is undecided`.
2. **Follow the labels.** ✅ is a firm rule. 🟡 is the default, and the PR says "🟡 proposal applied". For ❓, ask first.
3. **Name the id.** Code, tests and PR descriptions that apply a rule mention its id (`WR-…`) or the spec's acceptance criterion.
4. **Follow the glossary.** Check [`01`](01-glossary.md) before giving anything a new name.
5. **Do not hard-code what can change.** Time limits, request limits and approval modes come from configuration or from a record.

### Code

6. Layer and module boundaries are as in [`10`](10-architecture.md), [`13`](13-modules.md) and [`50`](50-coding-standards.md). A new layer or module needs an ADR.
7. Ask the founder before adding a dependency. The PR states the reason and the licence.
8. **Code comes test first (TDD).** Write the failing test, show that it is red for the expected reason, then write the code.
9. The security principles ([`60`](60-security.md)) are not negotiable.

### Git

10. **No direct commit, push or merge to `main`** (✅ 2026-12-21, decided by: founder). Every change, including documents and configuration, comes from a branch through a PR.
11. An AI contributor does not merge its own PR. A person merges.
12. An AI contributor does not push or open a PR unless the user asked for it (🟡).
13. **Branch name:** `<type>/<github-user>/<short-description>`. Lower case, ASCII, words joined with `-`. The type is only `feature` or `fix`; the commit title, not the branch, carries the kind of change. Example: `feature/example-user/policy-1-spec`.
14. **Commit titles follow Conventional Commits,** in English (ADR-0015). The title says what changed; empty titles such as "fixes" or "update" are not used. The message describes the change only: no attribution or "made with" lines for a tool, and nothing about credentials beyond what the change needs.

    | Type | Use | Example |
    | --- | --- | --- |
    | `feat(<module>)` | New behaviour | `feat(policy): deny requests on an expired grant (WR-SEC-04)` |
    | `fix(<module>)` | Bug fix | `fix(relay): do not deliver a repeated message twice` |
    | `docs(kb)` | Knowledge base | `docs(kb): 13 — module map and allowed dependencies` |
    | `docs(spec)` | Spec | `docs(spec): policy-1 v1 — capability catalogue and approvals` |
    | `docs(plan)` | Plan | `docs(plan): session-1 implementation plan` |
    | `test`, `refactor`, `ci`, `chore` | Work that does not change behaviour | `ci: run the permission matrix on every PR` |

15. `git push --force` is forbidden on a shared branch. On your own branch use `--force-with-lease`.
16. Branches are short-lived. PR titles follow Conventional Commits too. A change beyond about 400 lines is a candidate for splitting.

### Security and data

17. Real personal data, customer data, secret keys and connection details of a live system are not written into a prompt, not handed to an AI as a file and not put in the repository. Examples use fictional accounts and synthetic terminal output.
18. An AI contributor does not do anything irreversible (bulk deletion, rewriting history, forced push) without explicit approval.
19. An AI contributor is not run with write access to a live or shared environment.

### Keeping the knowledge base

20. At the end of a conversation that led to a decision, an AI contributor proposes the knowledge base update. It does not change ✅ items on its own.
21. If code and the knowledge base disagree, tell the founder before fixing either.
22. **No repetition.** A rule is written only in the file that owns it ([documentation index](../README.md#topic--owning-file)).
23. **A knowledge base rule does not lean on a spec item.** The knowledge base stands on its own. The source of a decision is its date and who decided, not an item number in a spec. The spec map and pointers such as "details are in that module's spec" are exempt.

### Specs

24. **One module, one slice.** A spec is one deliverable part of one module. A large module comes in several specs (`policy-1`, `policy-2`). The upper limit is about 5,000 words; 10–15% over is accepted with a reason in the PR, more than that is split.
25. **Boundary first.** A module spec starts with the module boundary, before commands and screens: concepts owned, boundary crossings, interfaces provided and expected.
26. **A sharp boundary.** A spec refers only to its own items, to knowledge base rules and to published interface names of other modules. It does not cite item numbers of another spec or redefine another module's concept. The ids of the cross-cutting acceptance document (`T01`–`T12`) are exempt; they show which end-to-end test covers an acceptance criterion.
27. **No unrequested decisions.** A new concept, role or rule the founder did not ask for is not buried in a spec; it is written as a 🟡 proposal or an open question. A command, screen or message field that cannot be tied to an acceptance criterion is not added.
28. **Version and slice are in the header.** `Version: v1`, `Slice: 1/?`. Change history is not written in the spec; Git has it.
29. **Open questions get closed.** Before a spec is approved, every open question is either answered or moved to "Known gaps" with a reason, a target and the founder's approval.
30. **Vertical slice.** A slice delivers behaviour end to end: the rule, the contract, the command, the screen if there is one, and the tests come together.

### Language (ADR-0015)

Everything in the repository is in English: documents, code, comments, commits, PRs. Text shown to users comes from message catalogs, which also hold the translations. Conversations with the founder may be in any language; what is decided there is written down here in English.

## Spec review: one round (🟡)

1. The reviewer reads the spec once from start to end and writes all findings at once.
2. Each finding is either **Blocking** or a **Suggestion**. Blocking: a wrong decision, a breach of a ✅ rule, a risk to security or of data loss, redefining another module's concept, a breach of rules 24–29.
3. The second round checks only the fixes. No new Suggestions are written. A new finding is written only if it is Blocking.
4. A decision that was already made is not reopened in review.

## Pull request

The description covers: what changed, why, which spec and plan, how it was tested, the effect on data, and how to go back. For a PR prepared with AI, the author states which behaviour they checked themselves and which tests they ran. Responsibility stays with the person.

## Definition of done

Work is done when:

1. There is an approved spec and plan, or the PR explains why none was needed.
2. It was developed with TDD, and tests confirm the acceptance criteria.
3. The PR was reviewed, entered `main` through a PR, and CI is green.
4. The slice is vertical: every surface reaches the same decision (CLI, MCP and web if there is one).
5. If there is a lasting decision, a separate knowledge base PR is open.
6. Open questions are answered, or deferred with a reason.
