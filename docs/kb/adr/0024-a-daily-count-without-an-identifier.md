# ADR-0024: A daily count, only after a yes and without an identifier

- **Status:** Accepted
- **Date:** 2026-12-26
- **Decided by:** Founder, for what is sent, that nothing is sent before a yes, and that one press in the settings turns it off; the points marked 🟡 are proposals
- **Related:** amends ADR-0001 and ADR-0017 where they name the only request without an account, and ADR-0019 where it says that the local service knows nothing of mods · WR-PRD-01, WR-ARC-03, WR-SEC-07, OQ-26, `count-1`

## Context

Weavr can be used without an account, and then nobody can see that it is used. Downloads count every update and every machine that builds. The rule in `50` says that usage measurement is off by default and that turning it on is the user's choice.

## Options

1. **Measure nothing.** Nothing has to be explained. What is worked on is then decided without knowing on which systems, in which versions and with which mods Weavr is used.
2. **Ask each person first,** and send nothing without a yes. The numbers are smaller and stand only for those who said yes.
3. **On by default,** with a notice and a switch. The numbers are larger.
4. **Count the look for a new version.** Nothing new is sent. But that look promises to say nothing about the computer, and the promise would have to be broken for this.

## Decision

Option 2. Once a day the program tells its version, its operating system and which public mods are on, **if its user said yes to a plain question.** There is no identifier, and nothing about projects, accounts, sessions or files. One press in the settings turns it off again.

Option 3 was considered and not taken. People give Weavr their terminals, and a program that sends something before they agreed loses more trust than the larger numbers are worth. In the EU a consent may also be needed for this, even without personal data.

- 🟡 It is asked once on a computer, beside the work and never in its way, with a yes and a no that look the same. No answer means no. A no is final, and nobody is reminded.
- 🟡 A yes is about what was shown. If a message is ever to say more, that is a new decision and a new question; an old yes then sends nothing.
- 🟡 The local service sends it, for all surfaces, so that a computer counts once. A module of its own, `count`, owns it. The look for a new version stays as it is.
- 🟡 "Public" means in the public gallery. Each mod is sent alone, because a list of mods that comes every day could be recognised.
- 🟡 At the other end only sums by day are kept. The network address is not written down with a message. That is checked by hand on the real way before the first release that can send; if it is not so, nothing is sent until it is.
- 🟡 It goes to app.weavr.dev, on a path of its own.

### Where it goes

weavr.dev, where the look for a new version goes, only hands out files and cannot take a message. Two places are left:

1. **The address of the service, app.weavr.dev** (chosen, 🟡). It is there and looked after. The price: so far nothing connected to that address without an account, and this becomes the one exception, for those who said yes. So the request has nothing in common with the link of an account: no cookie, no credential, no shared connection, no name of a program. The service does not bring the two together.
2. **An address of its own.** The sentence would stay whole, and a network could block the count alone. But it is one more address that has to be run and protected, for a few short messages a day, and it hides nothing more: the same people would run it. Not now.

**The address is fixed in installed programs,** so the choice lasts. Moving later is possible: a new release sends to the new address, and the old one goes on being answered as long as copies are in use that know only that one. A forwarding would not do, because the program follows none.

## Consequences

- **The numbers mean "computers whose user said yes",** not all computers, and it says so wherever they are explained. How many said no is not known, because nothing is sent about them.
- They are estimates. Without an identifier the same computer cannot be recognised, so there is no number for a week or a month, and somebody can send false messages. That is the price, and it is accepted.
- "Once a day" is kept by the computer itself, in a file of its own.
- A message carries no id for finding repeats, unlike WR-CODE-15 asks of other requests: that id would be the identifier. So a message is sent once at most, and rather lost than sent twice.
- Local use depends on it for nothing: without a network, or without a yes, everything works as before (WR-PRD-01).
- This record does not say that the law is met. The page about privacy, and who is named there as responsible, stay for a lawyer (OQ-26).
- Updated files: `00`, `01`, `10`, `11`, `13`, `50`, `60`, `90`, `adr/README.md`; notes in ADR-0001, ADR-0017 and ADR-0019.
