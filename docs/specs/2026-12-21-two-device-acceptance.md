# Two-device acceptance tests — permitted questions and answers

> Version: v2 · Date: 2026-12-21 · Status: 🟡 Draft — waiting for the founder's approval · Kind: cross-cutting document; the acceptance condition of step B4
> People in the examples are fictional.

## Hypothesis

From their own agent, Elif can ask Deniz's running agent a question. After Deniz's approval, an answer based on the context of the right session comes back to the same conversation. The users change no local network settings.

## Preparation

- Connect two Windows computers to different networks. One can use a mobile hotspot. Nothing may depend on a VPN or port forwarding.
- Add two test accounts to the same team. Do not add the third account; keep it for the test of refused access.
- Give Deniz's two test sessions, which have the same alias, different sample facts that are not sensitive. For example, the required field is `expiresAt` in one and `validUntil` in the other. Do not put these facts in a shared file or in the question.
- Write down the client and adapter versions, the devices, the time of the test and the made-up project name.

## Procedure

1. Both users log in on their own device. In the first check Elif sees no session.
2. Deniz gives Elif a time-limited ask grant for the first session only.
3. Elif asks their own agent to find out the required time field in the login response.
4. Deniz sees where the question comes from, accepts it and reviews the draft answer. Sample facts that have nothing to do with the question are removed.
5. Check that the answer Elif gets contains `expiresAt` and carries nothing from the other session. Write down the target session id and the answer source.
6. Deniz revokes the grant. A new request from the same user is refused.

## Acceptance tests

| No | Trial | Passes when | Module |
| --- | --- | --- | --- |
| T01 | Connection on two separate networks | Both devices are visible without extra network software or an open incoming port | `relay` |
| T02 | A question to a real agent | The approved answer from the right live session reaches the same conversation | `adapter`, `conversation` |
| T03 | An account without a grant | The private session is not listed and the question is not delivered; the answer does not reveal that the session exists | `policy`, `team`, `protocol` |
| T04 | Revoking while the answer is pending | The check right before sending stops the draft from leaving | `policy`, `conversation` |
| T05 | A busy target | Running work is not interrupted; the question stays in the inbox | `adapter`, `conversation` |
| T06 | An offline target | The sender sees that it was not delivered | `relay` |
| T07 | A lost receipt and a retry | The same question causes no second model call | `protocol`, `relay`, `conversation` |
| T08 | The capability limit | With an ask grant no work can be started, the terminal cannot be viewed and nothing can be typed into it; the agent that answers changes no file | `policy`, `adapter` |
| T09 | The owner declines | The draft is not sent; the sender sees the declined state | `conversation` |
| T10 | Closing a session and opening it under the same name | The earlier grant does not move to the new session | `session`, `policy` |
| T11 | Looking at the data | Server records contain no question, answer, local file path or credential | `relay`, `conversation` |
| T12 | Removing a device from the account | The open connection closes and cannot be used without a new login | `identity`, `relay` |

## Decision

For each row write passed, failed or not tried, with short evidence. The trial has not been run yet. Measure delivery time, the time a person takes to approve and the model's answering time separately. A successful exchange of messages between people confirms only the transport; T02 needs a call to a real agent and the right context.

If T02 cannot be met, show the "answer with a chosen summary" way separately and with its own label. Look at the result before changing the scope of the product. If T03, T04, T08 or T11 fails, do not go on to a trial with real team data.

This matrix does not test local use without an account; the acceptance conditions of steps B1 and B2 cover that.

These tests were written before ADR-0013. With an accepted question that goes to the open agent, there is no draft to review in step 4, and the statement in T08 that the answering agent changes no file holds only for the read-only run.

[Documentation index](../README.md) · [Roadmap](../kb/14-roadmap.md) · [Module map](../kb/13-modules.md)
