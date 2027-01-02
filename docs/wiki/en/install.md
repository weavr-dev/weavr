---
title: Install Weavr
summary: The line that installs the app on Windows and on a Mac, the one for Linux, what to do when Windows warns, and how to tell whether a download is genuine.
order: 2
group: Start
---

# Install Weavr

One line installs Weavr. It needs no account and no administrator rights. The download is checked against its SHA-256 sum before anything changes.

- **On Windows and on a Mac** take the desktop app. It brings the `weavr` command along.
- **On Linux** there is no app yet. Weavr runs in the terminal there: go on with "Linux" below.

## What there is for your system

| System | The desktop app | The `weavr` command |
| --- | --- | --- |
| Windows 10 and 11, x86_64 | Yes, an early version | Yes, tested from end to end |
| Linux, x86_64 and ARM64 | Not yet | Yes, as a preview |
| macOS 11 and later, Intel and Apple silicon | Yes, as a new preview | Yes, as a new preview |

On Windows for ARM the same installer brings the x86_64 programs. The builds for Macs can come somewhat later than the others, and a version that is soon followed by the next can be without it. The installer then brings the newest one there is for your Mac.

## Windows

Give this line in PowerShell or in the Command Prompt:

```powershell
powershell -c "irm https://weavr.dev/app.ps1 | iex"
```

When it is done, open Weavr from the Start menu. [Your first ten minutes](first-steps.md) shows how to go on.

The line installs everything together: the app, the `weavr` command and the local service that keeps your terminals running. If you have the command already, it adds the app and updates the rest.

If you want only the command, without the app, take this line instead. Then open a **new** terminal and type `weavr`:

```powershell
powershell -c "irm https://weavr.dev/install.ps1 | iex"
```

The programs are put into `%LOCALAPPDATA%\Programs\weavr`, and that folder is added to your PATH.

### When Windows warns or blocks

Weavr's programs are not signed yet. So two things can happen:

- Windows asks before it opens the app for the first time.
- Microsoft Defender or another virus scanner blocks the line that installs it, because it downloads and runs something.

