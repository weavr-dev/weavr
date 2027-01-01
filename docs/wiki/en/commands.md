---
title: All commands
summary: Every weavr command with an example, its options, and the exit codes for scripts.
order: 12
group: In the terminal
---

# All commands

`weavr` alone opens [the terminal interface](terminal-interface.md) in the folder you are in. Every command explains itself:

```sh
weavr --help
weavr grant --help
```

In the examples `api`, `web` and `tests` are names of terminals. `@deniz` and `@elif` are teammates.

**Commands marked with ◆** work only in a terminal outside Weavr. Inside one an agent could give them in your name, so they are refused there. The app and the terminal interface offer the same things.

Many commands take `--json`, for scripts.

## Terminals and workspaces

| Command | What it does | Example |
| --- | --- | --- |
| `weavr sessions` | Lists the terminals: name, state, folder and id | `weavr sessions --json` |
| `weavr session start` | Starts a program in a new terminal; your shell if you name none | `weavr session start --name web -- npm run dev` |
| `weavr session attach` | Shows one terminal in this window | `weavr session attach web` |
| `weavr session rename` | Gives a terminal a new name | `weavr session rename web shop-web` |
| `weavr session describe` ◆ | Says in one line what it is for; `--clear` removes the line | `weavr session describe web "The shop's front end"` |
| `weavr session terminate` | Ends the program; asks first, unless you add `--yes` | `weavr session terminate web` |
| `weavr workspace open` | Opens a folder in the interface | `weavr workspace open shop` |
| `weavr workspace list` | Lists your workspaces, the one used last first | `weavr workspace list` |

`weavr session start` also takes `--cwd` for the folder. What stands after `--` is the program with its own options.

A name has no spaces, no `@` and no `/`, and does not look like an id (`ses_…`). If two terminals have the same name, use the id from `weavr sessions`.

## Agents

| Command | What it does | Example |
| --- | --- | --- |
| `weavr agents` | Lists the agents and whether one waits for you | `weavr agents` |
| `weavr agents start` | Starts an agent, also with a first task | `weavr agents start codex "Review stock.py" --name review` |
| `weavr agents wait` | Waits until it is done or asks something | `weavr agents wait review --timeout 600` |
| `weavr agents versions` | Lists the versions of the installed agents, and how each updates itself | `weavr agents versions` |
| `weavr agents features` | Shows what Weavr can do with the agent in a terminal | `weavr agents features api` |
| `weavr agents explain` | Shows how Weavr reads its screen | `weavr agents explain api` |
| `weavr agents template` | Prints the template Weavr reads a tool with | `weavr agents template claude-code` |
| `weavr ask` | Asks an agent a question, here or at a teammate's | `weavr ask api "Which port do you use?"` |
| `weavr skill` | Shows where the Weavr skill is installed | `weavr skill` |
| `weavr skill install` | Puts it where your agents look, or renews it | `weavr skill install` |
| `weavr skill remove` | Takes it away | `weavr skill remove` |
| `weavr mcp` | Weavr's tools for an agent; the agent starts this, not you | `claude mcp add weavr -- weavr mcp` |

`weavr agents start` also takes `--model` and `--cwd`. `--timeout` counts seconds, 300 if you leave it out. More: [agents](coding-agents.md).

## Sharing and questions

`<ID>` is the id of a question, as `weavr inbox`, `weavr ask` or `weavr conversation list` shows it.

| Command | What it does | Example |
| --- | --- | --- |
| `weavr grant` ◆ | Shares a terminal, a workspace or everything here | `weavr grant @deniz api --ask --duration 2h` |
| `weavr grant … --view` ◆ | Lets one person watch one terminal live, without typing | `weavr grant @deniz api --view --duration 15m` |
| `weavr grants` | Lists what you share and what is shared with you | `weavr grants` |
| `weavr revoke` ◆ | Stops sharing with one person, or with `--all` | `weavr revoke @deniz api` |
| `weavr inbox` | Lists the questions teammates sent | `weavr inbox` |
| `weavr inbox show` | Shows one question and the draft answer | `weavr inbox show <ID>` |
| `weavr inbox accept` ◆ | Gives the question to the agent | `weavr inbox accept <ID>` |
| `weavr inbox decline` ◆ | Turns it down | `weavr inbox decline <ID>` |
| `weavr inbox release` ◆ | Sends the draft, or your own text | `weavr inbox release <ID> --text "It is port 4000."` |
| `weavr inbox discard` ◆ | Throws the draft away | `weavr inbox discard <ID>` |
| `weavr conversation list` | Lists the questions you asked | `weavr conversation list` |
| `weavr conversation show` | Shows how one stands, and its answer | `weavr conversation show <ID>` |
| `weavr conversation cancel` | Takes back a question that still waits | `weavr conversation cancel <ID>` |

Options of `weavr grant`:

| Option | What it does |
| --- | --- |
| `--workspace` | Every terminal of a workspace, later ones too. With a folder, that workspace; else this one |
| `--everything` | Every terminal on this computer, later ones too |
| `--ask` | They see it and its state and may ask its agent |
| `--view` | They watch this one terminal live and cannot type; an hour at most. Not together with `--ask`, `--approve`, `--workspace` or `--everything` |
| `--capability` | Only one thing instead: `discover`, `status` or `ask` |
| `--duration` | `30m`, `4h`, `7d` or `unlimited`; one hour if you leave it out, with `--view` 15 minutes |
| `--approve` | What you are asked about: `both`, `questions`, `answers` or `nothing` |
| `--team` | The team, if you share several with that person |
| `--yes` | Does not ask before it shares. It does not work with `--view`, whose warning a person has to read |

What each choice means: [sharing](sharing.md). How a question goes: [questions and answers](questions.md).

