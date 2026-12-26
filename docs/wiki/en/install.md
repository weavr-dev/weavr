---
title: Install Weavr
summary: What there is for Windows, Linux and macOS, the line that installs it, what to do when Windows warns, and how to tell whether a download is genuine.
order: 2
group: Start
---

# Install Weavr

One line installs Weavr. It needs no account and no administrator rights. The download is checked against its SHA-256 sum before anything changes.

## What there is for your system

| System | The `weavr` command | The desktop app |
| --- | --- | --- |
| Windows 10 and 11, x86_64 | Yes, tested from end to end | Yes, an early version |
| Linux, x86_64 and ARM64 | Yes, as a preview | Not yet |
| macOS, Intel and Apple silicon | Yes, as a new preview | Not yet |

On Windows for ARM the same installer brings the x86_64 programs. The build for Apple silicon can come somewhat later than the others, and a version that is soon followed by the next can be without it. The installer then brings the newest one there is for your Mac.

## Windows

Both lines work in PowerShell and in the Command Prompt.

With the desktop app:

```powershell
powershell -c "irm https://weavr.dev/app.ps1 | iex"
```

Only the command:

```powershell
powershell -c "irm https://weavr.dev/install.ps1 | iex"
```

When it is done, open a **new** terminal and type `weavr`, or open Weavr from the Start menu if you installed the app. If you had the command already, the first line adds the app and updates the rest.

The programs are put into `%LOCALAPPDATA%\Programs\weavr`, and that folder is added to your PATH.

### When Windows warns or blocks

Weavr's programs are not signed yet. So two things can happen:

- Windows asks before it opens the app for the first time.
- Microsoft Defender or another virus scanner blocks the line above, because it downloads and runs something.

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
5. In the Start menu open "Edit environment variables for your account" and add this folder to `Path`.
6. Open a new terminal and check it:

   ```sh
   weavr --version
   ```

## Linux

```sh
curl -fsSL https://weavr.dev/install.sh | sh
```

The two programs go into `~/.local/bin`, without root. If that folder is not in your PATH, the installer prints the line that adds it. It needs `curl` or `wget`, and `sha256sum` or `shasum`.

## macOS

The same line as for Linux:

```sh
curl -fsSL https://weavr.dev/install.sh | sh
```

It brings finished programs, for Intel Macs and for Apple silicon. You do not have to build anything.

These builds are new, and they are not signed with an Apple developer certificate and not notarized by Apple. So macOS may warn about a copy that you downloaded with a browser. Use the line above instead. If you prefer to build Weavr yourself: [from source](https://github.com/weavr-dev/weavr#build-from-source).

The programs go into `~/.local/bin`, as on Linux. If a new terminal does not find `weavr`, add that folder to your PATH. The usual shell of a Mac, zsh, does not read the file `~/.profile` that the installer names. For zsh it is this line:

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
| `WEAVR_NO_AUTO_UPDATE` | With the value `1`, turns off the [daily look for a new version](update-and-uninstall.md), for the app too |

In PowerShell, before the line that installs:

```powershell
$env:WEAVR_NO_AUTO_UPDATE = "1"
```

On Linux and macOS, in the same line:

```sh
curl -fsSL https://weavr.dev/install.sh | WEAVR_NO_AUTO_UPDATE=1 sh
```

Install from a terminal outside Weavr. Inside one the daily look stays on, and the installer says so.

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

Name the file as you downloaded it. "Verification succeeded" means that a workflow of that public repository built exactly this file. Any other end means that it is not proven, also when it only says `HTTP 404`.

This is not a signature for Windows, so Windows goes on asking.

## Next

- [Your first ten minutes](first-steps.md)
- [Update and uninstall](update-and-uninstall.md)
- [If something does not work](troubleshooting.md)
