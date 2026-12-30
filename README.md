<img src="assets/brand/weavr-512.svg" width="96" alt="Weavr logo">

# Weavr

**Your terminals and coding agents in one place, and your teammates' agents one question away.**

[weavr.dev](https://weavr.dev) · [How to use Weavr](docs/wiki/index.md) · [Documentation](docs/README.md) · [Contributing](CONTRIBUTING.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screens/workspace-dark.svg">
  <img src="assets/screens/workspace-light.svg" alt="Weavr with one project: its terminals and agents on the left, three terminals on the right, one of them waiting for an answer">
</picture>

Coding agents work for minutes at a time, in several projects at once. Weavr keeps their terminals running in the background, shows which one works and which one waits for you, and lets a teammate's agent ask yours a question: only if you allow it, and only for as long as you allow it.

- **Nothing is lost when a window closes.** Terminals belong to a local service. Close the view and open it again tomorrow.
- **You see who needs you.** Weavr knows Claude Code, Codex, OpenCode, Antigravity, Gemini CLI, Qwen Code, GitHub Copilot and Cline, and shows whether each is working, idle or waiting for you.
- **Teams, with permission.** Share one terminal, a workspace or everything, for two hours or without an end. Take it back at any moment.
- **After a restart you go on.** Every pane keeps its name, and what ran in it starts again by itself. Claude Code goes on with its conversation; the other tools begin a new one.
- **What a terminal said stays there.** A program that ended keeps its last screen until the service stops; `Ctrl+B`, then `f`, finds a word in the history.
- **Your terminals from your own browser.** Encrypted between the browser and your computer. Off until you turn it on.
- **No account needed** for anything on your own computer.

Weavr is early, and parts of it still change.

## Install

**Windows 10 and 11** (x86_64), in PowerShell or the Command Prompt. This installs the desktop app and the `weavr` command:

```powershell
powershell -c "irm https://weavr.dev/app.ps1 | iex"
```

**Mac** (macOS 11 and later, Intel and Apple silicon), the same as a preview:

```sh
curl -fsSL https://weavr.dev/app.sh | sh
```

**Only the command,** which shows the same projects and terminals inside a terminal. On Windows:

```powershell
powershell -c "irm https://weavr.dev/install.ps1 | iex"
```

On Linux (x86_64 and ARM64) and macOS, as a preview:

```sh
curl -fsSL https://weavr.dev/install.sh | sh
```

No administrator rights. The download is checked against its SHA-256 before anything changes, and on Windows `weavr` is added to your PATH; on Linux and macOS the installer prints the line that does it, if it is needed. Open a new terminal afterwards. New versions come by themselves and never end a terminal; `weavr update --off` turns that off, and `weavr update` looks at once. To install without it, set the environment variable `WEAVR_NO_AUTO_UPDATE` to `1` first. The programs are not signed yet, so Microsoft Defender may block commands that download and run something: [install by hand](https://weavr.dev/install.html#windows) then.

For macOS there are finished programs as well, so nothing has to be built. They are new, not signed with an Apple developer certificate and not notarized. The build for Apple silicon comes somewhat later than the others, and a version that was soon followed by the next can be without it.

Every version stays on the [releases page](https://github.com/weavr-dev/weavr/releases), with what changed in it, how to install exactly that one and how to check a download. weavr.dev takes new versions from there. The pre-release `edge` holds the newest one again; it is replaced with each of them.

### Build from source

To try a change. Install Rust with [rustup](https://rustup.rs); [rust-toolchain.toml](rust-toolchain.toml) selects the toolchain. macOS also needs the Xcode Command Line Tools (`xcode-select --install`). Then, in the repository root:

```sh
cargo build --release --locked -p weavr-cli -p weavr-core
target/release/weavr --version
```

`weavr-core` is the local service that keeps the sessions; `weavr` starts it and looks for it in its own folder, so keep the two together.

To package it on Apple silicon the way the [release workflow](.github/workflows/publish.yml) does (on an Intel Mac the name ends in `macos-x86_64`):

```sh
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
tar -czf "target/weavr-$version-macos-aarch64.tar.gz" -C target/release weavr weavr-core
```

The macOS programs are only ad-hoc signed, not notarized, so Gatekeeper may warn about a copy that a browser downloaded.

## The first five minutes

Open Weavr from the Start menu, on a Mac from the folder Applications in your home folder, and open your project's folder in it. Without the app, in a terminal:

```sh
cd my-project
weavr                 # opens the project with a terminal in it
```

Everything works with the mouse. `≡ Weavr` at the top left, or `F1`, opens a list in which you find every command, terminal and setting by typing a word of it; `Ctrl+B`, then `?`, shows the keys. Start your agent in the terminal as you always do.

| I want to… | Command |
| --- | --- |
| see what runs | `weavr sessions`, `weavr agents` |
| ask an agent without disturbing its work | `weavr ask api "Where are the migrations?"` |
| start another agent with its own task | `weavr agents start opencode "Review stock.py"` |
| know why an agent is shown as busy or waiting | `weavr agents explain api` |
| teach my agents to use Weavr themselves | `weavr skill install`, or the line that offers it when an agent without the skill runs |
| work with my team | `weavr login`, `weavr team create "Web"`, `weavr team invite @sam` |
| let Sam ask one of my agents for two hours | `weavr grant @sam api --ask --duration 2h` |
| let Sam watch one terminal live, without typing | `weavr grant @sam api --view --duration 15m` |
| read and answer what Sam asked | `weavr inbox` |
| reach my terminals from my browser | `weavr remote on`, `weavr remote pair` |

Every command has `--help`.

## What a teammate can and cannot do

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screens/question-dark.svg">
  <img src="assets/screens/question-light.svg" alt="A question from a teammate on top of the screen, with the buttons Yes, No and Later">
</picture>

A grant names a person or your team, what is shared, and until when. It lets them see the name and state of a terminal and ask its agent. It does not let them type or read your files themselves.

One person can also watch one whole terminal live in their browser: `weavr grant @sam api --view`. They see everything that is on that screen until it ends, after an hour at most, and cannot type. You pass on a code yourself, a red sign shows you who is there, and one key ends it. What is on the screen is encrypted between the two of you, but the page they watch in comes from our server, and nobody outside the project has reviewed this yet; [the security document](docs/kb/60-security.md) says what that means.

Questions go to the agent open in that terminal, with the rights that agent has there. You choose what you approve: each question (the default), each answer, both, or nothing (`--approve`). Think twice before you choose `answers` or `nothing`: a question then reaches your agent before you have read it, and can lead it to use a tool.

A program running inside a Weavr terminal is not meant to give permission in your name: commands that change your account, your team or a grant are refused there. The rules and their limits are in [the security document](docs/kb/60-security.md).

## Not there yet

Handing work to a teammate's agent, typing in a teammate's terminal, the desktop app on Linux, and mobile apps. [The roadmap](docs/kb/14-roadmap.md) has the order.

## Is this download genuine?

**The Windows programs of Weavr are not signed.** Windows may therefore ask before it starts one, and names no publisher.

**The SHA-256** tells whether a file arrived as it was published. The installers compare it by themselves and change nothing if it differs. For a file you downloaded by hand:

```powershell
certutil -hashfile file.zip SHA256
```

On Linux it is `sha256sum file.tar.gz`, on macOS `shasum -a 256 file.tar.gz`. The value has to be the one that GitHub shows beside the file in the [releases](https://github.com/weavr-dev/weavr/releases). It finds a damaged or mixed-up file. It does not prove who built it.

**Proof of origin.** GitHub attests every build in a release that has a number: with the [GitHub CLI](https://cli.github.com), `gh attestation verify <file> --repo weavr-dev/weavr` tells whether a workflow of this repository built that file. It wants you to log in to GitHub once, with `gh auth login`. It is not a signature for Windows, so Windows goes on asking.

**Who releases.** The [workflows](.github/workflows) of this repository build, test and publish every release from the source in it. A change gets into `main` only through a pull request that a maintainer merges. Responsible for releases: [@AquaReqia](https://github.com/AquaReqia).

## What Weavr connects to

By itself Weavr looks for one thing: once a day it asks weavr.dev for a newer version. Only if there is one, it also asks github.com, and installs it if both name the same file. The requests say nothing about you, your terminals or your projects, and `weavr update --off` turns them off. Every other connection begins with something you do:

- After `weavr login` your computer stays connected to app.weavr.dev until `weavr logout`.
  - **What the server keeps:** your GitHub account, the names of your computers and your teams, the public key of each of your computers, the permissions you gave, and for each question who asked whom, about which terminal and when.
  - **What it knows while you are connected:** the names, descriptions and states of the terminals you shared.
  - **What passes through it:** questions, answers and messages between you and your teammates, and the names of the team commands you show them. It stores no questions, answers or names of commands. A message to somebody whose computer is off may wait there for up to three days, encrypted, with who wrote it and when, for which people and computers it is and in which team. Messages are encrypted on the computer of whoever writes, for the computers of the readers; nobody outside the project has reviewed that. So assume that the server could read questions, answers and messages on the way, and put no passwords or keys into any of them.
  - **Your terminals in a browser:** a terminal of yours that you open there, or that a teammate watches, passes through encrypted, so the server cannot read it.
- If you say yes to the daily count, Weavr tells app.weavr.dev once a day which version you have, for which system, and which mods from the public gallery are on: no name, no identifier. It asks once, in the app or in the terminal interface. Without a yes nothing is sent. `weavr count` shows exactly what goes, and `weavr count --off` ends it.
- In the desktop app, a mod reaches only the addresses, and starts only the programs, that you agreed to when you turned it on.
- The AI tools you run in Weavr make connections of their own; what those send is up to them.

More on this is in [the security document](docs/kb/60-security.md).

## License

[Apache License 2.0](LICENSE)
