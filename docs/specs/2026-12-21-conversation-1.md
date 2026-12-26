# Spec: Questions and answers — request, inbox, draft and approval (`conversation-1`)

> Version: v1 · Slice: 1/? · Date: 2026-12-21 · Status: 🟡 Implemented under delegated approval (founder, 2026-12-21) · Module: `conversation` · Step: B4
> Knowledge base: WR-ARC-02, WR-ARC-06, WR-ARC-08 · WR-SEC-04 – WR-SEC-08, WR-SEC-14, WR-SEC-15 · WR-UI-03, WR-UI-09, WR-UI-11

**Labels:** ✅ a decision, with its date · 🟡 a proposal of this spec, becomes ✅ when approved · ❓ an open question

ADR-0013 and `conversation-3` later changed §3.1 steps 4–6 for questions the owner accepts by hand: the question goes to the agent open in the session, and accepting passes both gates. The text below describes the first design, which still applies to automatic acceptance and to agents whose input row is not recognized.

## 1. Module boundary

### 1.1 Concepts owned

| Concept (code name) | According to `01` | Reason |
| --- | --- | --- |
| Request (`request`) | `conversation` | Its life cycle is managed here |
| Conversation (`conversation`) | `conversation` | Keeps requests and answers together |
| Inbox (`inbox`) | `conversation` | The list of waiting requests |
| Draft (`draft`) | `conversation` | An answer that does not leave the device until approved |
| Answer source (`answer_source`) | `conversation` | The label that says how the answer was produced |

The rule of the gates (`intake_gate`, `release_gate`) is in `policy`; this module runs them.

### 1.2 Boundary crossings

| # | Step in the flow | From → to | What | Shape |
| --- | --- | --- | --- | --- |
| G-1 | The sender asks | surface → `conversation` → `relay` | Question envelope | Command (`Link.send`) |
| G-2 | The question reaches the target device | `relay` → `conversation` | Validated envelope | Extension point (`EnvelopeHandler`) |
| G-3 | The target session is checked | `conversation` → `session` | Is the session id still the same process | Query |
| G-4 | Decision and gate plan | `conversation` → `policy` | `Policy.decide`, `Policy.gate_plan` | Query |
| G-5 | A draft is produced | `conversation` → `adapter` | Question, target session, read-only execution | Command |
| G-6 | The answer is sent | `conversation` → `relay` | Answer envelope | Command |
| G-7 | A grant ends or is revoked | `policy` → `conversation` | Grant id | Event (listened to) |

### 1.3 Interfaces provided

| Interface | Shape | Meaning |
| --- | --- | --- |
| `Conversations.ask` | Command | Sends a question; returns the conversation id and the first state |
| `Conversations.get` | Query | Request, state and answer, open to the participants |
| `Conversations.cancel` | Command | The sender cancels a pending request |
| `Inbox.list` | Query | Requests waiting on the target device |
| `Inbox.accept`, `Inbox.decline` | Command | The intake gate |
| `Inbox.release`, `Inbox.discard` | Command | The release gate: sends the draft (as edited) or throws it away |

### 1.4 Interfaces expected

| Interface | Owner | Why |
| --- | --- | --- |
| `Policy.decide`, `Policy.gate_plan`; `policy.grant.revoked`, `policy.grant.expired`, `policy.grant.voided` | `policy` | G-4, G-7 |
| `Link.send`, `EnvelopeHandler` | `relay` | G-1, G-2, G-6 |
| `Envelope.build`, `Envelope.parse` | `protocol` | To build envelopes |
| `Sessions.find` | `session` | G-3 |
| `Agents.answer`, `Agents.features`, `Agents.state` | `adapter` | G-5 |

## 2. Problem, goal and scope

**Problem.** Elif wants to learn something Deniz's agent knows. Deniz does not want to open the terminal history or have the agent's work interrupted. It must be clear which session the answer came from and what Deniz approved.

