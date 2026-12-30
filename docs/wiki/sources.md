# Where each page comes from

Made by `check/sources.py` from `check/sources.txt`. Lines are those of weavr fed77b3 (1.0.80) and weavr-app 3f0b079 (1.0.66).


## what-is-weavr.md

| What the page says | Source |
| --- | --- |
| What Weavr does, in short | weavr `README.md:17` (`You see who needs you.`) |
| What is not there yet | weavr `README.md:119` (`## Not there yet`) |
| Typing and work for a teammate's agent are not available | `weavr grant --help`: nobody can type into it |
| What can always be shared | weavr `apps/weavr/messages/en.json:326` (`key:error.grant_unavailable`) |
| The app is for Windows, an early version | weavr-app `README.md:9` (`an early version`) |
| The local service owns the terminals | weavr `docs/kb/01-glossary.md:20` (`Local service`) |
| Going on after a restart | weavr `docs/specs/2026-12-24-adapter-13.md:16` (`G-1`) |

## install.md

| What the page says | Source |
| --- | --- |
| The line for Windows, what is unsigned, installing by hand, the lines for the app and Linux | https://weavr.dev/install.html |
| Lines and folders | weavr `README.md:49` (`curl -fsSL https://weavr.dev/install.sh`) |
| Builds for both kinds of Mac; not notarized | weavr `README.md:76` (`only ad-hoc signed, not notarized`) |
| Which systems have a build today | https://weavr.dev/releases/latest.json |
| The app: Windows x86_64 only | https://weavr.dev/releases/app/latest.json |
| WEAVR_VERSION, WEAVR_INSTALL_DIR, WEAVR_NO_MODIFY_PATH; ARM64 takes the x64 build; do not allow what is called malware | https://weavr.dev/install.ps1 |
| curl or wget, sha256sum or shasum, ~/.local/bin | https://weavr.dev/install.sh |
| WEAVR_NO_AUTO_UPDATE on Windows | weavr `install/install.ps1:15` (`WEAVR_NO_AUTO_UPDATE  1`) |
| WEAVR_NO_AUTO_UPDATE on Linux and macOS, in the same line | weavr `install/install.sh:14` (`WEAVR_NO_AUTO_UPDATE=1 sh`) |
| It holds for the app too | weavr-app `packaging/windows/app.ps1:15` (`WEAVR_NO_AUTO_UPDATE  1`) |
| Inside Weavr it stays on, and the installer says so | weavr `install/install.ps1:241` (`looking for new versions is still on`) |
| What the SHA-256 shows and what not | weavr `README.md:133` (`It finds a damaged or mixed-up file.`) |
| Each system may carry an older version than the newest | weavr `install/install.sh:95` (`A target may carry an older build than the release`) |
| macOS: finished programs through install.sh | weavr `install/install.sh:43` (`system="macos"`) |
| The installer prints the line for the PATH; which file zsh reads is of zsh, not of Weavr | weavr `install/install.sh:152` (`to your PATH, for example`) |
| Every version stays, and `edge` holds the newest again | weavr `README.md:56` (`Every version stays on the`) |
| How to install one certain version, and that it goes on to newer ones | weavr `ci/release.py:235` (`WEAVR_VERSION=`) |
| The app always comes in its newest version | weavr-app `packaging/windows/app.ps1:12` (`the app is always the latest`) |
| Its zip file holds only weavr-app.exe | weavr-app `README.md:69` (`a zip that holds only weavr-app.exe`) |
| Only its installer makes the entry in the Start menu | weavr-app `packaging/windows/app.ps1:171` (`$menu "Weavr.lnk"`) |
| The sum of the zip file is beside it | weavr-app `.github/workflows/package.yml:109` (`sha256sum "$name" > "$name.sha256"`) |
| Proof of origin | weavr `README.md:135` (`gh attestation verify <file>`) |
| The same for the app, from its repository | weavr-app `.github/workflows/release.yml:122` (`gh attestation verify <file>`) |
| The installer compares with weavr.dev only | weavr `docs/specs/2026-12-26-update-3.md:54` (`**The first installation.**`) |

## first-steps.md

| What the page says | Source |
| --- | --- |
| The first time the app asks for a folder | weavr-app `locales/en.json:235` (`key:first.title`) |
| Browse opens the chosen folder at once | weavr-app `src/ui/overlay.rs:1271` (`this.open_found(path, window, cx)`) |
| In the app a new folder begins without a shell | weavr `crates/client/src/messages.rs:175` (`A folder that is not stored yet begins without a shell.`) |
| Then the app offers what to start | weavr-app `locales/en.json:218` (`key:empty.title`) |
| A click on an entry starts it, where the window says | weavr-app `src/ui/dialogs.rs:130` (`None => this.start_from_list(i, window, cx)`) |
| Open a workspace, below the list on the left | weavr-app `src/ui/column.rs:223` (`self.foot_row("open-project"`) |
| The welcome window | weavr `apps/weavr/messages/en.json:1088` (`key:tui.welcome.title`) |
| F1 opens the command list | weavr-app `crates/model/src/keymap.rs:179` (`Command::Commands, &["F1"`) |
| Open a workspace: Ctrl+Shift+O | weavr-app `crates/model/src/keymap.rs:140` (`Command::OpenProject, &[`) |
| New terminal: Ctrl+Shift+N | weavr-app `crates/model/src/keymap.rs:121` (`Command::NewTerminal, &[`) |
| New terminal: Ctrl+B, C | weavr `apps/weavr/src/tui/keymap.rs:84` (`(b"C", "C")`) |
| Asking is a separate run that only reads | `weavr ask --help`: separate read-only run |
| Who can be asked | weavr `crates/adapter/src/features.rs:22` (`pub fn can_answer`) |

