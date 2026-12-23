# Contributing to Weavr

Weavr is in early development. Start with the [documentation index](docs/README.md). The full working rules are in the [working guide](docs/kb/02-working-guide.md); this page is the short version. Everything in the repository is in English.

## What is welcome right now

- Bug reports with the steps to see them, and small fixes.
- Missing test cases and unclear permission rules in the specs.
- Corrections to examples, wording and links.
- Evidence for an [open decision](docs/kb/90-open-decisions.md), such as an experiment with a terminal library or an agent provider.

Typo fixes, examples and reproducible tests can come directly as a pull request. A change to the protocol, the permission model or a module boundary starts as a design discussion and a spec.

## How a change moves

1. **Spec.** What will be built and why, in `docs/specs/`. One module, one slice.
2. **Plan.** How it will be built, in `docs/plans/`, after the spec is approved.
3. **Tests first.** Write a failing test, make it pass, then tidy.
4. **Pull request.** Never commit, push or merge directly to `main`.

Changes that do not alter behavior (a typo, a one-line obvious fix) skip the spec; say so in the pull request.

## Branches and commits

- Branch from `main`: `feature/<github-user>/<short-description>` or `fix/<github-user>/<short-description>`. Lowercase, ASCII, hyphens.
- Use Conventional Commits for commit and pull request titles: `feat(policy): …`, `fix(session): …`, `docs(kb): …`, `docs(spec): …`, `test: …`, `ci: …`. The title says what changed.
- Keep each change focused on one problem.

## In every pull request

1. Use fictional accounts and synthetic terminal output in examples. Keep credentials, real terminal histories and personal data out of the repository; the full list is under [what never enters the repository](docs/kb/02-working-guide.md#what-never-enters-the-repository).
2. Update the relevant spec or knowledge-base file, and the README if the user experience changes. Knowledge-base changes go in their own pull request.
3. Describe the expected behavior, what you checked, and anything still untested.
4. For permission changes, describe what happens if access expires or is revoked while a request is pending.
5. If an AI tool helped, say which behavior you verified yourself and which tests you ran. Responsibility stays with you.

For sensitive findings, do not open an issue: use GitHub's private vulnerability report on this repository (Security → Report a vulnerability).
