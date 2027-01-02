---
title: Questions people ask
summary: Short answers about cost, accounts, privacy, agents, systems and mods.
order: 27
group: Safety and help
---

# Questions people ask

## Before you begin

### What does it cost?

Weavr is free and open source under the Apache License 2.0. Your AI tools cost what their makers ask for; Weavr adds nothing to that and takes no share.

### Do I need an account?

No. An account is only for working with a team and for your terminals in the browser. See [account](account.md).

### Which systems does it run on?

The desktop app: Windows 10 and 11, and macOS as a preview. The command: the same, and Linux as a preview, where there is no app yet. See [install](install.md).

### Is the app better than the command?

They show the same terminals. On Windows begin with the app: it has messages, mods, themes and Windows notifications. The command also runs over SSH and in any terminal. Use both if you like.

### Why does Windows warn?

Because the programs are not signed yet. The installer checks every download against its SHA-256 sum. See [when Windows warns, and how to tell whether a download is genuine](install.md).

### Does Weavr connect to the internet without an account?

Every hour it asks weavr.dev for a new version, and GitHub only if there is one. The requests say nothing about you, your terminals or your projects. `weavr update --off` turns them off, and you can [install Weavr without them](install.md). Only if you said yes to the daily count, Weavr also tells app.weavr.dev once a day its version, your system and the mods from the gallery that are on. The app gets the gallery when you open it. [What the server sees](what-the-server-sees.md) has the whole list.

## Terminals

### Do my programs end when I close the window?

No. They run in the local service. They end when you end them, when you restart Weavr or the computer, or with `weavr daemon stop`.

### What comes back after I restarted the computer?

Workspaces, tabs, panes, shells and agents. Claude Code, Codex, OpenCode and Antigravity go on with their conversation; another agent begins a new one when you press its button. A command that ran in a shell is not started again.

### Does Weavr start with the computer?

Not by itself. In the app for Windows and macOS you can turn it on under **Settings** → **Terminals**: only the local service, or the window as well. Either starts once you have signed in to the computer, also after a power cut. See [settings](settings.md).

### Can I use another shell?

Yes. Without a choice Weavr takes the Command Prompt on Windows and your usual shell elsewhere. Name another one:

```sh
weavr session start --name ps -- powershell
```

### How do I make the text larger?

In the app: `Ctrl` with `+` or `-`, `Ctrl` and the mouse wheel, or **Text size in terminals** in the settings. In the terminal interface your terminal program decides.

### Can I change the keys?

Not yet. You can give `F1` back to the programs: turn **F1 opens the command list** off.

## Agents

### Does Weavr bring an agent?

No. It works with those you installed, with your account and your settings there.

### Does it read what my agent writes?

It reads the agent's screen on your computer to know whether the agent works or waits. This does not leave your computer.

### Does `weavr ask` cost something?

The agent uses its model to answer, as for any other question. It goes to your account with its provider. When a teammate asks your agent, it uses **your** account.

### Can agents ask each other without me?

On your own computer yes, with the [skill](coding-agents.md): the answer comes from a run that only reads. An agent that is answering a question cannot ask further. A teammate's agent answers only if its owner shared the terminal and, unless they chose otherwise, says yes.

## Team and safety

### What can my teammates see?

Only what you shared. At first that is nothing. See [sharing](sharing.md).

### Can a teammate watch my screen or type in my terminal?

Watch, yes, if you let them: one person, one terminal, an hour at most, with a code that you give them yourself. A red sign shows you that they are there, and you can end it at any moment. [Sharing](sharing.md) says how it works and what the risk is.

Type, no. This does not exist today.

### If Weavr's server is broken into, can somebody get into my terminals?

If remote access is off, the server has no way for a browser into your terminals, except the one that you share live with a teammate while you share it, and what is in them is not on the server. If remote access is on and you have a paired browser open, a server that was taken over could misuse that page. It could also read or invent questions to your agents. [What the server sees](what-the-server-sees.md) says it in full.

### Can I answer questions of teammates on my phone?

Not today. In the browser you have your own terminals, not the questions.

### Can I run the server myself?

Its program is not public, so no. Without an account you do not need it.

## Mods

### Is a mod safe?

It can do only what you agreed to, and it can never read your terminals. A mod that may start programs can do everything you can, so look at who wrote it. See [mods and themes](mods-and-themes.md).

### Do mods work in the terminal interface?

No, only in the desktop app.

### How do I get my mod into the gallery?

A public repository with `mod.json` at its root and the topic `weavr-mod`. See [publish](publish.md).

## Next

- [Troubleshooting](troubleshooting.md)
- [Words](words.md)