## update-and-uninstall.md

| What the page says | Source |
| --- | --- |
| The entry for the start at sign-in goes with the app on Windows | weavr-app `packaging/windows/uninstall.ps1:43` (`StartupApproved`) |
| And on a Mac | weavr-app `packaging/macos/uninstall.sh:22` (`dev.weavr.app.plist`) |
| An uninstaller from before does not know it | weavr `docs/specs/2026-12-29-session-13.md:135` (`has the uninstaller of that time`) |
| Once a day, only if GitHub names the same file, no terminal ends | weavr `apps/weavr/messages/en.json:1189` (`key:tui.updates.about_automatic`) |
| Both have to name the same file, for the app too | weavr `docs/specs/2026-12-26-update-3.md:71` (`AC-4 the same for the App alone`) |
| Turned off, neither is asked | weavr `apps/core/src/updates.rs:260` (`!state.off && (soon`) |
| Options of the command | `weavr update --help`: --check |
| Only from a person: update, on, off | weavr `apps/core/src/daemon/person.rs:55` (`Request::UpdateNow`) |
| Looking is allowed from anywhere | weavr `apps/core/src/daemon/person.rs:118` (`Request::UpdateStatus { .. }`) |
| Hand-built and package-managed copies | weavr `apps/weavr/messages/en.json:922` (`key:error.update_not_a_release`) |
| What a restart ends | weavr-app `locales/en.json:590` (`key:restart.about`) |
| Only Claude Code goes on with its conversation | weavr `crates/adapter/src/lib.rs:31` (`claude_open_since`) |
| Programs with a window close too | weavr-app `locales/en.json:591` (`key:restart.about_older`) |
| Uninstalling on Windows | https://weavr.dev/install.html |
| What the uninstaller of the app leaves | weavr-app `packaging/windows/uninstall.ps1:58` (`workspaces`) |
| Uninstalling on Linux and macOS: derived from what the installer writes | weavr `install/install.sh:135` (`for name in weavr-core weavr; do`) |
| Logging out deletes the keys from the secure store | weavr `apps/core/src/credentials.rs:166` (`fn log_out_in`) |
| Stopping asks if terminals run | weavr `apps/weavr/messages/en.json:21` (`key:prompt.daemon_stop`) |
| Most commands start the service | weavr `apps/weavr/src/commands.rs:381` (`let mut conn = match client::connect_or_start`) |
| Taking the skill away | `weavr skill remove --help`: Take the skill away |

## workspaces-tabs-panes.md

| What the page says | Source |
| --- | --- |
| The words | weavr `docs/kb/01-glossary.md:11` (`Workspace`) |
| The order never depends on what an agent does | weavr-app `crates/model/src/tree.rs:1` (`The order never depends on what an`) |
| Taking a workspace off the list | weavr-app `locales/en.json:439` (`key:project.forget_what`) |
| Pinning | weavr-app `locales/en.json:335` (`key:menu.pin`) |
| A description: 160 characters, only from a person | weavr `apps/weavr/messages/en.json:30` (`key:error.describe_from_session`) |
| The signs | weavr `apps/weavr/messages/en.json:1200` (`key:tui.signs`) |
| Closing: what is idle ends, else a question | weavr-app `locales/en.json:805` (`key:terminals.closing_hint`) |
| Undo closing: 8 seconds in the app | weavr-app `src/ui/closing.rs:22` (`TAKE_BACK`) |
| The last screen of an ended program | weavr `apps/weavr/messages/en.json:1447` (`key:tui.ended.no_screen`) |
| A helper leaves 30 seconds after its end | weavr `docs/specs/2026-12-24-session-10.md:22` (`H-9`) |

## coding-agents.md

| What the page says | Source |
| --- | --- |
| A line in the app offers the skill | weavr-app `locales/en.json:723` (`key:teach.missing`) |
| The nine tools and their commands | weavr `crates/adapter/templates/cursor.json:4` (`"programs"`) |
| Who answers: only with a tested read-only way | weavr `crates/adapter/src/features.rs:22` (`pub fn can_answer`) |
| Codex is not tested for it | weavr `crates/adapter/src/features.rs:51` (`support(codex, Feature::ReadOnly)`) |
| The app offers four tools | weavr-app `crates/model/src/launch.rs:45` (`Provider::ALL`) |
| Starting from the command | `weavr agents start --help`: [TASK] |
| States in the list | weavr `apps/weavr/messages/en.json:57` (`key:agents.state.background`) |
| Words for the states in the app | weavr-app `locales/en.json:706` (`key:stage.thinking`) |
| Background work, a click shows it: Claude Code and Antigravity | weavr `docs/specs/2026-12-24-adapter-11.md:17` (`K-4`) |
| Waiting: 300 seconds | `weavr agents wait --help`: 300 |
| Folders of the skill | weavr `crates/types/src/provider.rs:27` (`skills: Skills`) |
| A copy changed by hand | `weavr skill install --help`: --force |
| MCP | `weavr mcp --help`: the agent starts this, not you |
| Templates of one's own | weavr `crates/client/src/paths.rs:45` (`pub fn agents_dir`) |

## keyboard-and-mouse.md

