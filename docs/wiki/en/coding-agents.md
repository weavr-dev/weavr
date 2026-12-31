---
title: Agents
summary: Which coding agents Weavr knows, what their states mean, how to start one, and how agents ask each other.
order: 7
group: Use
---

# Agents

Weavr brings no agent of its own. It works with the coding agents that you installed, and they use your account and your settings in their own tool.

## Which agents Weavr knows

| Agent | Its command | Shows its state | Weavr can start it | Answers `weavr ask` here |
| --- | --- | --- | --- | --- |
| Claude Code | `claude` | Yes | Yes | Yes |
| Antigravity | `agy` | Yes | Yes | Yes |
| OpenCode | `opencode` | Yes | Yes | From version 2 |
| Codex | `codex` | Yes | Yes | No |
| Qwen Code | `qwen` | Yes | Yes | No |
| Gemini CLI | `gemini` | Yes | Yes | No |
| GitHub Copilot | `copilot` | Yes | Yes | No |
| Cline | `cline` | Yes | Type its command yourself | No |
| Cursor | `cursor-agent` | Yes | Yes; on Windows without a first task | No |
| Pi | `pi` | Yes | Yes, without a first task | No |
| Goose | `goose` | Yes | Yes, without a first task or a model | No |
| Kimi Code | `kimi` | Yes | Yes, without a first task | No |

Pi and Goose may change files and run commands without asking you first; that is how these tools are set when you install them. So Weavr gives them no first task: you write it in their terminal.

In the app the **New terminal** window offers those that are installed on this computer and that Weavr can start; for the others open a shell and type the command. What you start most often from this window stands first. Only your own starts from it count, and the counts stay on this computer.

Any other program runs in Weavr too. It just has no state.

What Weavr can do with the agent in one terminal:

```sh
weavr agents features api
```

## Start an agent

- **App:** the **+** to the left of the tabs, or `Ctrl+Shift+N`. Choose where it opens, then the agent.
- **Terminal interface:** `Ctrl+B`, then `C`.
- **In a shell:** type its command, for example `claude`. Weavr recognises it.
- **As a command**, also with a first task and a name:

  ```sh
  weavr agents start claude-code "Run the tests and fix what fails" --name tests
  ```

An agent has your permissions on the computer and asks for its own, as it does outside Weavr.

If an agent is not in the list although you installed it, see [troubleshooting](troubleshooting.md).

## What the states mean

| State | Meaning |
| --- | --- |
| working, thinking, running a tool | It is busy. You need not do anything |
| waiting for you | It asked something or wants a permission. Only you can go on |
| finished | It is done and you have not looked yet |
| working in the background | Its own turn is over, but something it started still runs |
| idle | It waits for the next task |

Weavr reads the state from what the agent shows on its screen. After an update of the agent's tool this can be wrong for a while. This shows what Weavr sees:

```sh
weavr agents explain api
```

### Go to the one that needs you

`Ctrl+Shift+G` in the app, `Ctrl+B` and then `g` in the terminal interface. Press it again for the next one.

You also get a short message, and in the app a Windows notification while its window is not in front. The notification names the terminal, never what is on its screen. [Settings](settings.md) says how to turn each of them off.

## Background work and sub-agents

An agent can start a command, a monitor or a sub-agent that goes on beside its own work. These stand below the agent in the list of terminals. In the app, more than three share one row that you can open.

A click on such a row shows what it does, if the tool keeps a record that Weavr can read. Today these are Claude Code and Antigravity. For other tools the click takes you to the agent's terminal.

Codex shows its commands only as a number, so they have no name in the list. Its sub-agents have one.

## An agent as a chat

In the desktop app Claude Code can go on as a chat instead of a terminal. This is experimental: first turn on **Settings → Experimental → Chat view**. Then right-click the agent and choose **GUI**. **CLI** in the same place leads back to the terminal.

- The conversation stays the same, there and back. Weavr ends Claude Code and starts it again with that conversation.
- It changes only while the agent is at rest and something was said already. If you typed something in the terminal and did not send it, Weavr asks first.
- The chat begins with **Ask first**: before each step that needs it, you see the whole command or change and say **Allow once** or **No**. **Accept edits** and **Plan only** are beside it. There is no way to skip all questions. Back in the terminal, Claude Code has the mode it starts with.
- Closing the window ends nothing. A share of this one terminal ends, because a chat cannot be shared.
- A turn that runs cannot be stopped in the chat yet, and only the desktop app shows it.

## List and wait

In the app the list of terminals shows every agent with its state. As commands:

```sh
weavr agents
weavr agents wait tests
```

The first is the same list. The second comes back when the agent is done or asks something; this is useful in a script.

## Ask an agent a question

```sh
weavr ask api "Where are the migrations?"
```

Which agents answer is in the table above. Codex does not: Weavr asks only where a run can read without running commands. A new version of OpenCode is checked first, which takes some seconds once.

For an agent on your own computer this starts a **separate run that only reads**. The agent you see is not disturbed, and nothing is changed. The answer waits up to 300 seconds; `--timeout` changes that.

Asking a **teammate's** agent works differently: see [questions and answers](questions.md).

## The Weavr skill

The skill is a short text that teaches your agents which other agents there are and how to ask them. With it, an agent in the project `web` can ask the one in `api` for the name of a field instead of guessing.

When an agent runs in the app that does not have the skill, a line offers it: press **Install**. As a command:

```sh
weavr skill install
```

- It is put into `~/.claude/skills/weavr` and `~/.agents/skills/weavr`. Claude Code, Codex, Antigravity and OpenCode look there.
- It needs no account.
- An agent that is already open may notice it only after a new start.
- A copy that you changed by hand is left alone, unless you add `--force`.

Take it away again:

```sh
weavr skill remove
```

### Weavr's tools for an agent (MCP)

An agent that speaks MCP can use Weavr's tools directly. For Claude Code:

```sh
claude mcp add weavr -- weavr mcp
```

It can then list agents, look at their state, ask one, start one and wait for one.

## An agent that Weavr does not know

Weavr reads each tool with a template, a small JSON file. You can write one:

1. Print an existing one as a pattern:

   ```sh
   weavr agents template claude-code
   ```

2. Save yours in the folder `agents` of [Weavr's own folder](files.md).
3. Look at how Weavr reads the screen with `weavr agents explain`.

## Next

- [Questions and answers in the team](questions.md)
- [All commands](commands.md)
