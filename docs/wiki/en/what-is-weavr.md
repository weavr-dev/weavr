---
title: What Weavr is
summary: An app for Windows and Mac that keeps your terminals and coding agents running and shows which one needs you. On Linux it runs in the terminal.
order: 1
group: Start
---

# What Weavr is

Weavr is an app for the terminals your coding agents work in. Close the window and they go on. Open it again and you see which one is working and which one waits for you. If you allow it, a teammate can ask one of your agents a question.

It is made for Windows and, as a preview, for macOS. Linux has no app yet: Weavr runs in [the terminal](terminal-interface.md) there, as a preview too.

You can use all of it on your own computer without an account.

## What it does for you

- **Nothing is lost when a window closes.** Your terminals belong to a small program in the background, the local service. Close the window and open it again tomorrow: they are still there.
- **You see who needs you.** Weavr knows the common coding agents and shows whether each one is working, has finished, or waits for an answer.
- **Your projects stay in order.** Each project folder is a workspace with its own tabs and panes.
- **After a restart you go on.** Agents and shells start again by themselves where they were.
- **A team works with permission.** A teammate can see or ask only what you shared, for as long as you said. You can take it back at any moment.
- **Your terminals from elsewhere.** You can open them in your own browser, for example on your phone. This is off until you turn it on.

![Weavr with one project: workspaces and terminals on the left, two agents side by side, one of them waiting for an answer](../pictures/one-project-en.png)

## Its parts

| Part | What it is |
| --- | --- |
| The desktop app | A window of its own, for Windows and macOS. See [the desktop app](desktop-app.md) |
| app.weavr.dev | The page where your own browser finds your computers, once you have an account. See [your terminals in the browser](browser.md) |
| The `weavr` command | Opens Weavr inside the terminal you already use, on Windows, Linux and macOS, and offers one command for each task. The app brings it along. See [the terminal interface](terminal-interface.md) and [all commands](commands.md) |
| The local service | Keeps your terminals running when no window is open. It starts by itself; its program is called `weavr-core` |

The app and the command show the same workspaces and the same terminals. You can use both at once.

## What it is not

- It is not an agent and brings none with it. You install Claude Code, Codex or another tool yourself, and it uses your own account there.
- It does not run your work on a server. Programs run on your computer.

## What is not there yet

Weavr is early, and parts of it still change. These do not exist today:

- typing in a teammate's terminal; you can [watch it live](sharing.md) if they let you
- giving work to a teammate's agent; you can ask it questions
- answering a teammate's question from your phone
- the desktop app for Linux, and apps for phones

## Next

- [Install Weavr](install.md)
- [Your first ten minutes](first-steps.md)