## Teams

| Command | What it does | Example |
| --- | --- | --- |
| `weavr teams` | Lists your teams; the active one is marked | `weavr teams` |
| `weavr team create` ◆ | Makes a team; you become its owner | `weavr team create "Shop"` |
| `weavr team use` ◆ | Chooses the active team | `weavr team use Shop` |
| `weavr team sessions` | Lists what teammates share with you | `weavr team sessions` |
| `weavr team members` | Lists the members and their roles | `weavr team members` |
| `weavr team computers` | Lists the computers of the team, and how each is known here | `weavr team computers` |
| `weavr team compare` ◆ | Compares this computer with one of a teammate, by a code that you read out on a call; `--enter` takes theirs | `weavr team compare @elif` |
| `weavr team confirm` ◆ | Says that a new computer is really theirs, after you have asked them | `weavr team confirm @elif` |
| `weavr team invite` ◆ | Invites a person, or with `--open` whoever comes first | `weavr team invite @elif --expires 7d` |
| `weavr team invites` | Lists invitations that nobody has used yet | `weavr team invites` |
| `weavr team uninvite` ◆ | Cancels one of them | `weavr team uninvite <ID>` |
| `weavr team join` ◆ | Joins with the code or link of an invitation | `weavr team join <CODE>` |
| `weavr team role` ◆ | Makes a member `admin` or `member` | `weavr team role @elif admin` |
| `weavr team remove` ◆ | Removes a member | `weavr team remove @elif` |
| `weavr team leave` ◆ | Leaves the team | `weavr team leave` |
| `weavr team transfer` ◆ | Makes another member the owner | `weavr team transfer @elif` |
| `weavr team rename` ◆ | Gives the team a new name | `weavr team rename "Shop and stock"` |
| `weavr team delete` ◆ | Deletes the team for everyone | `weavr team delete` |

`<ID>` is what `weavr team invites` shows, `<CODE>` the code or the link you were sent. These act on the active team, or on the one you name with `--team`. More: [teams](teams.md), and for the computers [messages in the team](team-messages.md).

## Your account and this computer

| Command | What it does | Example |
| --- | --- | --- |
| `weavr login` ◆ | Logs this computer in | `weavr login --name office` |
| `weavr logout` ◆ | Takes this computer out of the account; its terminals go on | `weavr logout` |
| `weavr logout --all` ◆ | The same for every account kept here | `weavr logout --all` |
| `weavr accounts` ◆ | Lists the accounts on this computer | `weavr accounts` |
| `weavr account use` ◆ | Changes to another one that is kept here | `weavr account use deniz` |
| `weavr whoami` | Shows the account | `weavr whoami` |
| `weavr status` | Shows whether you are logged in and connected | `weavr status` |
| `weavr devices` | Lists the computers of your account | `weavr devices` |
| `weavr devices rename` ◆ | Renames one | `weavr devices rename office office-pc` |
| `weavr devices code` ◆ | Shows the code of this computer, to type at another one of your account | `weavr devices code` |
| `weavr devices confirm` ◆ | Takes the code that a new computer of yours shows, so that your messages go there too | `weavr devices confirm "Laptop"` |
| `weavr devices remove` ◆ | Removes one; it is disconnected at once | `weavr devices remove old-laptop` |
| `weavr remote` | Shows whether remote access is on, and the browsers | `weavr remote` |
| `weavr remote on` ◆ | Lets the browsers you paired in | `weavr remote on` |
| `weavr remote pair` ◆ | Shows a code to type in your browser | `weavr remote pair` |
| `weavr remote off` | Cuts connected browsers off and lets none in | `weavr remote off` |
| `weavr remote forget` | Forgets one browser | `weavr remote forget phone` |
| `weavr remote notices on` ◆ | Lets your phones hear that an agent has finished or waits; this is so at first | `weavr remote notices on` |
| `weavr remote notices off` | Tells no phone, also when one asks | `weavr remote notices off` |
| `weavr remote messages on` ◆ | Lets you read and write team messages on one phone or browser; says first what that means | `weavr remote messages on phone` |
| `weavr remote messages off` | Takes that back from one, or from all | `weavr remote messages off` |
| `weavr awake` | Shows whether the computer stays awake while an agent works | `weavr awake` |
| `weavr awake --on` ◆ | Keeps it awake then, while it is plugged in; this is so at first | `weavr awake --on` |
| `weavr awake --off` ◆ | Lets it sleep as usual | `weavr awake --off` |
| `weavr daemon stop` | Stops the local service. **Every terminal ends** | `weavr daemon stop` |

More: [account](account.md), [your terminals in the browser](browser.md).

## Updates

| Command | What it does | Example |
| --- | --- | --- |
| `weavr update` ◆ | Installs the newest version now, or says why not | `weavr update` |
| `weavr update --check` | Only says whether there is one | `weavr update --check` |
| `weavr update --off` ◆ | Installs new versions only when you ask | `weavr update --off` |
| `weavr update --on` ◆ | Lets new versions come by themselves | `weavr update --on` |

## The daily count

| Command | What it does | Example |
| --- | --- | --- |
| `weavr count` | Shows whether the daily count is on, and exactly what goes | `weavr count` |
| `weavr count --on` ◆ | Allows it | `weavr count --on` |
| `weavr count --off` | Ends it | `weavr count --off` |

Nothing is sent without a yes. More: [what the server sees](what-the-server-sees.md).

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Done |
| `1` | Something unexpected went wrong |
| `2` | The command was not written correctly, or a name fits several terminals |
| `3` | Refused: not allowed, or not possible here |
| `4` | Not found, or not reachable |
| `5` | The time was up |

These are the codes of the `weavr` command itself. A code that is shown in the pane of an ended program belongs to that program.
