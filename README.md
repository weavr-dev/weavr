<img src="assets/brand/weavr-512.svg" width="120" alt="Weavr logo">

# Weavr

[weavr.dev](https://weavr.dev)

Weavr runs your terminal sessions and the coding agents in them, and lets teammates ask those agents questions — only with your permission, and only the questions you accept.

## Install

On Windows, in PowerShell or a Command Prompt:

```powershell
powershell -c "irm https://weavr.dev/install.ps1 | iex"
```

No administrator rights. It adds `weavr` to your PATH and checks the download against its SHA-256 before anything changes; open a new terminal afterwards. `weavr.exe` is not signed yet, so Microsoft Defender may block download-and-run commands: [install by hand](https://weavr.dev/kurulum.html#windows) then.

On Linux or macOS (x86_64 and ARM64, preview):

```sh
curl -fsSL https://weavr.dev/install.sh | sh
```

### Build from source on macOS (Apple silicon)

Install Rust with [rustup](https://rustup.rs) and the Xcode Command Line Tools (`xcode-select --install`); [rust-toolchain.toml](rust-toolchain.toml) selects the toolchain. Then, in the repository root:

```sh
cargo build --release --locked -p weavr-cli
target/release/weavr --version
```

To package it as `target/weavr-<version>-macos-aarch64.tar.gz`, the name releases use (the [release workflow](.github/workflows/publish.yml) packages it the same way):

```sh
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
tar -czf "target/weavr-$version-macos-aarch64.tar.gz" -C target/release weavr
```

The binary is only ad-hoc signed, not notarized, so Gatekeeper may warn about a copy downloaded from elsewhere.

## What works today

- **Local workspaces, no account.** Sessions in tabs and panes, mouse or keyboard (just run `weavr` in a project folder). Workspaces are on the left, their tabs on top, a menu under the right button. Closing the view leaves the processes running; reattach any time.
- **Agents.** `weavr agents` finds Claude Code, Codex, OpenCode and Antigravity in your sessions and tells whether each is working, waiting for you or idle. `weavr ask <session> "…"` asks one read-only; `weavr mcp` gives your own agent the same tools.
- **Account (optional).** `weavr login` with GitHub, or "Connect a team" inside the interface; your computers in one account.
- **Teams.** `weavr team create`, invite by name, roles that manage the team and never open anyone's session.
- **Permissioned questions.** `weavr grant @teammate <session> --ask --duration 2h` shows what will and will not be possible before it saves. Their question lands in your `weavr inbox`; once you accept it, it goes to the agent open in that terminal and the answer goes back by itself. With `--auto-accept`, questions are answered in a separate read-only run instead, and every answer waits for your release. Grants expire, can be taken back at once, and cannot be given or approved from inside a Weavr session.

Not yet: giving agents work, watching or controlling a terminal, desktop and mobile apps.

## License

[Apache License 2.0](LICENSE)
