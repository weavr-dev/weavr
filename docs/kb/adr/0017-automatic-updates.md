# ADR-0017: Automatic updates

- **Status:** Accepted · amended by: ADR-0023 (point 2 of the decision, and what the SHA-256 protects against) · ADR-0024 (after a yes the check is no longer the only request without an account; what it says of the check itself holds)
- **Date:** 2026-12-22
- **Decided by:** Founder
- **Related:** WR-PRD-01, WR-ARC-01, WR-ARC-03, ADR-0012, ADR-0014

## Context

A new version meant running the installer again. Many users would stay on an old version, and separately released programs (ADR-0014) work best when they are recent. But the local service owns running sessions; replacing it carelessly would end people's work.

## Options

1. **Only tell the user** that there is a new version.
2. **Update by itself, including a restart of the service.** Always current, but it ends sessions.
3. **Update by itself, but leave a running service alone.**

## Decision

Option 3.

1. The program checks weavr.dev for a newer release.
2. It downloads the release, verifies its SHA-256 and installs it. If verification fails, nothing is installed.
3. An update **never ends a running service or its sessions on its own.**
4. Automatic updates can be turned off.

## Consequences

- After an update, a service that is still running stays on the old version until it is restarted. Programs of different versions must understand each other or say clearly what to do (WR-CODE-13).
- The check is the one request that an installation without an account makes; WR-ARC-03 names it as an exception. Nothing local depends on it: without a network, or with updates turned off, every local feature works (WR-PRD-01).
- 🟡 Proposal: the check sends nothing about the user, the sessions or the projects.
- The SHA-256 comes from the same place as the download. It protects against a damaged or mixed-up file, not against a compromised release site; signed files (ADR-0012) are still needed for that.
- Updated files: `00`, `10`, `11`.
