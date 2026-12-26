---
title: Update and uninstall
summary: How new versions arrive, how to turn that off, what a restart ends, and how to remove Weavr.
order: 4
group: Start
---

# Update and uninstall

## Updates come by themselves

Once a day Weavr looks at weavr.dev for a new version and installs it. An update never ends a terminal: what runs goes on with the version it has.

The new version is used after a restart of Weavr. Weavr offers the restart and waits for your yes.

<!-- picture: The band in the app that says a new version is installed, with the button to restart -->

### Look now, or turn it off

| | In the app | As a command |
| --- | --- | --- |
| Look, and install what is new | **Settings** → **Updates** → **Check for updates** | `weavr update` |
| Only look | | `weavr update --check` |
| Install only when you ask | Turn **Update automatically** off | `weavr update --off` |
| By itself again | Turn **Update automatically** on | `weavr update --on` |

In the terminal interface the same is under **Settings** → **Weavr**. Give the commands in a terminal outside Weavr: inside one, all but `weavr update --check` are refused.

To install Weavr without the daily look from the start, set `WEAVR_NO_AUTO_UPDATE` to `1` first: see [the options of the installer](install.md).

Which version you have:

```sh
weavr --version
```

### Some copies do not update themselves

- A Weavr that you built from source: build it again.
- A Weavr that a package manager installed: update it there.

## What a restart does

A restart of Weavr ends what runs in your terminals and starts the new version. Then:

- agents and shells start again by themselves, in every workspace
- Claude Code goes on with its conversation; other tools begin a new one
- a shell comes back in its folder; the command that ran in it is not run again
- other programs do not come back

Programs with a window of their own that you opened **from** a Weavr terminal on Windows, such as an editor, close too. Open those from the Start menu if they should stay.

Before anything ends, Weavr says what goes on and what does not.

## Uninstall

First decide whether you want these gone as well:

```sh
weavr skill remove
weavr logout
```

The first takes Weavr's [skill](coding-agents.md) away from your agents. The second takes this computer out of your account, if you have one. Do both while Weavr is still installed, in a terminal outside Weavr.

### Windows, with the app

1. Open Windows' list of installed apps and uninstall Weavr there.
2. If terminals still ran, the file of the local service is left. Delete `%LOCALAPPDATA%\Programs\weavr` when they have ended, or after you restarted Windows.

The app, the command and the service go. Your workspaces and settings stay.

### Windows, only the command

1. Stop the service. This ends every terminal in Weavr:

   ```sh
   weavr daemon stop
   ```

2. Delete the folder `%LOCALAPPDATA%\Programs\weavr`.
3. Take the folder out of your `Path`: "Edit environment variables for your account" in the Start menu.

### Linux and macOS

1. Stop the service. This ends every terminal in Weavr:

   ```sh
   weavr daemon stop
   ```

2. Delete the two programs that the installer put there:

   ```sh
   rm ~/.local/bin/weavr ~/.local/bin/weavr-core
   ```

### Remove your workspaces and settings too

They are in a folder of their own, which no uninstaller touches. [Files that Weavr keeps](files.md) says where it is. Delete it only when the service has stopped.
