---
title: Update and uninstall
summary: How new versions arrive, how to turn that off, what a restart ends, and how to remove Weavr.
order: 4
group: Start
---

# Update and uninstall

## Updates come by themselves

Once a day Weavr looks at weavr.dev for a new version. If there is one, it also asks GitHub, and installs the new version only if both name the same file. Somebody who changes only one of the two places cannot bring you another program this way. The app is updated in the same way.

An update never ends a terminal: what runs goes on with the version it has. If nothing could be installed, you keep the version you have. [Troubleshooting](troubleshooting.md) says what each message means.

The new version is used after a restart of Weavr. Weavr offers the restart and waits for your yes.

![The band in the app that says a new version is installed, with the buttons Later and Reopen Weavr](../pictures/new-version-en.png)

### Look now, or turn it off

| | In the app | As a command |
| --- | --- | --- |
| Look, and install what is new | **Settings** → **Updates** → **Check for updates** | `weavr update` |
| Only look | | `weavr update --check` |
| Install only when you ask | Turn **Update automatically** off | `weavr update --off` |
| By itself again | Turn **Update automatically** on | `weavr update --on` |

Turned off, Weavr asks neither weavr.dev nor GitHub by itself. In the terminal interface the same is under **Settings** → **Weavr**. Give the commands in a terminal outside Weavr: inside one, all but `weavr update --check` are refused.

To install Weavr without the daily look from the start, set `WEAVR_NO_AUTO_UPDATE` to `1` first: see [the options of the installer](install.md).

Which version you have stands in the app under **Settings** → **About**. As a command:

```sh
weavr --version
```

### Some copies do not update themselves

- A Weavr that you built from source: build it again.
- A Weavr that a package manager installed: update it there.

## What a restart does

A restart of Weavr ends what runs in your terminals and starts the new version. Then:

- agents and shells start again by themselves, in every workspace
- Claude Code, Codex, OpenCode and Antigravity go on with their conversation
- a shell comes back in its folder; the command that ran in it is not run again
- other programs do not come back

Programs with a window of their own that you opened **from** a Weavr terminal on Windows, such as an editor, close too. Open those from the Start menu if they should stay.

Before anything ends, Weavr says what goes on and what does not.

## Uninstall

Begin with these two, while Weavr is still installed, in a terminal outside Weavr:

```sh
weavr skill remove
weavr logout --all
```

The first takes Weavr's [skill](coding-agents.md) away from your agents. The second takes this computer out of every account that is kept on it, if there is one, and ends what you share. If the server cannot be told about one, it names that account: remove the computer there. It also deletes this computer's keys from the secure store of your system. Once Weavr is gone, nothing does that for you.

If you gave an agent [Weavr's tools](coding-agents.md) yourself, take the entry out of that agent's settings.

### Windows, with the app

1. Open Windows' list of installed apps and uninstall Weavr there.
2. If terminals still ran, the file of the local service is left. Delete `%LOCALAPPDATA%\Programs\weavr` when they have ended, or after you restarted Windows.

The app, the command and the service go, and with them the entry that starts Weavr when you sign in, if you turned that on. Your workspaces and settings stay.

If the app came to this computer before version 1.0.54, its uninstaller does not know that entry yet. Then turn off **Start Weavr's service when I sign in** in the [settings](settings.md) first.

### Windows, only the command

Also if you put the programs there by hand:

1. Stop the service. This ends every terminal in Weavr:

   ```sh
   weavr daemon stop
   ```

2. Delete the folder `%LOCALAPPDATA%\Programs\weavr`.
3. Take the folder out of your `Path`: "Edit environment variables for your account" in the Start menu.

### macOS, with the app

Take the skill away and log out, as above. Then this line removes the app, the command, the local service and the entry that starts Weavr when you sign in. It keeps your workspaces and settings:

```sh
curl -fsSL https://weavr.dev/app-uninstall.sh | sh
```

It ends nothing that still runs.

### Linux, and macOS without the app

There is no uninstaller. It takes a few steps by hand:

1. Take the skill away and log out, as above.
2. Stop the service. This ends every terminal in Weavr. If some still run, Weavr asks first:

   ```sh
   weavr daemon stop
   ```

   Give no other `weavr` command after this one: most of them start the service again.

3. Delete the two programs that the installer put there. If you chose another folder with `WEAVR_INSTALL_DIR`, they are in that one:

   ```sh
   rm ~/.local/bin/weavr ~/.local/bin/weavr-core
   ```

4. If you added a line for `~/.local/bin` to your PATH only for Weavr, take it out again: from `~/.profile`, or on a Mac from `~/.zprofile`. Other programs may need it too.

Without the app Weavr is not started with the system, so there is nothing to turn off there. Your workspaces and settings stay.

### Remove your workspaces and settings too

They are in a folder of their own, which no uninstaller touches. [Files that Weavr keeps](files.md) says where it is. Delete it only when the service has stopped.
