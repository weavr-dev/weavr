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

People can change the side and the size in the settings. A panel at the top or bottom that is lower than 80 is a line: it shows no buttons, and a right click on it has them.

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
| `"logins": true` | Which login Weavr uses and which ones `gh` has, and `gh` for each of them. For `gh` also `"run": ["gh"]`. From app 1.0.40 on |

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
| `weavr.on(what, do)` | Calls `do` when something changed. `what` is `terminals`, `settings`, `login` or `command`; for a command `do` gets its `id`, for `login` the new one. It returns a function that ends it |
| `weavr.agents()` | The agents that can be started here, `{id, name}`; needs `act`. Empty for a moment after the start of your mod |
| `weavr.login()` | The login of the account that Weavr uses, or `null` without one. Needs `logins` |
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
| `weavr.exec(program, [arguments], {input, folder, as})` | `run` | Gives `{code, out, err}`. `folder` has to be one of the workspaces; else it is the folder of the mod. `as` is for `gh`, see below |
| `weavr.logins()` | `logins`, `run` with `gh` | Gives `{logins, active}`: the logins that `gh` has at github.com, and the one it uses by itself. It asks GitHub, so ask seldom |

**A press** means that the person pressed something of your mod, or ran one of its commands, within the last 3 seconds. While a new version of your mod loads, a press goes to the version that still runs, and the new one needs a press of its own. The panel of a mod that was stopped takes no press.

`weavr.run` takes: `next-waiting`, `next-tab`, `previous-tab`, `commands`, `new-terminal`, `open-project`, `questions`, `settings`, `find`, `toggle-column`, `alone`, `larger-text`, `smaller-text`.

`weavr.fetch` knows `GET`, `POST`, `PUT`, `PATCH` and `DELETE`.

A line from `weavr.send` is typed when the agent is free and nobody types there. If that does not happen within ten minutes, it is given up. People can allow a mod to send **Lines for agents without asking**. Even then a line is shown first where a teammate can see the terminal, and at most 20 an hour go unseen, from all mods together: the next one fails with a reason. At most 8 lines wait at the same time. A line that still waits when a new version of your mod takes over is shown first.

### `gh` for a certain login

`gh` can have several logins. `weavr.exec("gh", ["api", "user"], {as: "deniz"})` starts it for one of them, written as in `weavr.logins()`. The active one stays as it is for other programs. Say in your panel whose work it shows. Logging in and out and changing the settings of `gh` are refused: they belong to its owner.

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
| `ui.column(…)`, `ui.row(…)`, `ui.scroll(…)` | `gap`, `pad`, `width`, `height`, `grow`, `wrap`, `align`, `spread`, `back`, `border`, `radius`, `press`, `tip`, `menu`; a column also `order` |
| `ui.text(text, how)`, `ui.badge(text, how)` | `size` (9 to 48), `colour`, `weight: "bold"`, `mono`, `cut` (one line), `grow` |
| `ui.button(text, press, how)` | `main`, `danger`, `off` |
| `ui.icon(name, how)` | `size` (8 to 64), `colour`; with `label` and `press` it is a button. With `label` alone it stands beside the pointer, and a screen reader says it |
| `ui.field(id, how)` | `label`, `hint`, `value`, `change`, `enter`. The two functions get the text. `wrap: true` shows a long text in up to eight rows, from app 1.0.52 on; it stays one line, and a line break that is pasted becomes a space |
| `ui.choice(id, how)` | One of a list: `label`, `value`, `choices`, `change`. With `many` several of them. See below |
| `ui.switch(label, on, press)` | |
| `ui.sign(state)` | The sign of an agent, for the `state` of a terminal |
| `ui.bar(value, how)` | `value` from 0 to 1; `colour` |
| `ui.ring([{value, label, colour}], how)` | A ring that is cut by its values. `size` (40 to 200); `text`, a few signs in its middle |
| `ui.bars([{value, label, colour}], how)` | Bars beside each other. `height` (16 to 200), which the highest value has |
| `ui.line()`, `ui.space()` | |

