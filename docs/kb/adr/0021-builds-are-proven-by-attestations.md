# ADR-0021: Builds are proven by attestations; Windows files stay unsigned for now

- **Status:** Accepted · amended by: ADR-0023 (how an update checks what it downloads)
- **Date:** 2026-12-26
- **Decided by:** Founder
- **Related:** supersedes ADR-0012 · ADR-0014, ADR-0017

## Context

ADR-0012 chose a free signing service for open source projects. The application was refused, because the project is still young and small. So nothing says yet who made a file of Weavr: Windows warns about an unknown publisher, and the SHA-256 beside a download says only that the file arrived as it was published.

## Options

1. **Apply again later, and offer only the SHA-256 until then.** Costs nothing and changes nothing.
2. **Buy a certificate.** Windows then names a publisher. It costs money every year, and the project is at its beginning.
3. **Attestations of GitHub.** The workflow that builds a file has GitHub record, signed, where the file comes from. Free for public repositories. Windows does not know them.

## Decision

Option 3.

1. The builds of `weavr` and `weavr-app` that people get carry an artifact attestation, made by the workflow that built them. On the day of this decision none does yet.
2. The files for Windows stay unsigned for now. A paid certificate remains possible; buying one is a decision of its own.
3. Every text about it is plain: an attestation is not called a signature of the program, and it is spoken of as something that exists only once releases carry it.

## What an attestation proves, and what it does not

| It proves | It does not prove |
| --- | --- |
| That a file with exactly this content was built by a named workflow, in a named repository, from a named commit | That the source or the program is harmless. It says where a file comes from, not what it does |
| The same for a copy from anywhere, since it depends on the content of the file and not on where it was downloaded | Anything to Windows, or to anybody who does not check it |

Note of 2026-12-26: the commit it names is the one on which the run began. For the build for Apple silicon, which comes later than the others, that can be a later commit of `main` than the source of the build. `manifest.json` in the release names the right one.

## Consequences

- **The warning stays.** Windows goes on asking about an unknown publisher, and an antivirus program may block the installer. The way to install by hand stays, and so do the sentences that say why.
- **The update goes on as it is.** It compares a SHA-256 that comes from the same place as the download; ADR-0017 says what that protects against and what not. It does not check an attestation. Whoever wants to know checks it by hand.
- **The section "Code signing policy" is not needed any more.** Who releases, and which connections the programs open, is still told where people download, because it is good to know without a signature too.
- An attestation needs nobody's approval by hand, so every build that people get can carry one, not only a numbered release. Two-factor authentication for the accounts that can release stays (🟡): an attestation is worth as much as the care about who can change the source and the workflows.
- Updated files: `11`, `60`, `adr/README.md`, status of ADR-0012.