| What the page says | Source |
| --- | --- |
| All keys of the app (compared by check.py) | weavr-app `crates/model/src/keymap.rs:119` (`pub const TABLE`) |
| All keys of the terminal interface (compared by check.py) | weavr `apps/weavr/src/tui/keymap.rs:81` (`pub const COMMANDS`) |
| Copy, paste, new line | weavr-app `src/ui/keys.rs:51` (`pub fn press`) |
| Shift+PageUp, menu key, Tab, Alt+Up | weavr-app `locales/en.json:275` (`key:keyboard.more`) |
| Keys in the list | weavr-app `src/ui/column.rs:828` (`("home", _)`) |
| Ctrl and the wheel change the size of the text | weavr-app `src/ui/terminal.rs:641` (`TerminalEvent::TextSize`) |
| Several lines into a shell: the app asks too | weavr-app `src/ui/pasting.rs:76` (`Paste::Asks`) |
| More than 5,000 characters are folded | weavr-app `crates/model/src/open_paste.rs:9` (`pub const MOST`) |
| Mouse in the terminal interface | weavr `apps/weavr/messages/en.json:984` (`key:tui.mouse.buttons`) |
| 10,000 lines | weavr `apps/weavr/src/tui/find.rs:19` (`HISTORY_LINES`) |
| Several lines into a shell: a question | weavr `docs/specs/2026-12-23-session-7.md:19` (`P-4`) |

## settings.md

| What the page says | Source |
| --- | --- |
| What the app starts with | weavr-app `crates/model/src/settings.rs:119` (`impl Default for Settings`) |
| What the left column is while it is small | weavr-app `crates/model/src/settings.rs:33` (`pub enum Strip`) |
| Text size 9 to 28 | weavr-app `crates/model/src/settings.rs:14` (`LARGEST_TEXT`) |
| Settings of the terminal interface | weavr `apps/weavr/src/settings.rs:12` (`pub struct Settings`) |
| Texts of the terminal interface | weavr `apps/weavr/messages/en.json:1175` (`key:tui.settings.about_going_on`) |
| Notifications only while the window is not in front | weavr-app `locales/en.json:50` (`key:alerts.when`) |
| The switches for the icon; a Mac has only the number | weavr-app `src/ui/settings_view.rs:182` (`A Mac has a number and no strip`) |
| Show pasted text open | weavr-app `locales/en.json:815` (`key:terminals.open_pastes_hint`) |
| The two switches for the start at sign-in | weavr-app `locales/en.json:619` (`key:sign_in.service_hint`) |
| Tell that I read | weavr `docs/specs/2026-12-30-conversation-12.md:191` (`"Tell that I read"`) |
| The window as well | weavr-app `locales/en.json:622` (`key:sign_in.window_hint`) |
| Turned off in the settings of Windows | weavr-app `locales/en.json:623` (`key:sign_in.off`) |
| A Mac does not tell of its Login Items | weavr-app `locales/en.json:620` (`key:sign_in.service_hint_mac`) |
| Only an installed Weavr starts by itself | weavr-app `locales/en.json:630` (`key:sign_in.not_installed`) |
| What starts, and what waits for the window | weavr `docs/specs/2026-12-29-session-13.md:66` (`does not go on by the service alone`) |
| A star is asked for once | weavr `docs/specs/2026-12-29-arrange-7.md:82` (`one kind request`) |
| WEAVR_LANG | weavr `apps/weavr/src/messages.rs:1` (`WEAVR_LANG`) |
| WEAVR_HOME | weavr `crates/client/src/paths.rs:1` (`WEAVR_HOME`) |
| Daily count and What is sent | weavr `apps/weavr/src/tui/count.rs:147` (`pub(super) fn count_rows`) |
| WEAVR_NO_COUNT | weavr `apps/core/src/count.rs:46` (`WEAVR_NO_COUNT`) |
| NO_COLOR | weavr `apps/weavr/src/tui/theme.rs:137` (`var("NO_COLOR")`) |

## desktop-app.md

| What the page says | Source |
| --- | --- |
| The field at the top left opens the command list | weavr-app `src/ui/column.rs:362` (`this.run(Command::Commands, window, cx)`) |
| The strip still has every terminal | weavr-app `src/ui/strip.rs:87` (`pub fn draw_strip`) |
| Pointing at it opens the column, and no terminal changes its size | weavr-app `src/ui/peek.rs:2` (`No terminal gets another size by it`) |
| The bar through what went by, and none where a program fills the screen | weavr-app `src/ui/history_bar.rs:27` (`or the program fills the screen`) |
| Which agents have marks for earlier prompts | weavr-app `src/earlier.rs:53` (`Provider::OpenCode \| Provider::Codex => None`) |
| Up to 20 marks | weavr-app `crates/model/src/marks.rs:6` (`pub const MOST`) |
| Pinned lines, and when they go | weavr-app `src/marked.rs:192` (`pub fn look`) |
| The margin with signs beside pins and prompts | weavr-app `src/ui/margin.rs:15` (`pub const WIDTH`) |
| Up to 50 pasted lines are open in Claude Code | weavr-app `crates/model/src/open_paste.rs:7` (`pub const LINES`) |
| The way back to the newest line | weavr-app `src/ui/frame.rs:1183` (`fn draw_way_back`) |
| What the icon in the taskbar says, and when | weavr-app `crates/model/src/taskbar.rs:37` (`pub fn look`) |
| More than nine are 9+ | weavr-app `crates/model/src/taskbar.rs:56` (`"9+"`) |
| The list of earlier prompts | weavr-app `src/ui/marks.rs:448` (`pub fn open_prompts`) |
| What the app is | weavr-app `README.md:3` (`# Weavr App`) |
| Words that the command list knows | weavr-app `locales/en.json:933` (`key:words.alone`) |
| Messages and notifications | weavr-app `locales/en.json:45` (`key:alerts.never`) |
| Closing the window | weavr-app `locales/en.json:4` (`key:about.keeps_running`) |
| Stopping the service ends every terminal | `weavr daemon stop --help`: every terminal it runs ends |

