---
title: Troubleshooting
summary: What to do when something does not work - installing, agents, colours, the browser, the team.
order: 26
group: Safety and help
---

# Troubleshooting

Two things help with most problems. The first is a restart of Weavr: **Settings** → **Updates** → **Start Weavr again** in the app. It shows what ends before it does anything.

The second is to know which version you have and what Weavr says about itself. The version stands in the app under **Settings** → **About**. As commands:

```sh
weavr --version
weavr status
```

## Installing

### Windows warns, or blocks the installation

Weavr is not signed yet, so Windows and virus scanners do not know it. [Install by hand](install.md) if the line was blocked. If your computer belongs to a company, the person who looks after it may have to allow the folder.

If a scanner calls a file malware, do not allow it. [Ask first](https://github.com/weavr-dev/weavr/issues), with the version and the name of the scanner.

### "weavr" is not found after installing

Open a **new** terminal: an open one does not know the new PATH yet. On Linux and macOS look at what the installer printed at the end: it says how to add `~/.local/bin`. On a Mac the line belongs in `~/.zprofile`, see [install](install.md).

### `weavr-core` was not found, or "The Weavr service is not installed"

`weavr` and `weavr-core` have to be in the same folder. Install Weavr again. Your workspaces stay.

### It stays at an old version

The new version is used after a restart of Weavr. "The local service is older than this app" means the same.

If that is not it, let Weavr say why: **Settings** → **Updates** → **Check for updates** in the app, or in a terminal outside Weavr:

```sh
weavr update
```

The next three are answers to this. In all three nothing was installed and your terminals go on. If updates come by themselves, Weavr looks again within the hour. An app older than 1.0.14 shows only the word that stands with each of them.

### "GitHub gave no answer about the new version"

In an older app: `update_github_unreachable`. Weavr installs a new version only if weavr.dev and GitHub name the same file, and GitHub could not be asked.

Most often waiting is enough. If your network blocks GitHub for good, [install by hand](install.md).

### "weavr.dev offers a new version that GitHub does not have yet"

In an older app: `update_not_at_github`. The two are not equally far. You do not have to do anything. Wait for the next look.

### "weavr.dev and GitHub name different files for a new version"

In an older app: `update_sources_differ`. The app shows **Update not installed** in a line across its window, the terminal interface shows **! Update not installed** in its lowest line, and a `weavr` command that you type says it before its own answer.

Take this one seriously. It can be a mistake of ours. It can also mean that somebody changed the file at one of the two places.

1. Do not install Weavr by hand, and do not run the line that installs it, until this is cleared up.
2. Look in the [issues on GitHub](https://github.com/weavr-dev/weavr/issues) whether it is known.
3. If it is not, report it there, with the time and what `weavr --version` says.

The message goes away by itself when a later look finds nothing wrong.

## Agents

### An agent is not in the list

On Windows, Weavr finds an agent that you just installed when you open the list again. On macOS and Linux it looks for new folders when it starts: close Weavr's window and open it again. If that is not enough, restart Weavr as described above.

Still not there?

- Does its command work in a normal terminal? If not, it is not in your PATH.
- The app offers Claude Code, Antigravity, OpenCode and Codex. For any other, open a shell and type its command.
- You can always open a shell in Weavr and start the agent there. Weavr recognises it.

### The state of an agent is wrong

Weavr reads it from the agent's screen, and an update of the agent's tool can change that screen.

```sh
weavr agents explain api
```

This shows what Weavr sees. Please send it with a [report](https://github.com/weavr-dev/weavr/issues), after you took out what is not for others.

### "No supported agent runs in api"

`weavr ask` needs an agent that is open in that terminal. If one is open, look at whether it is one that [can answer](coding-agents.md).

### "The agent did not go on" after a restart

It goes on by itself only when it is certain which conversation it had. Press **Continue…** and choose one, or **Start again** for a new one. Codex, OpenCode and Antigravity have only **Start again**: if Weavr is not certain, take up the old conversation in the tool itself. They are certain once Weavr was open while they rested after an answer.

## Terminals

### "The program ended with code 1"

The program itself ended and said "something went wrong". Weavr only shows the number. Look at the last lines above it: the reason usually stands there. Then press **Start again**.

If the last lines are gone, the service was restarted meanwhile. Start the program in a shell to see what it says:

1. Open a shell in the same workspace.
2. Type the command there.

If the shell says that the program does not exist, it is not in your PATH.

### Colours look wrong in the terminal interface

- In **Settings** → **Colours** choose **Terminal colours**. This works everywhere.
- If your terminal can show all colours but Weavr uses few, your terminal does not say so. Set the variable `COLORTERM` to `truecolor`.
- No colours at all? Then the variable `NO_COLOR` is set.

### Coloured rows reach to the right edge after you changed the size

This is [a known fault](https://github.com/weavr-dev/weavr/issues/1). It is gone as soon as the program draws its screen again.

### A program closed when Weavr restarted

On Windows a program that you opened **from** a Weavr terminal ends with the service. Open programs that should stay from the Start menu.

### A key does not reach the program

`F1` and `Ctrl+B` belong to Weavr in the terminal interface, `F1` and the keys with `Ctrl+Shift` in the app. Turn **F1 opens the command list** off, or press `Ctrl+B` twice to send it once.

### "This terminal is already inside Weavr"

`weavr` does not open inside itself. Choose another workspace on the left.

## The app

### "Weavr is open already, but its window does not answer"

End `weavr-app.exe` in the Task Manager and start Weavr again. Leave `weavr-core.exe` alone: your terminals run in it.

### "Weavr is open already, as administrator"

Look for its window in the taskbar, or close it and start Weavr normally.

### "Weavr cannot write to its folder"

Look at whether the disk is full and whether you may write into [Weavr's folder](files.md).

## Account and team

### "Grants and approvals come from a person"

You gave the command in a terminal inside Weavr. Do it in a terminal outside Weavr, or in the app or the terminal interface. If you did that already, the terminal may run as administrator: use a normal one.

### "The login of this computer is in the keyring of your desktop, which is locked or does not answer"

This is on Linux. Your login is not lost, and your terminals go on. Once the keyring is open, Weavr connects by itself.

- Unlock the keyring, for example in the program of your desktop that shows your passwords. It usually stays locked when the computer logs you in without asking for your password.
- Or give `weavr login` again: your desktop can then ask you for the password of the keyring.
- Your desktop has no keyring at all, and Weavr says this all the same? Then the file `in-keyring.json` in [Weavr's folder](files.md) was damaged, and Weavr no longer knows what was in a keyring. Delete that file, and log in again.
- You cannot open it any more? Then `weavr logout`, and after it `weavr login`. What you share from this computer ends with that.

### The team is offline

Local work goes on. `weavr status` says why, and Weavr tries again by itself. In a company network the connection may be blocked: Weavr needs HTTPS and WebSocket to app.weavr.dev.

### A question does not reach my agent

The question itself says why. Usually

- the agent still works
- it asks **you** something first
- there is text in its input row that was not sent: send it or delete it
- a menu is open there: close it

### A teammate does not see my terminal

Look at `weavr grants`: is it there, for this person and in this team, and has the time not run out?

### "Weavr cannot read here which computers are known"

The file `known-computers.json` in [Weavr's folder](files.md) is damaged, or another program holds it. Messages wait until Weavr can read it. Restart the computer first. If that does not help:

1. Close Weavr, and stop the local service with `weavr daemon stop`. **Every terminal ends.**
2. Give the file another name, for example `known-computers.old`. Do not delete it.
3. Start Weavr again.

Weavr then begins a new list. It takes everybody and their computers as the server names them at that moment, as on the first day. Whomever you compared with by a code you have to [compare with again](team-messages.md).

## The browser does not connect

| What you see | What to do |
| --- | --- |
| Your computer is not in the list | Log in at app.weavr.dev with the same account as on the computer |
| The computer is offline | It is off, asleep, or without a connection. Look at `weavr status` there |
| Remote access is off | Turn it on at the computer. Cutting a browser off also turns it off |
| The browser is not paired | Make a new code at the computer. After 90 days without use a browser is forgotten; also when you deleted its data, or logged out there |
| The code does not work | It works once, for five minutes, and after five wrong tries no more. Make a new one |
| The browser is too old | Update it: Chrome or Edge 133, Firefox 130, Safari 17, or newer |

## Still stuck?

Write an [issue on GitHub](https://github.com/weavr-dev/weavr/issues), or for the app [there](https://github.com/weavr-dev/weavr-app/issues). Useful are

- your system
- what this prints:

  ```sh
  weavr --version --verbose
  ```

- what you did, what you expected and what happened

Issues are public. Look through text and pictures for names, paths and keys before you send them. For a weakness in security use [private reporting](https://github.com/weavr-dev/weavr/security).

## Next

- [Questions people ask](faq.md)