**Goal.** A question reaches the right session; the owner accepts; the agent produces a draft while running read-only; the owner reviews the draft and sends it; the answer returns to the same conversation.

**In scope.** The life cycle of a question, the inbox, the draft, running the intake and release gates, cancelling, declining, running out of time, unclear results, the answer source label, waiting of an approved answer.

**Out of scope.** Work requests are in a later slice. The list of team sessions and the status feed are in a later slice of `relay`. There is no automatic answer. Sharing attachments and history is closed.

## 3. Behaviour

### 3.1 Flow

1. Elif sends the question from the CLI, the web or through their own agent.
2. The server decides and forwards the envelope. Deniz's device checks the session id and puts the question in the **inbox**. The question does not mix with the terminal being typed in and is not given to the agent by itself (WR-SEC-06).
3. **Intake gate.** Deniz sees who the question is from and accepts or declines.
4. An accepted question goes to the adapter. If the agent is busy, running work is not interrupted; the question waits in line.
5. The agent runs read-only and produces a draft. The draft goes to no other account; if remote approval is off, it does not leave the device at all (§3.5).
6. **Release gate.** Deniz reads the draft and can remove parts that have nothing to do with the question, edit it, throw it away or send it. Right before sending, the grant is checked again (WR-SEC-04).
7. Elif sees the answer under the question and can pass it on to their own agent. This conversation starts no code change by itself on either side.

### 3.2 States of a request

| State | Meaning | What the sender can do | Final? |
| --- | --- | --- | --- |
| `delivered` | The target's inbox received it | Wait or cancel | No |
| `pending_approval` | The owner has not decided yet (at the intake or release gate) | Wait or cancel | No |
| `ready` | The owner approved the answer; the sender is not connected, the answer waits on the target device | Delivered once connected | No |
| `answered` | The sender's client received the answer | Open the conversation | Yes |
| `declined` | The owner declined. The reason is not told to the sender | Write a new question if needed | Yes |
| `cancelled` | The sender cancelled | — | Yes |
| `expired` | The request or the grant ran out of time | Ask for a new grant | Yes |
| `revoked` | The grant was revoked or became void | Ask for a new grant | Yes |
| `failed` | The agent was stopped or its terminal ended while it ran, or the result is unclear | Wait; the owner decides to run it again or decline | No |

Delivery states (`accepted`, `delivered`, `offline`, `rejected`, `unknown`) belong to `relay`; `delivered` marks the same moment in both. The sender does not see at which gate a request waits; both appear as `pending_approval`.

Rules:

1. **Running out of waiting time is not cancelling.** When `--timeout` ends, only the command stops waiting; the request lives on and can be asked about by its id.
2. **Cancelling is a separate command.** It does not delete an answer that was sent; delivered content cannot be taken back (WR-UI-11).
3. **If the grant ends, the request ends.** A pending request tied to a revoked, expired or void grant does not go on; an answer approved but not sent does not leave. A new grant does not send an old draft (WR-SEC-05).
4. **An unclear result is not run again.** If the process crashes while the agent is running, the request becomes `failed`. No second model call starts without the owner's decision (WR-SEC-15). The request stays `failed` until the owner decides or its time runs out.
   - 🟡 **A run for a draft that ends without an answer gives the question back,** for example when the tool's account is at its limit. The request waits for the owner as before (`pending_approval` for the sender), and the owner sees the reason. They can write the answer, decline, or let the agent try once more; nothing is tried again by itself.
5. **One question, one answer.** An answer does not trigger another tool or a new request by itself (WR-SEC-14). A follow-up question is a new request in the same conversation.

### 3.3 Where does an approved answer wait?

If the sender is not connected when the owner approves, the answer waits **on the target device** and the request becomes `ready`. The server keeps only the state, not the content. The answer is delivered when the sender connects while the target device is online; right before delivery the grant is checked again. If the request runs out of time, the waiting answer does not leave (🟡 D-2, ❓ OQ-06).

### 3.4 Answer source