## terminal-interface.md

| What the page says | Source |
| --- | --- |
| Leaving | weavr `apps/weavr/messages/en.json:906` (`key:tui.cmd.leave`) |
| One terminal in this window | `weavr session attach --help`: Ctrl+B, then d |
| Weavr inside Weavr | weavr `apps/weavr/messages/en.json:487` (`key:error.nested`) |
| What only a person may do | weavr `apps/core/src/daemon/person.rs:9` (`pub(super) fn only`) |
| Colours by the background of the terminal | weavr `apps/weavr/src/tui/theme.rs:159` (`pub fn automatic`) |

## commands.md

| What the page says | Source |
| --- | --- |
| All commands (compared by check.py) | `weavr --help`: Start and look |
| Exit codes | weavr `apps/weavr/src/commands.rs:40` (`EXIT_UNEXPECTED`) |
| Which commands only a person may give | weavr `apps/core/src/daemon/person.rs:9` (`pub(super) fn only`) |
| Only a person allows the daily count | weavr `apps/core/src/daemon/person.rs:59` (`Request::CountAnswer { yes: true`) |
| Names | weavr `apps/weavr/messages/en.json:27` (`key:error.invalid_alias`) |

## account.md

| What the page says | Source |
| --- | --- |
| Connected, at the bottom left | weavr-app `locales/en.json:772` (`key:team.online`) |
| On Linux a login outlasts a restart where the desktop has a keyring | weavr `apps/core/src/credentials/stores.rs:1` (`The keyring of the kernel is on every computer and is empty after a`) |
| Logging in with GitHub | weavr `apps/weavr/messages/en.json:541` (`key:tui.team.github`) |
| What logging out ends | weavr-app `locales/en.json:759` (`key:team.log_out_what`) |
| Several accounts: what waits, what ends | weavr `docs/specs/2026-12-26-identity-3.md:39` (`### 3.1 What becomes of the account that is left`) |
| Five accounts at most | weavr `apps/core/src/kept.rs:23` (`const MOST`) |
| Switching on the Team page | weavr-app `locales/en.json:10` (`key:accounts.about`) |
| Two accounts at GitHub | weavr `apps/weavr/messages/en.json:566` (`key:tui.accounts.github`) |
| Computers of the account | `weavr devices --help`: rename or remove one |

## teams.md

| What the page says | Source |
| --- | --- |
| Without a name: whoever has the link first | weavr-app `locales/en.json:746` (`key:team.invite_label`) |
| The team one works with | weavr-app `src/ui/team_view.rs:584` (`"team.use"`) |
| What the app does with a team: create, join, invite, use another | weavr-app `src/ui/team_view.rs:556` (`fn draw_team_itself`) |
| Roles | weavr `docs/specs/2026-12-21-team-1.md:62` (`\| Operation \|`) |
| A role gives no access | weavr `docs/kb/60-security.md:19` (`WR-SEC-09`) |
| Who may do what | weavr `apps/weavr/messages/en.json:169` (`key:error.team_forbidden`) |
| An invitation works once | weavr-app `locales/en.json:749` (`key:team.invited_who`) |
| Whoever has the link first | `weavr team invite --help`: --open |
| The link holds the code | weavr `apps/core/src/teams.rs:153` (`The code inside an invite link`) |
| Joining shares nothing | weavr-app `locales/en.json:754` (`key:team.joined`) |
| The only owner | weavr `apps/weavr/messages/en.json:172` (`key:error.last_owner`) |
| Leaving and removing end what was shared | weavr `apps/weavr/messages/en.json:235` (`key:team.removed`) |

## sharing.md

| What the page says | Source |
| --- | --- |
| Share, in the menu of a right click | weavr-app `locales/en.json:339` (`key:menu.share`) |
| What they may do | weavr-app `locales/en.json:666` (`key:share.may_ask`) |
| What they cannot do | weavr-app `locales/en.json:681` (`key:share.not_watch`) |
| Watching live: one terminal, one person, an hour at most | weavr `apps/weavr/messages/en.json:333` (`key:error.live_alone`) |
| 15 minutes without a time | `weavr grant --help`: --view |
| The code: once, five minutes, and what comes of it | weavr `apps/weavr/messages/en.json:288` (`key:grant.live_code`) |
| Nobody connects without an open window; the red sign | weavr `apps/weavr/messages/en.json:674` (`key:tui.live.window`) |
| What is seen, and what is not | weavr `docs/specs/2026-12-24-remote-2.md:5` (`R-5`) |
| The key ends every live sharing | weavr `docs/specs/2026-12-24-remote-2.md:5` (`R-8`) |
| The page comes from the server; no review yet | weavr `docs/specs/2026-12-24-remote-2.md:157` (`## Known gaps`) |
| The agent has the permissions given there | weavr-app `locales/en.json:640` (`key:share.can_ask`) |
| The four choices of what is approved | weavr `docs/specs/2026-12-24-policy-3.md:14` (`\| Mode (approval_mode) \|`) |
| At most 30 an hour | weavr-app `locales/en.json:670` (`key:share.means_answers`) |
| An answer read from the screen waits for its owner | weavr `docs/specs/2026-12-24-policy-3.md:27` (`A-5`) |
| Later terminals and later members | weavr-app `locales/en.json:673` (`key:share.means_everyone`) |
| A share follows the folder | weavr-app `crates/model/src/tree.rs:28` (`A share follows this one`) |
| Times | `weavr grant --help`: --duration |
| Up to 365 days | weavr `apps/weavr/messages/en.json:328` (`key:error.grant_duration`) |
| Taking back | `weavr revoke --help`: --all |

