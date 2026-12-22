# ADR-0004: Development flow — spec, plan, TDD, PR; nothing goes directly to `main`

- **Status:** Accepted (items 3 and 5) · Proposed (items 1, 2 and 4)
- **Date:** 2026-12-21
- **Decided by:** Founder
- **Related:** `02`, `54`, WR-TEST-01

## Context

The project is developed step by step and largely with AI tools. Different sessions and different tools must follow the same rules. In areas such as permissions and the protocol, a wrong assumption is expensive.

## Options

1. **Straight to code.** A fast start; decisions get lost in the code and every session makes its own assumptions.
2. **Approved spec → approved plan → tests first → PR.** In every slice, what will be done and why is written and approved first.

## Decision

Option 2.

1. No production code is written before the spec and the plan are approved.
2. Code comes test first.
3. Direct commits, pushes and merges to `main` are forbidden; every change comes with a branch and a PR.
4. An AI contributor does not merge the PR.
5. Decisions live in the knowledge base and module design in specs; work is split into modules and slices.

Items 3 and 5 are the founder's explicit decision. Items 1, 2 and 4 are proposed and await the founder's approval; until then they apply by default. Writing tests first was already in the plan of the first design.

## Consequences

- Every module slice comes with a spec and a plan; the spec map is in `13`.
- Until branch protection is set up in the repository settings, discipline keeps the rule. With a single maintainer a second person's approval cannot be required; CI and a written checklist apply.
- Small work that does not change behaviour needs no spec; the reason is written in the PR.
- Updated files: `02`, `54`.
