<img src="assets/brand/weavr-512.svg" width="120" alt="Weavr logo">

# Weavr

[weavr.dev](https://weavr.dev)

Weavr runs your terminal sessions and the coding agents in them, and lets teammates ask those agents questions — only with your permission, and only with your approval.

## Install

On Windows, [download the zip](https://weavr.dev/kurulum.html#windows), put `weavr.exe` in a folder on your PATH, and check the SHA-256 shown there. Or, in a PowerShell window:

```powershell
irm https://weavr.dev/install.ps1 | iex
```

No administrator rights. The script checks the download against its SHA-256 before anything changes. Microsoft Defender may block download-and-run commands; if it does, leave it on and use the zip.

On Linux or macOS (x86_64 and ARM64, preview):

```sh
curl -fsSL https://weavr.dev/install.sh | sh
```

## What works today

- **Local workspaces, no account.** Sessions in tabs and panes, mouse or keyboard (just run `weavr` in a project folder). Workspaces are on the left, their tabs on top, a menu under the right button. Closing the view leaves the processes running; reattach any time.
- **Agents.** `weavr agents` finds Claude Code, Codex, OpenCode and Antigravity in your sessions and tells whether each is working, waiting for you or idle. `weavr ask <session> "…"` asks one read-only; `weavr mcp` gives your own agent the same tools.
- **Account (optional).** `weavr login` with GitHub, or "Connect a team" inside the interface; your computers in one account.
- **Teams.** `weavr team create`, invite by name, roles that manage the team and never open anyone's session.
- **Permissioned questions.** `weavr grant @teammate <session> --ask --duration 2h` shows what will and will not be possible before it saves. Their question lands in your `weavr inbox`; your agent answers read-only into a draft; nothing leaves until you release it. Grants expire, can be taken back at once, and cannot be given or approved from inside a Weavr session.

Not yet: giving agents work, watching or controlling a terminal, desktop and mobile apps.

## License

[Apache License 2.0](LICENSE)