## questions.md

| What the page says | Source |
| --- | --- |
| What one does with an answer before it goes | weavr-app `src/ui/questions_view.rs:325` (`"questions.send"`) |
| Asking, 300 seconds | `weavr ask --help`: 300 |
| What becomes of a question | weavr-app `locales/en.json:94` (`key:asked.waits_for_owner`) |
| A question lives 24 hours | weavr `apps/core/src/conversation.rs:249` (`REQUEST_TTL_MS`) |
| The computer is not connected | weavr-app `locales/en.json:76` (`key:asked.offline`) |
| No reason is given for a no | `weavr inbox decline --help`: not told why |
| Yes, No, Later | weavr-app `locales/en.json:493` (`key:questions.way_live`) |
| Write the answer | weavr-app `locales/en.json:497` (`key:questions.write`) |
| It waits for a free agent and an empty row | weavr-app `locales/en.json:478` (`key:questions.queued`) |
| Who can be given a question: the templates with an input row | weavr `crates/adapter/templates/antigravity.json:6` (`"input"`) |
| Writing the answer oneself | `weavr inbox release --help`: --text |

## team-messages.md

| What the page says | Source |
| --- | --- |
| Rooms, 2,000 messages, 14 days | weavr `docs/specs/2026-12-25-conversation-4.md:47` (`S-1`) |
| Waiting for a computer that is off | weavr `docs/specs/2026-12-25-conversation-4.md:48` (`S-2`) |
| A message may wait at the server | weavr-app `locales/en.json:1202` (`key:talk.passes`) |
| The signs below one's own message | weavr-app `crates/model/src/talk.rs:111` (`pub fn picture`) |
| What each sign says | weavr-app `locales/en.json:1212` (`key:talk.sign_here`) |
| The one who is furthest behind decides | weavr `docs/specs/2026-12-30-conversation-12.md:160` (`One sign for many readers`) |
| What counts as read | weavr `docs/specs/2026-12-30-conversation-12.md:178` (`A message is read when it stops being unread`) |
| Tell that I read, both ways | weavr `docs/specs/2026-12-30-conversation-12.md:192` (`It works both ways`) |
| For whom a message is encrypted | weavr `docs/specs/2026-12-29-conversation-10.md:102` (`M-1`) |
| What goes as before, and until when | weavr `docs/specs/2026-12-29-conversation-10.md:123` (`No computer of a reader has a key`) |
| The words "not encrypted" | weavr-app `locales/en.json:1313` (`key:sealed.not_locked`) |
| At a message | weavr-app `locales/en.json:1361` (`key:sealed.mark`) |
| A computer that keeps no key | weavr `docs/specs/2026-12-29-conversation-10.md:66` (`K-5`) |
| A teammate's new computer, and the press | weavr `docs/specs/2026-12-29-conversation-10.md:77` (`N-4`) |
| One's own new computer | weavr-app `locales/en.json:1327` (`key:sealed.own_new_computer`) |
| Comparing by a code | weavr-app `locales/en.json:1369` (`key:sealed.compare_what`) |
| Five minutes, five tries, once | weavr-app `locales/en.json:1409` (`key:sealed.code_not_accepted`) |
| A reinstalled computer: the old one goes first | weavr `docs/specs/2026-12-29-conversation-10.md:77` (`N-4`) |
| Which keyrings, and that only GNOME's was tried | weavr `docs/kb/adr/0029-two-keyrings-on-linux.md:42` (`KeePassXC`) |
| One's own computers from the first day, for two weeks | weavr `docs/specs/2026-12-29-conversation-10.md:83` (`a line names each of these for two weeks`) |
| The commands about the computers of a team | weavr `apps/weavr/messages/en.json:1381` (`key:help.cmd.team.computers`) |
| The sign on a phone | weavr `apps/core/src/remote_access/messages.rs:17` (`const NOT_LOCKED`) |
| A command runs by itself only after a press for that computer | weavr `docs/specs/2026-12-29-conversation-10.md:109` (`A command runs by itself (ADR-0026) only for a computer`) |
| Enter and Shift+Enter | weavr-app `locales/en.json:1196` (`key:talk.enter_sends`) |
| Team commands | weavr `docs/specs/2026-12-25-conversation-4.md:56` (`### 3.3 Team commands`) |
| Nothing goes to an agent without a press | weavr `docs/specs/2026-12-25-conversation-4.md:3` (`C-4`) |
| Everyone in a message | weavr `docs/specs/2026-12-28-conversation-8.md:45` (`E-3`) |
| Giving a command to the team | weavr-app `locales/en.json:1280` (`key:offer.give_what`) |
| Thirty kilobytes in four messages | weavr-app `crates/model/src/offer.rs:10` (`pub const MOST_PARTS`) |
| A teammate's command is read to its end first | weavr-app `locales/en.json:1300` (`key:offer.to_the_end`) |
| A teammate's command never runs by itself | weavr-app `crates/model/src/talk.rs:316` (`self.from.is_none()`) |
| The text that was turned on works until the yes | weavr-app `locales/en.json:1288` (`key:offer.changed`) |
| Only in the team it came from | weavr-app `crates/model/src/talk.rs:320` (`pub fn is_of`) |
| One command of a name, or a copy | weavr-app `locales/en.json:1307` (`key:offer.taken`) |
| A command that runs by itself, and what it means | weavr-app `locales/en.json:1259` (`key:talk.alone_what`) |
| Ten commands an hour | weavr-app `crates/model/src/talk.rs:22` (`pub const AN_HOUR`) |
| Where Weavr cannot tell who sees the terminal | weavr-app `crates/model/src/unseen.rs:78` (`live.as_ref().is_some_and(Vec::is_empty)`) |
| Not free for ten minutes | weavr-app `src/ui/mods_unseen.rs:26` (`const WAITS`) |
| One's own commands in the list, shown or not | weavr-app `crates/model/src/writing.rs:163` (`pub fn shown_in`) |
| Pull requests and issues by # | weavr-app `src/ui/numbers.rs:96` (`pub fn look_at_numbers`) |
| When its owner is asked after all | weavr `docs/specs/2026-12-28-conversation-8.md:60` (`B-8`) |
| Teammates see the name only | weavr-app `locales/en.json:1256` (`key:talk.sees_what`) |
| The line that the agent gets | weavr-app `locales/en.json:1245` (`key:talk.line`) |

