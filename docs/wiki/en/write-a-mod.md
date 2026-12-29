---
title: Write your first mod
summary: Build a small mod step by step - a panel that shows which agents wait for you, and for how long.
order: 19
group: Make it yours
---

# Write your first mod

You build a mod with the name "Long wait". It shows which agents wait for you and for how long, takes you to them, and tells you when one waits too long.

You need the [desktop app](desktop-app.md) and a text editor. Nothing has to be installed or compiled. A little JavaScript helps.

![The finished mod at the right side of the window: "2 waiting", web 12 min, api 3 min](../pictures/long-wait-en.png)

## 1. Two files

In the app open **Settings** → **Mods and themes** → **Installed** → **Open the folder**. Make a folder `long-wait` there, and in it these two files.

`mod.json` says what the mod is:

```json
{
  "format": 1,
  "id": "long-wait",
  "name": "Long wait",
  "about": "Shows which agents wait for you, and for how long.",
  "version": "1.0.0",
  "author": "deniz",
  "panel": {"side": "right", "size": 260},
  "permissions": {"terminals": true}
}
```

The `id` has to be the name of the folder.

`main.js` draws the panel:

```js
weavr.view(() => {
  const list = weavr.terminals().filter((terminal) => terminal.state === "waiting");
  return ui.scroll(
    { pad: 12, gap: 8 },
    ui.text(list.length ? `${list.length} waiting` : "Nobody waits", { weight: "bold" }),
    list.map((terminal) => ui.button(terminal.name, () => weavr.go(terminal))),
  );
});
```

A moment later the mod is on the settings page. Press **Turn on** and agree. The panel is there. When an agent waits for you, a button with its name appears; press it and you are in its terminal.

What happened here:

- `weavr.view` takes a function that returns the panel. Weavr calls it again whenever something changed. You never have to say that the panel is old.
- `weavr.terminals()` needs the permission `terminals`. It gives names and states, never what is written in a terminal.
- `weavr.go` works only after somebody pressed something of your mod. A mod cannot take the window away from a person who is typing.

## 2. Change it while it runs

Change a word in `main.js` and save. The panel follows by itself.

Now make a mistake: delete a bracket and save. The panel keeps what it showed, and the page of the mod names the file and the line. `console.log("hello")` writes to the same page. It opens with **Settings** beside the name of the mod.

## 3. Show how long

Every terminal has `since`: the time since when it is in its state. Put these functions at the top of `main.js`:

```js
function waiting() {
  const list = weavr.terminals().filter((terminal) => terminal.state === "waiting");
  return list.sort((a, b) => (a.since ?? 0) - (b.since ?? 0));
}

function minutes(terminal) {
  return terminal.since ? Math.floor((Date.now() - terminal.since) / 60000) : 0;
}
```

And draw a row for each agent instead of a button:

```js
ui.row(
  { gap: 8, pad: 8, back: "raised", radius: 6, press: () => weavr.go(terminal) },
  ui.sign(terminal.state),
  ui.text(terminal.name, { grow: true, cut: true }),
  ui.text(`${minutes(terminal)} min`, { size: 12, colour: "muted" }),
)
```

Colours have names such as `raised` and `muted`, so your panel fits every theme.

## 4. A setting

After how many minutes is it too long? Let people choose. Add this to `mod.json`:

```json
"settings": [
  {
    "id": "limit",
    "title": "Tell me after",
    "kind": "choice",
    "default": "5",
    "choices": [
      {"id": "2", "title": "2 minutes"},
      {"id": "5", "title": "5 minutes"},
      {"id": "15", "title": "15 minutes"}
    ]
  }
]
```

Weavr draws the setting on the page of the mod. In the script you read it:

```js
const limit = () => Number(weavr.settings().limit);
```

Use it for the colour: `minutes(terminal) >= limit() ? "warning" : "muted"`.

## 5. A command

Add this to `mod.json`:

```json
"commands": [{"id": "longest", "title": "Go to who waits longest"}]
```

And this to `main.js`:

```js
weavr.on("command", (id) => {
  const [first] = waiting();
  if (id === "longest" && first) weavr.go(first);
});
```

People find the command with `F1`.

## 6. A notice

For this the mod needs a second permission:

```json
"permissions": {"terminals": true, "notify": true}
```

Save, and the mod stops: it now asks for more than you agreed to. Agree on its page. Your users see the same after such an update, so ask only for what you need.

```js
const told = new Set();

function look() {
  const late = waiting().find((terminal) => minutes(terminal) >= limit() && !told.has(`${terminal.id} ${terminal.since}`));
  if (!late) return;
  told.add(`${late.id} ${late.since}`);
  weavr.notify(late.name, `Waits for ${minutes(late)} minutes.`);
}

setInterval(look, 20000);
```

`told` remembers for whom there was a notice already, so nobody hears the same thing every 20 seconds. The timer also redraws the panel, so the minutes stay right.

## 7. Two languages

Every text in `mod.json` can be one for each language:

```json
"name": {"en": "Long wait", "tr": "Uzun bekleyen"}
```

In the script `weavr.language` is `"en"` or `"tr"`.

## The finished mod

`mod.json`:

```json
{
  "format": 1,
  "id": "long-wait",
  "name": {"en": "Long wait", "tr": "Uzun bekleyen"},
  "about": {
    "en": "Shows which agents wait for you, and for how long.",
    "tr": "Hangi ajanların seni beklediğini ve ne kadardır beklediğini gösterir."
  },
  "version": "1.0.0",
  "author": "deniz",
  "panel": {"side": "right", "size": 260},
  "commands": [
    {"id": "longest", "title": {"en": "Go to who waits longest", "tr": "En uzun bekleyene git"}}
  ],
  "permissions": {"terminals": true, "notify": true},
  "settings": [
    {
      "id": "limit",
      "title": {"en": "Tell me after", "tr": "Şu süreden sonra haber ver"},
      "kind": "choice",
      "default": "5",
      "choices": [
        {"id": "2", "title": {"en": "2 minutes", "tr": "2 dakika"}},
        {"id": "5", "title": {"en": "5 minutes", "tr": "5 dakika"}},
        {"id": "15", "title": {"en": "15 minutes", "tr": "15 dakika"}}
      ]
    }
  ]
}
```

`main.js`:

```js
const told = new Set();

function waiting() {
  const list = weavr.terminals().filter((terminal) => terminal.state === "waiting");
  return list.sort((a, b) => (a.since ?? 0) - (b.since ?? 0));
}

function minutes(terminal) {
  return terminal.since ? Math.floor((Date.now() - terminal.since) / 60000) : 0;
}

const limit = () => Number(weavr.settings().limit);

weavr.view(() => {
  const list = waiting();
  return ui.scroll(
    { pad: 12, gap: 8 },
    ui.text(list.length ? `${list.length} waiting` : "Nobody waits", { weight: "bold" }),
    list.map((terminal) =>
      ui.row(
        { gap: 8, pad: 8, back: "raised", radius: 6, press: () => weavr.go(terminal) },
        ui.sign(terminal.state),
        ui.text(terminal.name, { grow: true, cut: true }),
        ui.text(`${minutes(terminal)} min`, { size: 12, colour: minutes(terminal) >= limit() ? "warning" : "muted" }),
      ),
    ),
  );
});

weavr.on("command", (id) => {
  const [first] = waiting();
  if (id === "longest" && first) weavr.go(first);
});

function look() {
  const late = waiting().find((terminal) => minutes(terminal) >= limit() && !told.has(`${terminal.id} ${terminal.since}`));
  if (!late) return;
  told.add(`${late.id} ${late.since}`);
  weavr.notify(late.name, `Waits for ${minutes(late)} minutes.`);
}

setInterval(look, 20000);
```

## If it does not work

| What you see | Why |
| --- | --- |
| The mod is not on the page | The folder is not directly in the folder of mods |
| "There is an error in this mod" | Look at the file and line that stand there |
| "It cannot be read" | The reason stands behind it: there is no `mod.json`, it has a field that Weavr does not know, its `id` is not the name of the folder, or that name has other signs than small letters, digits and `-` |
| The panel is empty | No permission yet, or your function returned nothing |
| Nothing happens after a press | Look at the page of the mod: its errors stand there. `weavr.go` and others only work right after a press |

## Next

- [Reference for mods](mod-reference.md)
- [Publish it](publish.md)