- `align` is `stretch`, `start`, `middle` or `end`. `spread` is `start`, `middle`, `end` or `between`.
- Icons: `close`, `split`, `plus`, `find`, `settings`, `right`, `down`, `up`, `column`, `folder`, `people`, `question`, `pin`, `back`, `terminal`, `menu`, `pull-request`, `draft`, `merged`, `branch`, `check`, `cross`, `clock`, `comment`, `tag`, `bolt`, `filter`, `play`, `pause`, `bell`, `bin`.
- Colours: `text`, `muted`, `accent`, `working`, `warning`, `danger`, `border`, `line`, `screen`, `base`, `raised`, `select`, `chosen`, `on-fill`. They fit every theme. `"#a4dc6c"` works as well.

A colour or an `align` that does not exist is an error, and the panel keeps what it showed. A part or an icon that this Weavr does not know draws nothing, and the page of the mod names it once: look there if something is missing. If your mod is of no use without a new part, say so with `needs`.

### A list to choose from

`choices` is a list of `{id, title}`, and `value` the `id` of the chosen one. `change` gets the new `id`. Without a chosen one the `label` is shown. In a list of more than ten people can type to find.

From app 1.0.51 on a row can say more:

| Field | What it does |
| --- | --- |
| `group` | Rows with the same one stand together below its name. Rows without one stand first |
| `about` | A second, muted text |
| `state` | The sign of an agent, as `ui.sign` |
| `colour` | A dot before the title |

With `many`, also from 1.0.51 on, people tick several, and the list stays open meanwhile:

```js
ui.choice("labels", {
  many: true,
  label: "Labels",
  value: chosen,
  choices: [
    { id: "bug", title: "bug", colour: "#d73a4a" },
    { id: "docs", title: "documentation", colour: "accent" },
  ],
  change: (ids) => { chosen = ids; },
});
```

`value` is a list of ids, and `change` gets the whole new list, in the order of `choices`. An `id` in `value` that is not among the `choices` is lost with the next tick. Set the new value in `change` itself, not after something you wait for. An older app lets people choose a single one and gives `change` its `id` instead of a list, so write `"needs": "1.0.51"`.

### Another order

With `order` on a column, from app 1.0.51 on, each thing in it gets a handle. People drag it to another place, or go to the handle and press `Alt+Up` or `Alt+Down`:

```js
ui.column(
  { gap: 6, order: (from, to) => { steps.splice(to, 0, ...steps.splice(from, 1)); } },
  steps.map((step) => ui.text(step)),
);
```

`from` and `to` count what is drawn in the column, from 0. Give the things that can be moved a column of their own. One thing alone has no handle. Do not begin a thing with a text that changes by itself: what somebody is dragging is then let go. An older app shows no handles, so keep another way there or say `needs`.

### A menu

`menu` on a group, from app 1.0.40 on, is what a right click on it offers, or the menu key while the keyboard is on it:

```js
ui.row(
  {
    press: () => weavr.go(terminal),
    menu: [
      { title: "Copy the name", press: () => weavr.copy(terminal.name) },
      { title: "Forget it", press: () => forget(terminal), danger: true },
    ],
  },
  ui.text(terminal.name),
);
```

A row that is `off` is seen and does nothing. Not everybody finds such a menu, so have each of its rows in the panel as well.

## Limits

| What | At most |
| --- | --- |
| Time to answer something that happened | Half a second; two seconds at the start |
| Memory | 32 MB |
| Errors in a row | The third one stops the mod |
| Parts in one view | 3000, lying up to 40 deep in each other |
| One text in a panel | 8000 bytes |
| Choices in a list; rows in a menu | 200; 20 |
| Parts of a ring; bars beside each other | 12; 60 |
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