## browser.md

| What the page says | Source |
| --- | --- |
| What a paired browser may do | weavr `apps/weavr/messages/en.json:722` (`key:remote.allows`) |
| Its page comes from Weavr's server | weavr-app `locales/en.json:578` (`key:remote.page`) |
| The code: once, five minutes | weavr `apps/weavr/messages/en.json:730` (`key:remote.pair_waits`) |
| The app shows the picture too, where it fits | weavr-app `src/ui/pair_picture.rs:14` (`pub fn fits_in`) |
| Browsers that are new enough | weavr `docs/specs/2026-12-22-remote-1.md:117` (`A browser without X25519`) |
| 90 days | weavr `docs/specs/2026-12-22-remote-1.md:124` (`D-6`) |
| Size, phone, narrow screens | weavr `docs/specs/2026-12-22-remote-1.md:155` (`"Fit to this screen"`) |
| Keys that the browser keeps, F6 | weavr `docs/specs/2026-12-22-remote-1.md:393` (`Keys the browser keeps`) |
| Cutting off turns it off | weavr `docs/specs/2026-12-22-remote-1.md:74` (`Cutting off means turning off.`) |
| Background work in the browser | weavr `docs/specs/2026-12-26-remote-3.md:10` (`what it started`) |
| Turning on and pairing only by a person | weavr `apps/core/src/daemon/person.rs:31` (`Request::RemotePair`) |
| What was typed may still run | weavr `apps/weavr/messages/en.json:791` (`key:remote.may_go_on`) |

## mods-and-themes.md

| What the page says | Source |
| --- | --- |
| What a permission says | weavr-app `locales/en.json:1069` (`key:mods.may_terminals`) |
| Starting agents, seen first or not | weavr-app `locales/en.json:1097` (`key:mods.starts_unasked_hint`) |
| Working with one's logins | weavr-app `locales/en.json:1063` (`key:mods.may_logins`) |
| What a mod wrote and its errors, on its page | weavr-app `src/ui/mods_view.rs:496` (`let said = (!m.said.is_empty())`) |
| The switch on the card | weavr-app `locales/en.json:1106` (`key:mods.line_lets`) |
| It counts once its owner says yes to the card, and is not there where the card comes in any case | weavr-app `src/ui/mods_unseen.rs:243` (`fn lets(&self, line: &Line) -> Lets`) |
| The menu of a small panel | weavr-app `src/ui/part_menu.rs:142` (`from the sign in a strip`) |
| How many lines and agents go unseen | weavr-app `docs/mods.md:128` (`six agents start unseen in an hour`) |
| An entry opens as a page of its own | weavr-app `src/ui/gallery_view.rs:269` (`pub fn draw_entry`) |
| Its README | weavr-app `src/ui/readme_view.rs:172` (`pub fn draw_readme`) |
| Mods in the left column | weavr-app `src/ui/mods_list.rs:36` (`pub fn draw_mods_part`) |
| A small panel at the left or right | weavr-app `src/ui/mods.rs:599` (`pub fn shrink_panel`) |
| What a mod can never do | weavr-app `locales/en.json:1073` (`key:mods.may_not`) |
| Whether somebody has looked | weavr-app `locales/en.json:999` (`key:mods.not_looked_at`) |
| Where a mod or theme may come from | weavr-app `locales/en.json:1016` (`key:mods.from_hint`) |
| Stopped mods | weavr-app `locales/en.json:1048` (`key:mods.stopped_failed`) |
| What stands in the gallery today | https://weavr.dev/gallery.json |
| What a removed mod takes with it | weavr-app `locales/en.json:1081` (`key:mods.remove_what`) |

## write-a-mod.md

| What the page says | Source |
| --- | --- |
| The interface | weavr-app `docs/mods.md:11` (`## Your first mod`) |
| What a script finds | weavr-app `crates/mods/src/prelude.js:38` (`const weavr = {`) |
| An unknown field is an error | weavr-app `crates/model/src/mods.rs:351` (`struct Written {`) |
| The folder has the name of the id | weavr-app `src/mods/store.rs:306` (`the folder is called`) |
| Another name of the folder is shown as a mistake | weavr-app `src/mods/store.rs:23` (`const NAME`) |
| A new permission stops the mod | weavr-app `locales/en.json:1042` (`key:mods.asks_more`) |

## mod-reference.md

