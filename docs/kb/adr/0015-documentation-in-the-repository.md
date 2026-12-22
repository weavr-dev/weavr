# ADR-0015: The documentation lives in the repository, in English

- **Status:** Accepted
- **Date:** 2026-12-22
- **Decided by:** Founder
- **Related:** OQ-17 (closed), ADR-0004, ADR-0014

## Context

Until now the knowledge base and the specs were in Turkish and were kept out of the repository. Contributors and their tools could not see the rules they were asked to follow. With public repositories, rules and limits have to be public, clear and readable for everyone.

## Options

1. **Keep the documents private.** Nothing to translate; outside contributors work blind.
2. **Publish them in Turkish with an English summary.** Two sources that drift apart.
3. **Publish them in English as the only source.**

## Decision

Option 3. The knowledge base, decision records and specs live under `docs/` in the `weavr` repository, in English. Code, comments, commits and PRs are in English too. Conversations with the founder may be in any language; the result is written down in English.

The working guide ([`02`](../02-working-guide.md)) states the rules and limits for people and AI contributors: branch and PR flow, spec → plan → test first, commit rules, who merges, and what never enters the repository.

## Consequences

- A knowledge base change is a normal PR and can be reviewed in public.
- Everything written here is public. The list of what must stay out (credentials, server internals, personal data, tool-specific files, names of products used as inspiration) is binding.
- Specs about the server's inside, and earlier plans and notes, were not carried over.
- Text shown to users is not affected: it comes from message catalogs in English and Turkish.
- Updated files: `README.md`, `01`, `02`, `50`, `90`.