| Label | Meaning |
| --- | --- |
| `live_session` | The answer was produced with the live context of the target session |
| `selected_summary` | The adapter could not use the live session; the answer came from a summary the owner chose, in a separate agent call |
| `owner` | The owner wrote the answer; no agent was asked (🟡) |

The two sources look different to the user. Even if `selected_summary` works, live-session integration does not count as verified.

Where Weavr cannot have the agent of a session answer (no verified read-only run, input row unknown), the question is not lost (🟡): it waits, also when the grant accepts by itself, the owner is told why, and writes the answer or declines. The owner may write the answer to any waiting question. The grant is checked as for an agent's answer.

### 3.5 Remote approval

The owner can always approve at the target device. Approving from another device or a browser depends on the **remote approval** setting on the target device; its rule is in `policy`.

- **While off (default):** the owner's other clients see only that a request is waiting (from whom, which capability, which session, time left). Question text and draft do not leave the device; the gates are run on the device.
- **While on:** question and draft are shown on the owner's logged-in client, temporarily in transit, and the gates can be run from there. The server does not store the content, but until there is encryption it can see it in transit. The screen that turns the setting on says so (❓ OQ-13).

## 4. Commands and screens

```sh
# Elif asks and waits for the answer; if the time runs out, the request id stays on the screen
weavr ask @deniz/frontend "Which fields are required in the login response?" --timeout 300
weavr conversation show req_104
weavr conversation cancel req_104

# Deniz opens the inbox
weavr inbox
weavr inbox accept req_104
weavr inbox decline req_104
weavr inbox release req_104          # shows the draft, asks for approval
weavr inbox discard req_104
```

Tools offered to local agents (MCP); every call passes the same decision point:

| Tool | Input | Result |
| --- | --- | --- |
| `ask_agent` | Target, question, waiting preference | Conversation id and state. The same tool as in the local agent tools; this slice widens the target to a session on another device |
| `get_conversation` | Conversation id | Messages open to the participants |
| `reply_to_agent` | Request id and draft | A draft put to the owner for approval. The tool cannot send the answer itself. **Not built:** Weavr makes the draft from the answer that the agent gives, so the agent needs no tool for it |

| Screen | Components | States |
| --- | --- | --- |
| Inbox (TUI, web) | List of requests (sender, session, capability, time left) → approval card of the selected one (the fields of WR-UI-03) → accept, decline | Loading, empty, error, offline |
| Draft approval (TUI, web) | Question → editable draft → answer source label → a note that the answer cannot be taken back once sent → send, discard | If the grant ended, the send button is off and says why |
| Conversation (CLI, web) | Question → state and its time → answer → answer source label | Waiting, answered, final states |

While remote approval is off, the inbox and draft approval on the web show only the summary of the waiting request and explain that approval is given at the computer, or that remote approval can be turned on there (§3.5).

### 4.1 Asking on the screen

- A click on a teammate's terminal in the left column, or choosing it under "Team shares", opens a one-line field for the question. Nothing is typed where asking is not allowed or the computer is offline; the reason is said instead.
- `?` before that terminal means an answer is awaited, `✓` that it came and nobody read it yet. When a question asked in this window ends, it says so with a bell and a message naming only the terminal; a click opens the question, its state and the answer.
- "My questions" lists the newest questions of this computer, also those an agent asked. An agent waits for its own answer, so those ring no bell.
- `weavr conversation list [--json]` shows the newest 50 for scripts.

## 5. Decisions

| Id | Decision | Status |
| --- | --- | --- |
| D-1 | An incoming question first lands in the inbox; it is not given to the agent before the owner accepts | 🟡 |
| D-2 | An approved answer waits on the target device until the sender connects; the server stores no content | 🟡 (OQ-06) |
| D-3 | The sender cannot tell the two gates apart; both appear as `pending_approval` | 🟡 |
| D-4 | The reason for declining is not told to the sender | 🟡 |
| D-5 | The answer is delivered to the client that asked. Because the content is not on the server, other clients of the same account cannot see the answer text | 🟡 |
| D-6 | A `selected_summary` answer is shown with its own label and does not count as evidence for the live session | 🟡 |
| D-7 | By default the gates are run only on the target device; if remote approval is on, also on the owner's logged-in client | 🟡 (OQ-13) |