| What the page says | Source |
| --- | --- |
| Fields | weavr-app `docs/mods.md:49` (`## mod.json`) |
| Rules for the id | weavr-app `crates/model/src/mods.rs:388` (`pub fn id_is_good`) |
| Sizes of a panel | weavr-app `crates/model/src/mods.rs:170` (`Side::Left \| Side::Right => (160, 900)`) |
| Calls | weavr-app `crates/mods/src/prelude.js:38` (`const weavr = {`) |
| What each call needs | weavr-app `crates/model/src/calls.rs:159` (`pub fn read(`) |
| Commands a mod may run | weavr-app `crates/model/src/calls.rs:15` (`pub const COMMANDS`) |
| Starting an agent | weavr-app `docs/mods.md:132` (`**Starting an agent.**`) |
| Six an hour, three at a time | weavr-app `docs/mods.md:128` (`six agents start unseen in an hour`) |
| A press holds 3 seconds | weavr-app `src/ui/mods.rs:42` (`const PRESSED`) |
| 3 seconds between notices | weavr-app `src/ui/mods.rs:44` (`const BETWEEN_NOTICES`) |
| 64 calls, timers of a second | weavr-app `crates/mods/src/prelude.js:6` (`const MOST_CALLS`) |
| Parts and what they take | weavr-app `crates/model/src/parts.rs:488` (`"column" \| "row" \| "scroll" =>`) |
| A part or an icon that is not known | weavr-app `docs/mods.md:233` (`**A Weavr that does not know a part or an icon**`) |
| A choice, several of a list, what a row says | weavr-app `docs/mods.md:178` (`**Several of a list.**`) |
| Another order | weavr-app `docs/mods.md:209` (`**Another order.**`) |
| A menu | weavr-app `docs/mods.md:161` (`**A menu of a part.**`) |
| Logins of gh, and what is refused | weavr-app `crates/model/src/gh.rs:33` (`pub fn for_a_mod`) |
| A panel that is a line | weavr-app `crates/model/src/mods.rs:185` (`const HIGHER_THAN_A_LINE`) |
| 200 choices | weavr-app `crates/model/src/parts.rs:250` (`pub const MOST: usize = 200`) |
| 12 parts of a ring | weavr-app `crates/model/src/pictures.rs:35` (`pub const MOST: usize = 12`) |
| 60 bars | weavr-app `crates/model/src/pictures.rs:50` (`pub const MOST: usize = 60`) |
| 3000 parts, 8000 bytes | weavr-app `crates/model/src/parts.rs:12` (`pub const MOST_PARTS`) |
| Time, memory | weavr-app `crates/mods/src/lib.rs:61` (`impl Default for Limits`) |
| A program: 30 seconds; an answer: 2 MB | weavr-app `src/mods/outside.rs:19` (`const PROGRAM`) |
| 4 MB of scripts, 1 MB kept | weavr-app `src/mods/store.rs:21` (`const LARGEST_SCRIPTS`) |
| 400 files, 20 MB | weavr-app `src/mods/bring.rs:15` (`const MOST_FILES`) |

## make-a-theme.md

| What the page says | Source |
| --- | --- |
| Fields | weavr-app `docs/mods.md:235` (`## Themes`) |
| Names of the colours | weavr-app `crates/model/src/theme.rs:39` (`pub const DARK`) |
| What is hard to read | weavr-app `crates/model/src/theme.rs:187` (`pub fn unreadable`) |
| Colours that are not used | weavr-app `locales/en.json:1033` (`key:mods.colours_not_used`) |

## publish.md

| What the page says | Source |
| --- | --- |
| How the gallery fills | weavr `docs/specs/2026-12-26-mods-2.md:18` (`## 2. The list`) |
| What is shown | weavr-app `docs/mods.md:269` (`## Give it to others`) |
| Usually a few hours | https://weavr.dev/mods.html |
| Replacing a copy | weavr-app `locales/en.json:1084` (`key:mods.replace_changed`) |

## what-the-server-sees.md

| What the page says | Source |
| --- | --- |
| Who sees what | weavr `docs/kb/60-security.md:38` (`## Data classes`) |
| Principles | weavr `docs/kb/60-security.md:11` (`WR-SEC-01`) |
| A server that was taken over | weavr `docs/kb/60-security.md:62` (`A curious or compromised server.`) |
| The page comes from the server | weavr `docs/specs/2026-12-22-remote-1.md:297` (`### 3.11 What does it not protect against?`) |
| An account that was taken over | weavr `docs/kb/60-security.md:74` (`The owner's own account is taken over.`) |
| A gate, not a hard boundary | weavr `docs/kb/60-security.md:73` (`This is a gate, not a hard boundary`) |
| Messages of the team | weavr `docs/specs/2026-12-25-conversation-4.md:47` (`S-1`) |
| What the server keeps for messages | weavr `docs/specs/2026-12-29-conversation-10.md:177` (`except the public key of each computer`) |
| What a server that was taken over can do with messages | weavr `docs/kb/adr/0028-the-team-is-encrypted-between-its-computers.md:101` (`Give false keys from the first day`) |
| Who writes to whom, and how long it is | weavr `docs/kb/adr/0028-the-team-is-encrypted-between-its-computers.md:90` (`about how long it is`) |
| No connection without an account | weavr `apps/weavr/messages/en.json:144` (`key:status.local`) |
| What the daily count sends, and only after a yes | weavr `docs/specs/2026-12-26-count-1.md:72` (`### 3.2 What is sent`) |
| Its connection is apart from the account | weavr `docs/specs/2026-12-26-count-1.md:203` (`AC-15`) |
| What is kept of it | weavr `docs/specs/2026-12-26-count-1.md:127` (`### 3.5 At the other end`) |
| The terminal interface asks once | weavr `apps/weavr/src/tui/count.rs:103` (`pub fn count_due`) |
| The looks for a new version | weavr `README.md:141` (`once a day it asks weavr.dev`) |
| What GitHub learns | weavr `docs/specs/2026-12-26-update-3.md:48` (`## 5. What GitHub learns`) |
| What two places do not protect | weavr `docs/specs/2026-12-26-update-3.md:52` (`## 6. What this does not protect`) |
| What mods reach | weavr `README.md:149` (`a mod reaches only the addresses`) |
| What the server keeps | weavr `README.md:144` (`**What the server keeps:**`) |
| What it knows while the computer is connected | weavr `README.md:145` (`**What it knows while you are connected:**`) |
| What passes through it | weavr `README.md:146` (`**What passes through it:**`) |
| The gallery's address | weavr-app `crates/model/src/gallery.rs:12` (`pub const ADDRESS`) |
| The README of an entry comes from weavr.dev | weavr-app `crates/model/src/readme.rs:13` (`pub const SITE`) |
| A list of pull requests asks GitHub about up to five repositories | weavr-app `crates/model/src/numbers.rs:18` (`const REPOSITORIES`) |

