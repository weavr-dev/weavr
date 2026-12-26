# ADR-0023: An update is installed only if weavr.dev and GitHub name the same file

- **Status:** Accepted
- **Date:** 2026-12-26
- **Decided by:** Founder; the points marked 🟡 under delegated approval
- **Related:** amends ADR-0017, and ADR-0021 where it says that the update goes on as it is · WR-PRD-01, WR-ARC-03, `update-3`

## Context

An installed Weavr takes the list of releases, the build and the SHA-256 it compares from weavr.dev. ADR-0017 says openly what that means: it finds a damaged file, not a change made at weavr.dev itself. Since updates come by themselves, one place decides what every computer installs. The releases at GitHub name the SHA-256 of the same builds, and GitHub is run by others, with other access.

## Options

1. **Leave it as it is.** One place decides what runs on every computer.
2. **Sign the releases, and check the signature in the program.** The strongest of the three, as long as the key is not kept where the releases are made. Somebody has to keep it, sign with it and be able to replace it. None of that exists yet.
3. **Ask a second place.** Nothing to keep and nothing to buy. It adds a second place that has to be reachable, and it does not help if that one is taken over.

## Decision

Option 3. An update is installed only if the release at GitHub names the same SHA-256 for that version and that system. If GitHub cannot be reached, has no such release or no build for that system in it, or names another SHA-256, nothing is installed.

- 🟡 There is no switch that turns the check off.
- 🟡 GitHub is asked only when weavr.dev lists something newer, and before anything of it is downloaded.
- 🟡 The program makes the address itself; the list of weavr.dev cannot change where it asks.
- 🟡 Another SHA-256 is said on every surface until it is cleared up. The other cases are quiet and tried again within the hour.
- 🟡 A release with a lower number than the installed one is never an update.

## What this does not protect

- **The first installation.** The one-line command runs a script from weavr.dev, and that script compares with weavr.dev only.
- **Somebody who can publish at GitHub in our name.** weavr.dev takes its builds from there, so both would agree. Option 2 would help, and it stays open.
- **New versions that are held back.** Whoever controls weavr.dev can offer nothing new, and nobody is told.

## Consequences

- **A network that blocks GitHub gets no automatic updates any more.** Weavr says so and names the way by hand, the installer.
- **The addresses are a promise to every installed copy:** the repositories `weavr-dev/weavr` and `weavr-dev/weavr-app`, the tags `v<number>` and `app-<number>`, and the names of the files with the SHA-256. If one of them changes, those copies stop updating and have to be installed by hand.
- **A release has to be at GitHub under its own number.** One that is offered at weavr.dev only is not installed. A number is never given to two builds.
- GitHub learns that a Weavr at that network address is about to go to that version, and for the desktop app also the system. It is told no account, no name of the computer and no version that runs there. WR-ARC-03 names GitHub from now on.
- The update still does not check an attestation (ADR-0021). Whoever wants to know which workflow built a file checks it by hand.
- Installed programs do not know the check yet. They install the first release that has it as before; from then on it holds.
- Updated files: `00`, `10`, `11`, `13`, `60`, `adr/README.md`, a note in ADR-0017 and in ADR-0021.
