---
title: Install Weavr
summary: What there is for Windows, Linux and macOS, the line that installs it, and what to do when Windows warns.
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

On Windows for ARM the same installer brings the x86_64 programs. The build for Apple silicon can come somewhat later than the others.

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

   What this proves, and what it does not: [is this download genuine?](https://weavr.dev/install.html#genuine)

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

These builds are new. They are not notarized by Apple, so macOS may warn about a copy that you downloaded with a browser. You can also [build Weavr from source](https://github.com/weavr-dev/weavr#build-from-source).

## Options of the installer

Set one of these variables before you run the installer:

| Variable | What it does |
| --- | --- |
| `WEAVR_VERSION` | Installs this version, not the newest |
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

## Next

- [Your first ten minutes](first-steps.md)
- [Update and uninstall](update-and-uninstall.md)
- [If something does not work](troubleshooting.md)