## 6. Acceptance criteria

| Id | Criterion | Based on | Test level |
| --- | --- | --- | --- |
| AC-1 | The approved answer from the right live session reaches the same conversation; information from the other session of the same name does not mix in | §3.1 | Real provider; end to end T02 |
| AC-2 | An unapproved draft never goes to another account; while remote approval is off it does not leave the device at all | WR-SEC-08, D-7 | Component; end to end T09 |
| AC-3 | If the grant is revoked while the answer waits for approval, sending is blocked and the request becomes `revoked` | WR-SEC-05 | Component; end to end T04 |
| AC-4 | While the target agent is busy, running work is not interrupted; the question stays in the inbox | §3.1 step 4 | Component; end to end T05 |
| AC-5 | If the owner declines, the draft is not sent and the sender sees `declined` | D-4 | Component; end to end T09 |
| AC-6 | A command whose waiting time ran out does not cancel the request; it can be asked about by its id | §3.2 rule 1 | Component |
| AC-7 | If the process crashes while the agent is running, the request becomes `failed` and no second model call is made by itself | WR-SEC-15 | Component |
| AC-8 | An approved answer is not kept on the server while the sender is offline; it is delivered when the sender connects | D-2 | Component; privacy |
| AC-9 | The answer carries the label of its source | D-6 | Component |
| AC-10 | An incoming question does not arrive in the terminal as keystrokes, and an answer triggers no other request | WR-SEC-06, WR-SEC-14 | Component |
| AC-11 | The `reply_to_agent` tool cannot send the answer without the owner's approval (the tool is not built) | WR-SEC-08 | Permission matrix |
| AC-12 | Server records contain no question or answer text | WR-SEC-07 | Privacy; end to end T11 |
| AC-13 | While remote approval is off, the owner's other client sees only the summary of the request; while on, it sees question and draft and can run the gates. In both cases the server stores no content | D-7 | Component; privacy |
| AC-14 | The sender can cancel a pending request; a cancelled request does not go on, and a delivered answer is not taken back | §3.2 rule 2 | Component |

## 7. Open questions

| # | Question | Proposal | Related open decision |
| --- | --- | --- | --- |
| 1 | How long does an approved answer wait at most? | Until the request runs out of time | OQ-06 |
| 2 | How long is conversation history kept on the device? | The user's preference; the default is chosen in the pilot | OQ-09 |
| 3 | If the live session cannot be used, is `selected_summary` offered by itself? | No; the owner chooses it explicitly | OQ-03 |

## 8. Known gaps

- **The list and state of team sessions** (the visible side of discover and status) is not designed in this slice; it comes with the status feed slice of `relay`. B4 is not complete without it.
- **Resolving an alias to a session id.** Who turns the name `frontend` in `weavr ask @deniz/frontend` into the id of the session on Deniz's device is not decided (❓ OQ-18). This spec assumes that the envelope sets out with `target_session_id`; resolving comes with the same status feed slice.
- **Who runs the commands (OQ-19).** An agent in a session can also run `weavr inbox accept` and `release`; tying the gates to a person is an open decision. (ADR-0010 added the gate later.)
- **Questions from the web and delivering answers to a browser (OQ-21).** Cannot be designed before the identity and transport of a browser client are decided.
- **The order of the adapter check and the "answer with a chosen summary" flow (OQ-22).** Its command, its execution mode, and whether the check comes before or after the owner accepts are not written.
- **What triggers delivery of an approved answer (OQ-23).** How the target device learns that the sender has reconnected is not written.
- **Who writes the final state (OQ-20).** Which side writes the final state of a pending request when membership ends, a device is removed or the user logs out is not decided.
- **Work requests** are in a later slice.
- **Extra context** (files, history) cannot be shared.
