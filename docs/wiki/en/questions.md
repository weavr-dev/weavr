---
title: Questions and answers
summary: Ask a teammate's agent, answer what teammates ask yours, and what the states of a question mean.
order: 16
group: Together
---

# Questions and answers

Elif works on the web page of the shop and needs to know something about the server. Deniz has an agent that knows the server. Instead of interrupting Deniz, Elif asks that agent, and Deniz decides whether it answers.

For this Deniz has to [share the terminal](sharing.md) with Elif, with **see it and ask its agent**.

## Ask

- **App:** find the terminal under **Team shares** in the list of terminals and choose **Ask its agent**.
- **Command:**

  ```sh
  weavr ask @deniz/api "Which fields does an order have?"
  ```

Which terminals can you reach? The app lists them under **Team shares**. As a command:

```sh
weavr team sessions
```

Your own agents can ask in this way too, if they have the [Weavr skill](coding-agents.md).

`weavr ask` waits up to 300 seconds; `--timeout` changes that. If the time is up, the question goes on.

Look later: in the app with `Ctrl+Shift+Q`, under **Asked by you**. There you can also take back a question that still waits. As commands:

```sh
weavr conversation list
weavr conversation show <ID>
weavr conversation cancel <ID>
```

### What becomes of your question

| You see | Meaning |
| --- | --- |
| **on its way** | It has not arrived at the other computer yet |
| **waits for approval** | It has arrived, and its owner decides |
| **waits for an answer** | The agent has it, or gets it soon |
| **new answer** | The answer is there |
| **said no** | The owner turned it down. Weavr does not say why |
| **no answer** | Time ran out, the agent could not answer, or the share ended |

A question lives for 24 hours. If the other computer is not connected, the question does not arrive; ask again later.

With every answer stands where it came from: from the agent that works in that terminal, or written by the owner.

## Answer

When somebody asks, a card appears with the person, the terminal and the whole question.

![A question from elif on top of the screen, with the buttons Yes, Write the answer, No and Later](../pictures/question-en.png)

| | What happens |
| --- | --- |
| **Yes** | The question goes to your agent in that terminal |
| **Write the answer** | You answer yourself. Your agent is not asked |
| **No** | Elif sees that you said no, without a reason |
| **Later** | The question waits. You find it again under **Questions** |

Open the questions again with `Ctrl+Shift+Q` in the app, or `Ctrl+B`, then `q` in the terminal interface.

As commands, in a terminal outside Weavr:

```sh
weavr inbox
weavr inbox show <ID>
weavr inbox accept <ID>
weavr inbox decline <ID>
```

### What your agent does with it

It gets the question in its normal conversation, **with the permissions you gave it there**. Weavr waits until it is free and nothing stands in its input row; it does not mix a question into what you are typing. If the question waits long, the card says why.

Does the answer go back by itself, or do you read it first? You chose that when you shared: see [what you approve](sharing.md). If you read it first, open it with `Ctrl+Shift+Q` in the app: **Send the answer**, **Write the answer** for one of your own, or **Discard it**. As commands:

```sh
weavr inbox release <ID>
weavr inbox release <ID> --text "An order has an id, a customer and a list of items."
weavr inbox discard <ID>
```

An answer that was sent cannot be taken back.

### When no agent can answer

You can always write the answer yourself: **Write the answer**. You have to when

- no agent is open in that terminal
- Weavr cannot put a question to this agent. It can with Claude Code, Antigravity, OpenCode and Codex.

## Read a question before you say yes

A question is text from another person or from their agent. Your agent may take it as a task. Say no to a question that asks for passwords or keys, or that wants something changed instead of explained.

## Next

- [Sharing](sharing.md)
- [Messages in the team](team-messages.md)
