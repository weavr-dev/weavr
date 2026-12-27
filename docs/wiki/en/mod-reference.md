---
title: Reference for mods
summary: Every field of mod.json, everything a script can call, every part of a panel, and the limits.
order: 20
group: Make it yours
---

# Reference for mods

New to this? Begin with [your first mod](write-a-mod.md). The same interface is described for developers in the [guide in the app's repository](https://github.com/weavr-dev/weavr-app/blob/main/docs/mods.md), and the [mods made by Weavr](https://github.com/weavr-dev/weavr-app/tree/main/gallery/mods) use nothing else.

## mod.json

A mod is a folder with `mod.json` and at least one script. The folder has the name of the `id`.

| Field | Needed | What it is |
| --- | --- | --- |
| `format` | yes | `1` |
| `id` | yes | 2 to 40 small letters, digits and `-`; no `-` at the start or the end |
| `name` | yes | A text of up to 60 characters |
| `about` | | Up to about 400 characters |
| `version`, `author` | | Texts |
| `home` | | An `https://` address |
| `main` | | The script to start; `main.js` if left out |
| `panel` | | `side` and `size`, see below. Without it the mod has no panel |
| `commands` | | A list of `{"id", "title"}`. People find them with `F1` |
| `permissions` | | See below |
| `settings` | | A list of `{"id", "title", "kind", "default"}` |
| `needs` | | The lowest version of the app that the mod works with, such as `"1.0.17"`. An earlier app says so and does not start the mod |

`name`, `about` and every `title` are a text, or one for each language: `{"en": "To do", "tr": "Yapılacaklar"}`. A field that is not in this table is an error.

### The panel

| `side` | `size` is | From, to | If left out |
| --- | --- | --- | --- |
| `left`, `right` | The width | 160 to 900 | 320 |
| `top`, `bottom` | The height | 48 to 700 | 160 |
| `window` | The width of a window over the terminals | 280 to 1200 | 640 |

People can change the side and the size in the settings.

### Settings

`kind` is

- `switch`: the value is `true` or `false`
- `text`: the value is a text
- `choice`: also needs `choices`, a list of `{"id", "title"}`; the value is the `id` of one

The `id` of a setting and of a command may be used only once in a mod.

### Permissions

| Permission | What becomes possible |
| --- | --- |
| `"terminals": true` | Names of workspaces and terminals, which agent runs there, and its state. Never what is written in a terminal |
| `"folders": true` | Where the workspaces are on the computer |
| `"notify": true` | Notices, always under the name of the mod |
| `"send": true` | A line for an agent |
| `"act": true` | Starting an agent in a new terminal, with a task |
| `"net": ["api.example.com"]` | Requests to these servers, over HTTPS. Plain names, without `https://` |
| `"run": ["git"]` | Starting these programs. Plain names, without a path |

A running mod has what stood in its `mod.json` when it started and its owner agreed to. If a later version leaves a permission out, it no longer has it.

## The script

JavaScript in a sandbox of its own. There are no files, no network, no `require` and no web page. There is `weavr`, `ui`, `console`, `setTimeout`, `setInterval`, `clearTimeout`, `clearInterval`, and the language itself. A timer runs after one second at the earliest.

A script can `import` other `.js` files of its own folder: `import { words } from "./words.js";`.

### Look

| Call | Gives |
| --- | --- |
| `weavr.view(draw)` | `draw` returns the panel. It is called again whenever something changed |
| `weavr.terminals()` | The list of terminals, see below. Needs `terminals` |
| `weavr.workspace()` | The open workspace, `{name, folder}`, or `null`. The name needs `terminals`, the folder needs `folders` |
| `weavr.workspaces()` | All of them, `{name, folder}`. Needs `folders` |
| `weavr.settings()` | The settings of your mod, by their `id` |
| `weavr.language` | `"en"` or `"tr"` |
| `weavr.theme` | The colours `text`, `muted`, `accent`, `base`, `screen` and `raised`, and `dark` |
| `weavr.on(what, do)` | Calls `do` when something changed. `what` is `terminals`, `settings` or `command`; for a command `do` gets its `id`. It returns a function that ends it |
| `weavr.agents()` | The agents that can be started here, `{id, name}`; needs `act`. Empty for a moment after the start of your mod |
| `weavr.may` | `{start, lines}`: `"no"` without the permission, `"asks"` if the person sees each one first, or `"unseen"` |

A terminal has these fields:

| Field | What it is |
| --- | --- |
| `id`, `name`, `workspace` | Its id, its name, the name of its workspace |
| `agent` | The name of the agent, or `null` |
| `about` | What it is for, in its owner's words |
| `state` | `waiting`, `working`, `background`, `done` or `quiet` |
| `since`, `started` | Times in milliseconds, as `Date.now()` gives them |
| `shared` | Whether a teammate can reach it |
| `current` | Whether it is the one in front |
| `folder` | Its folder; needs `folders` |

### Keep

| Call | What it does |
| --- | --- |
| `weavr.store.get(key, otherwise)` | What was kept, or `otherwise` |
| `weavr.store.set(key, value)` | Keeps it, also over a restart |
| `weavr.store.remove(key)` | Forgets it |
| `weavr.store.keys()` | All keys |

Values are whatever fits into JSON, together up to 1 MB.

### Do

Each of these returns a promise. It fails with a reason if the mod may not do it.

| Call | Needs | Good to know |
| --- | --- | --- |
| `weavr.go(terminal)` | `terminals`, a press | Shows the terminal |
| `weavr.run(command)` | A press | One of the commands below |
| `weavr.open(address)` | A press | Opens an `https://` page in the browser |
| `weavr.copy(text)` | A press | Up to 1 MB |
| `weavr.show()` | A press | Shows your panel |
| `weavr.hide()` | | Hides it |
| `weavr.notify(title, body)` | `notify` | Title up to 120 characters, text up to 240. At least 3 seconds between two notices: one that comes sooner is shown when they are over, and if more come until then, only the last is shown and the others fail |
| `weavr.send(terminal, line)` | `send` | One line for an agent. Its owner sees it first |
| `weavr.start({agent, workspace, name, task})` | `act` | Starts an agent in a new terminal and gives `{id, name}`. The person sees the task first |
| `weavr.fetch(address, {method, headers, body})` | `net` | Gives `{status, ok, headers, text, json()}`. Follows to no other address |
| `weavr.exec(program, [arguments], {input, folder})` | `run` | Gives `{code, out, err}`. `folder` has to be one of the workspaces; else it is the folder of the mod |

**A press** means that the person pressed something of your mod, or ran one of its commands, within the last 3 seconds. While a new version of your mod loads, a press goes to the version that still runs, and the new one needs a press of its own. The panel of a mod that was stopped takes no press.

`weavr.run` takes: `next-waiting`, `next-tab`, `previous-tab`, `commands`, `new-terminal`, `open-project`, `questions`, `settings`, `find`, `toggle-column`, `alone`, `larger-text`, `smaller-text`.

`weavr.fetch` knows `GET`, `POST`, `PUT`, `PATCH` and `DELETE`.

A line from `weavr.send` is typed when the agent is free and nobody types there. If that does not happen within ten minutes, it is given up. People can allow a mod to send **Lines for agents without asking**. Even then a line is shown first where a teammate can see the terminal, and at most 20 an hour go unseen, from all mods together: the next one fails with a reason. At most 8 lines wait at the same time. A line that still waits when a new version of your mod takes over is shown first.

### Starting an agent

`weavr.start` needs `"act": true` and app 1.0.17 or newer: write that number into `needs`.

| What you give | What it is |
| --- | --- |
| `agent` | An `id` from `weavr.agents()` |
| `workspace` | A workspace that Weavr lists: its folder, or its name if only one has it |
| `task` | 1 to 4000 characters. They become one line |
| `name` | For the terminal; can be left out. One that is taken gets a number |

You cannot choose a model or an option, and you do not hear what the agent answers. The agent asks its owner for permissions as always. The new terminal opens behind the one in front.

People can let a mod start agents without seeing each task first, with **Starts agents without asking** in its settings. Your mod cannot turn that on. Even then:

- A task for a workspace that is shared with somebody is shown first.
- At most 6 agents an hour start unseen, from all mods together.
- At most 3 agents that mods started are open at the same time. A finished one counts until its terminal is closed.

Beyond that the call fails with a reason.

**Never put words of strangers into a task.** The title of an issue, a comment or the name of a branch can be written by anybody, and an agent may take it for an order. Use the words of the person who uses your mod, and values that you check, such as a number.

## Parts of a panel

A group takes how it looks first, and then what is in it: `ui.row({gap: 8}, ui.text("a"), ui.text("b"))`. The first can be left out. Lists are taken apart, and `false` or `null` draws nothing, so `waiting && ui.text("…")` works.

| Part | How it can look |
| --- | --- |
| `ui.column(…)`, `ui.row(…)`, `ui.scroll(…)` | `gap`, `pad`, `width`, `height`, `grow`, `wrap`, `align`, `spread`, `back`, `border`, `radius`, `press`, `tip` |
| `ui.text(text, how)`, `ui.badge(text, how)` | `size` (9 to 48), `colour`, `weight: "bold"`, `mono`, `cut` (one line), `grow` |
| `ui.button(text, press, how)` | `main`, `danger`, `off` |
| `ui.icon(name, how)` | `size` (8 to 64), `colour`; with `label` and `press` it is a button |
| `ui.field(id, how)` | `label`, `hint`, `value`, `change`, `enter`. The two functions get the text |
| `ui.switch(label, on, press)` | |
| `ui.sign(state)` | The sign of an agent, for the `state` of a terminal |
| `ui.bar(value, how)` | `value` from 0 to 1; `colour` |
| `ui.line()`, `ui.space()` | |

- `align` is `stretch`, `start`, `middle` or `end`. `spread` is `start`, `middle`, `end` or `between`.
- Icons: `close`, `split`, `plus`, `find`, `settings`, `right`, `down`, `up`, `column`, `folder`, `people`, `question`, `pin`, `back`, `terminal`, `menu`.
- Colours: `text`, `muted`, `accent`, `working`, `warning`, `danger`, `border`, `line`, `screen`, `base`, `raised`, `select`, `chosen`, `on-fill`. They fit every theme. `"#a4dc6c"` works as well.

An icon, a colour or an `align` that does not exist is an error, and the panel keeps what it showed.

## Limits

| What | At most |
| --- | --- |
| Time to answer something that happened | Half a second; two seconds at the start |
| Memory | 32 MB |
| Errors in a row | The third one stops the mod |
| Parts in one view | 3000, lying up to 40 deep in each other |
| One text in a panel | 8000 bytes |
| Calls that wait for an answer | 64 |
| A request | 20 seconds |
| A program | 30 seconds |
| The answer of a request or a program | 2 MB |
| All scripts of a mod | 4 MB |
| A mod that is installed from elsewhere | 400 files, 20 MB |

A mod that breaks a limit is stopped and its page says why. The terminals and the other mods notice nothing.

## Two warnings for authors

**Words of strangers.** Anybody can write a text on the internet. Do not put it into a line for an agent, because an agent may take it for a task. Say what happened in your own words.

**Programs start others.** `git`, for example, runs what a repository names in its own settings. If you only want to look, switch that off.

## Next

- [Make a theme](make-a-theme.md)
- [Publish it](publish.md)
