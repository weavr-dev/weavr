# 54 · Test strategy

> Last updated: 2026-12-21 (v1.0) · Status: 🟡 Proposal (ADR-0004); applied by default · In Rust: [`51`](51-rust.md) → Tests

## TDD

Code follows the steps of the approved plan, tests first:

1. **Red.** Write the test that describes the behaviour and run it; see it fail **for the expected reason**. A compile or import error does not count as red.
2. **Green.** Write the smallest code that passes the test.
3. **Tidy.** Improve the design while the tests are green.

AI tools do not move to production code before showing the red test output. A change in behaviour without a test does not enter `main`. Exploration code is outside this rule, but does not enter `main` either.

## Levels

| Level | What is tested? | How? |
| --- | --- | --- |
| Core (unit) | Permission decisions, state transitions, time and limit calculations | Pure; with a fake clock and fixed ids. At least one test for every `WR` rule and every acceptance criterion |
| Contract | Envelope validation, version compatibility, error codes | With example messages kept in the repository; examples of old versions are not deleted |
| Component | Local service, inbox, link client, relay | Fake adapter, fake clock, a real relay on the same machine |
| Permission matrix | Every capability × every surface × every grant state | The same table runs for CLI, MCP and web |
| End to end | A step's acceptance condition | Two real devices, two separate networks; [T01–T12](../specs/2026-12-21-two-device-acceptance.md) |
| Real provider | How an adapter behaves with a live agent | A separate environment with limited cost; not on every PR |
| Upgrade | Opening an old local data store with a new version | With data of the previous version |

## Rules

| Id | Rule |
| --- | --- |
| WR-TEST-01 | **A rule's test carries its id.** The test's name or description contains the id of the rule or acceptance criterion; searching for the id finds the rule, the code and the test together |
| WR-TEST-02 | **Edges are tested.** For rules with a time or a limit, test just before the edge, exactly on it and just after (the moment a grant ends, the moment a request limit is reached) |
| WR-TEST-03 | **Time is given.** Tests fix the clock; no test depends on the real one |
| WR-TEST-04 | **Test data is synthetic.** No real person's name, email, project path or terminal output |
| WR-TEST-05 | **A bug is first reproduced with a red test,** then fixed |
| WR-TEST-06 | **A flaky test** is quarantined and gets an issue; it is not ignored and not passed by running it again |
| WR-TEST-07 | **Surfaces give the same decision.** The permission matrix test runs on every PR; if one surface accepts what another refuses, the release stops |
| WR-TEST-08 | **Privacy is tested.** Marked sample text placed in a test is searched for in logs, measurements and server records; if it is found, the test is red |
| WR-TEST-09 | **Module boundaries are tested.** An architecture test checks that a module uses only the published interface of another one and that dependencies match the table in [`13`](13-modules.md) |
| WR-TEST-10 | **A passing fake adapter does not mean live support.** A provider enters the support table only when the real-provider tests pass |
| WR-TEST-11 | **The path without an account is tested.** Every PR confirms that local commands work without a network connection and without an account (WR-PRD-01) |
| WR-TEST-12 | **What was revoked does not come back.** Upgrade and restore tests confirm that a revoked grant and a removed device do not become valid again |

## Checks on every PR

| Check | Example that stops a release |
| --- | --- |
| Format, build, core tests | The process dies when the terminal size changes |
| Contract | An old message version is routed to the wrong session |
| Permission matrix | MCP accepts what the CLI refuses |
| Delivery and retry | A lost receipt starts a second paid model call |
| Privacy | Marked sample text shows up in a log |
| Path without an account | A local command asks for a login |
| Documents and examples | The quick start calls a command that was removed |
| Licences and dependencies | The licence of a packaged component is unknown |

Tests of outside contributions use the fake adapter and temporary test data. Release credentials exist only in the protected release process.

## Required scenarios

- **Grant:** account without a grant, expired grant, revoking while an answer is pending, a session reopened under the same name, an account removed from the team, a removed device.
- **Capability limit:** trying to start work, view or control with an ask grant; each is refused.
- **Delivery:** offline target, lost receipt, repeated message, same id with different content, approval while the connection drops.
- **Approval:** the owner declines, an unapproved draft does not leave, the grant ends during approval.
- **Local:** sessions survive closing and opening the interface; local commands work while the server cannot be reached.

[Documentation index](../README.md) · [Security](60-security.md)