Do not turn your protection off. Install by hand instead, as described below. If a scanner calls a file malware, do not allow it: ask first in the [issues on GitHub](https://github.com/weavr-dev/weavr/issues) and name the version and the scanner.

### Install by hand

1. Download the Windows zip file from the [install page](https://weavr.dev/install.html#windows). The page also shows its SHA-256 sum.
2. Check the file. This must print the same sum:

   ```powershell
   certutil -hashfile file.zip SHA256
   ```

   What this shows, and how to check who built the file, stands below under "Is this download genuine?".

3. Right-click the file and extract all of it.
4. Put both programs, `weavr.exe` and `weavr-core.exe`, into the folder `%LOCALAPPDATA%\Programs\weavr`. They belong together: one does not work without the other.
5. For the app download its zip file too, from [the app's releases](https://github.com/weavr-dev/weavr-app/releases). Its sum is in the `.sha256` file beside it; check it in the same way. Put `weavr-app.exe` into the same folder and open it there. The entry in the Start menu comes only with the line above.
6. For the command, open "Edit environment variables for your account" in the Start menu and add this folder to `Path`.
7. Open a new terminal and check it:

   ```sh
   weavr --version
   ```

## Linux

```sh
curl -fsSL https://weavr.dev/install.sh | sh
```

When it is done, type `weavr` in the folder of your project.

The two programs go into `~/.local/bin`, without root. If that folder is not in your PATH, the installer prints the line that adds it. It needs `curl` or `wget`, and `sha256sum` or `shasum`.

## macOS

Give this line in the program Terminal:

```sh
curl -fsSL https://weavr.dev/app.sh | sh
```

It brings the app, the `weavr` command and the local service, for Intel Macs and for Apple silicon. Then open Weavr with Spotlight (`Cmd+Space`). It lies in the folder Applications in your home folder.

The app for the Mac is a preview: every version is opened and looked at on a Mac before it comes out, but few people have worked with it yet. [Tell us](https://github.com/weavr-dev/weavr-app/issues) what does not work.

macOS may ask whether Weavr may read your Documents, Desktop or Downloads. It does so when a program in one of your terminals reads them, and it may ask again after an update.

Only the command, without the app:

```sh
curl -fsSL https://weavr.dev/install.sh | sh
```

These builds are new, and they are not signed with an Apple developer certificate and not notarized by Apple. So macOS does not open a copy that you downloaded with a browser. Use the lines above instead. If you prefer to build Weavr yourself: [from source](https://github.com/weavr-dev/weavr#build-from-source).

The programs go into `~/.local/bin`, as on Linux. If a new terminal does not find `weavr`, add that folder to your PATH. The usual shell of a Mac, zsh, reads `~/.zprofile` and not `~/.profile`. For zsh it is this line:

```sh
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zprofile
```

## Options of the installer

Set one of these variables before you run the installer:

| Variable | What it does |
| --- | --- |
| `WEAVR_VERSION` | Installs this version, not the newest. Not for the app, which always comes in its newest version |
| `WEAVR_INSTALL_DIR` | Puts the programs into this folder |
| `WEAVR_NO_MODIFY_PATH` | With the value `1`, leaves your PATH alone (Windows) |
| `WEAVR_NO_AUTO_UPDATE` | With the value `1`, turns off the [hourly look for a new version](update-and-uninstall.md), for the app too |

In PowerShell, before the line that installs:

```powershell
$env:WEAVR_NO_AUTO_UPDATE = "1"
```

On Linux and macOS, in the same line:

```sh
curl -fsSL https://weavr.dev/install.sh | WEAVR_NO_AUTO_UPDATE=1 sh
```

Install from a terminal outside Weavr. Inside one the hourly look stays on, and the installer says so.

### One certain version

From 1.0.38 on, every version stays on the [releases page](https://github.com/weavr-dev/weavr/releases), with what changed in it. The entry `edge` there is the newest one once more.

To install one of them, in PowerShell:

```powershell
$env:WEAVR_VERSION = "1.0.38"
irm https://weavr.dev/install.ps1 | iex
```

On Linux and macOS:

```sh
curl -fsSL https://weavr.dev/install.sh | WEAVR_VERSION=1.0.38 sh
```

A version that has just come out can take a few hours until the installer finds it.

Weavr goes on to newer versions by itself. If it should stay at this one, turn that off:

```sh
weavr update --off
```

## Is this download genuine?

The installer compares the SHA-256 sum by itself. A later update compares it at [two places](update-and-uninstall.md). For a file that you downloaded by hand, check it yourself.

**Did it arrive as it was published?** Print the sum of the file. On Windows:

```powershell
certutil -hashfile file.zip SHA256
```

On Linux:

```sh
sha256sum file.tar.gz
```

On macOS:

```sh
shasum -a 256 file.tar.gz
```

It has to be the one that GitHub shows beside the file on the [releases page](https://github.com/weavr-dev/weavr/releases); the app has [its own](https://github.com/weavr-dev/weavr-app/releases). For the Windows file of the command the [install page](https://weavr.dev/install.html) shows it as well, and both have to be the same. If something differs, do not use the file. This finds a damaged or exchanged file. It does not say who built it.

**Was it built from Weavr's source?** GitHub notes this for the command and its service from version 1.0.38 on, and for the desktop app from 1.0.13 on. The GitHub CLI, `gh`, checks it. It is a program of its own and wants you to log in to GitHub once:

```sh
gh auth login
gh attestation verify weavr-1.0.38-linux-x86_64.tar.gz --repo weavr-dev/weavr
```

The app comes from a repository of its own, so the last word is another one:

```powershell
gh attestation verify weavr-app-1.0.13-windows-x86_64.zip --repo weavr-dev/weavr-app
```

Name the file as you downloaded it. "Verification succeeded" means that exactly this file came out of a workflow of that public repository. Any other end means that it is not proven, also when it only says `HTTP 404`.

This is not a signature for Windows, so Windows goes on asking.

## Next

- [Your first ten minutes](first-steps.md)
- [Update and uninstall](update-and-uninstall.md)
- [If something does not work](troubleshooting.md)
