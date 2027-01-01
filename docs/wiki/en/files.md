---
title: Files that Weavr keeps
summary: Where the programs are, where your workspaces and settings are, and what you may delete.
order: 25
group: Safety and help
---

# Files that Weavr keeps

## The programs

| System | Folder |
| --- | --- |
| Windows | `%LOCALAPPDATA%\Programs\weavr` |
| Linux, macOS | `~/.local/bin` |

There are `weavr` and `weavr-core`, with the app also `weavr-app`. They belong together in one folder. On a Mac `~/Applications/Weavr.app` opens the app.

## Your workspaces and settings

| System | Folder |
| --- | --- |
| Windows | `%LOCALAPPDATA%\weavr\weavr\data` |
| Linux | `~/.local/share/weavr` |
| macOS | `~/Library/Application Support/dev.weavr.weavr` |

Set `WEAVR_HOME` to use another folder. A Weavr with another folder has its own service, its own terminals and its own account.

| In this folder | What it is |
| --- | --- |
| `weavr.db` | Workspaces, tabs, panes and the list of terminals |
| `settings.json` | Settings of the terminal interface |
| `app.json` | Settings of the desktop app, pinned terminals, team commands |
| `app-star.json` | Whether the app has already asked for a star |
| `account.json` | Which account and which name this computer has. No password and no key |
| `accounts` | The other accounts kept here, each with what it shares and its paired browsers. No password and no key |
| `in-keyring.json`, on Linux | Which of your logins are in the keyring of your desktop, by name. No password and no key |
| `grants.json` | What you share |
| `conversations.json` | Questions and answers with teammates |
| `talk.json` | Messages in the team, up to 2,000 for each account |
| `talk.json.unreadable-…`, `conversations.json.unreadable-…`, on Linux `in-keyring.json.unreadable-…` | One of these that could not be read. Weavr puts it aside and begins a new one. Your messages, questions and answers of before are still in it. Of each kind the three newest stay |
| `known-computers.json` | The computers of your teammates and your own, with their public keys, and how each came to be known |
| `only-locked.json` | Is there once messages that are [not encrypted](team-messages.md) are not taken any more |
| `team-commands` | Instructions of your team commands, if Weavr made them. In `from-teammates` those of teammates that you turned on |
| `remote.json` | Whether remote access is on, the browsers and phones you paired, and which of them may have your messages |
| `notices.json` | Whether this computer may send notices to your phones, once you changed it |
| `history-bar.json` | Whether Claude Code and Codex open with the history bar, once you changed it |
| `update.json`, `update-app.json` | Whether updates come by themselves, and which version is ready |
| `awake.json` | Whether the computer stays awake while an agent works, once you changed it |
| `servers.json` | The names of the servers that you added |
| `jobs.json` | The work that starts at a set time, with its tasks |
| `artifacts.json`, `artifacts/` | What agents published, your settings for it, and the copies of it, if you let Weavr keep them |
| `count.json` | Your answer about the daily count, and what went today |
| `mods`, `designs` | Mods and themes you installed or wrote |
| `mods-data`, `mods.json` | What mods kept, and what you allowed them |
| `agents` | Your own templates for agents |
| `daemon.log` | What the local service noted, for finding errors |
| `daemon.json`, `daemon.lock`, `app.lock`, `app.door`, on Linux and macOS `weavr.sock` | For the programs to find each other |

These files belong to your user. **What was written in your terminals is not in them.** The last screen of an ended program is kept in memory only, and is gone when the service stops.

The keys of this computer are not in the folder. They are in the secure store of your system.

## In your agents' folders

If you installed the [Weavr skill](coding-agents.md):

- `~/.claude/skills/weavr`
- `~/.agents/skills/weavr`

`weavr skill` shows where it is. `weavr skill remove` takes it away.

## Start again from nothing

This deletes your workspaces, settings, mods, messages and pairings. Your project folders are not touched.

1. Log out of every account, if you have one: `weavr logout --all`.
2. Stop the service. Every terminal ends: `weavr daemon stop`.
3. Delete the folder with your workspaces and settings.

## Back it up

Stop the service first, then copy the folder. To take mods and themes to another computer, copying `mods` and `designs` is enough.

The account does not move with a copy: the key is in the secure store of the first computer. Log in on the other one.

## Next

- [Troubleshooting](troubleshooting.md)
- [Update and uninstall](update-and-uninstall.md)