## files.md

| What the page says | Source |
| --- | --- |
| The folder on each system | weavr `crates/client/src/paths.rs:29` (`ProjectDirs::from`) |
| Files of the service | weavr `crates/client/src/paths.rs:39` (`daemon.lock`) |
| The socket on Linux and macOS | weavr `apps/core/src/ipc/transport.rs:81` (`weavr.sock`) |
| account.json | weavr `crates/client/src/account.rs:44` (`account.json`) |
| known-computers.json | weavr `apps/core/src/team_keys/known.rs:25` (`known-computers.json`) |
| only-locked.json | weavr `apps/core/src/talk/last_day.rs:49` (`only-locked.json`) |
| in-keyring.json | weavr `apps/core/src/credentials/desktop.rs:21` (`"in-keyring.json"`) |
| app-star.json | weavr-app `src/ui/star.rs:32` (`-star.json`) |
| count.json | weavr `apps/core/src/count.rs:39` (`count.json`) |
| Messages: 2,000 | weavr `docs/specs/2026-12-25-conversation-4.md:47` (`S-1`) |
| talk.json.unreadable, conversations.json.unreadable | weavr `apps/core/src/files.rs:57` (`.unreadable-`) |
| Mods and designs | weavr-app `src/mods/store.rs:125` (`const FOLDER`) |
| The last screen is never written down | weavr `docs/kb/60-security.md:51` (`never written to disk`) |

## troubleshooting.md

| What the page says | Source |
| --- | --- |
| The list of known computers cannot be read | weavr `apps/weavr/messages/en.json:215` (`key:error.computers_unreadable`) |
| A blocked installation | https://weavr.dev/install.ps1 |
| weavr-core is missing | weavr `apps/weavr/messages/en.json:16` (`key:error.core_missing`) |
| GitHub gave no answer | weavr `apps/weavr/messages/en.json:928` (`key:error.update_github_unreachable`) |
| GitHub does not have it yet | weavr `apps/weavr/messages/en.json:929` (`key:error.update_not_at_github`) |
| Two different files | weavr `apps/weavr/messages/en.json:930` (`key:error.update_sources_differ`) |
| The line before typed commands | weavr `apps/weavr/messages/en.json:25` (`key:notice.update_differs`) |
| After these it looks again within the hour | weavr `apps/core/src/updates.rs:21` (`const SOON`) |
| A keyring that is locked, and what helps | weavr `apps/weavr/messages/en.json:130` (`key:error.keyring_locked`) |
| The app shows the word only | weavr-app `src/ui/shell.rs:2125` (`"refused.other"`) |
| Where programs are looked for | weavr `crates/client/src/search.rs:16` (`pub fn search_path`) |
| How an agent is read | `weavr agents explain --help`: when the state shown for an agent is wrong |
| An agent goes on only when it is certain | weavr `docs/specs/2026-12-24-adapter-13.md:17` (`G-2`) |
| Ended with a code | weavr-app `locales/en.json:413` (`key:pane.ended_code`) |
| Colours: COLORTERM, NO_COLOR | weavr `apps/weavr/src/tui/theme.rs:140` (`"COLORTERM"`) |
| The window does not answer | weavr-app `locales/en.json:700` (`key:shut.no_answer`) |
| As administrator | weavr-app `locales/en.json:702` (`key:shut.not_allowed`) |
| A command from inside a terminal | weavr `apps/weavr/messages/en.json:301` (`key:error.refused_from_session`) |
| HTTPS and WebSocket | weavr `apps/weavr/messages/en.json:152` (`key:error.server_unreachable`) |
| Why a question waits | weavr-app `locales/en.json:490` (`key:questions.waits_typing`) |
| States of the browser, the code | weavr `docs/specs/2026-12-22-remote-1.md:124` (`D-6`) |

## faq.md

| What the page says | Source |
| --- | --- |
| Licence | weavr `Cargo.toml:20` (`license =`) |
| What the daily count tells | weavr `docs/specs/2026-12-26-count-1.md:72` (`### 3.2 What is sent`) |
| The shell without a choice | weavr `crates/session/src/pty.rs:136` (`new_default_prog`) |
| An agent that answers asks nobody | weavr `docs/specs/2026-12-24-policy-3.md:30` (`A-8`) |
| The server is closed | weavr `docs/kb/01-glossary.md:71` (`Its server side is closed source`) |

## words.md

| What the page says | Source |
| --- | --- |
| The words | weavr `docs/kb/01-glossary.md:7` (`## Local work`) |
