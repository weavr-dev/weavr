---
title: Make a theme
summary: One file that changes the colours, the font and the arrangement of the whole window.
order: 21
group: Make it yours
---

# Make a theme

A theme is a folder with one file, `design.json`. It is data only: nothing in it runs. In files a theme is called a design.

## 1. The file

In the app open **Settings** → **Mods and themes** → **Installed** → **Open the folder**. That is the folder `mods`. Beside it is the folder `designs`; make it if it is not there. In it make a folder `evening-shop` with the file `design.json`:

```json
{
  "format": 1,
  "id": "evening-shop",
  "name": {"en": "Evening shop", "tr": "Akşam dükkânı"},
  "about": {"en": "Warm and dark, with some room between the panes.", "tr": "Sıcak ve koyu, paneller arasında biraz boşluk."},
  "version": "1.0.0",
  "author": "deniz",
  "look": "dark",
  "colours": {
    "dark": {
      "screen": "#14100c",
      "base": "#1a1510",
      "raised": "#211a13",
      "select": "#2e2519",
      "chosen": "#382d1f",
      "tab": "#17120d",
      "line": "#33291c",
      "border": "#8a7452",
      "text": "#f3e9da",
      "muted": "#bda988",
      "accent": "#f0b060",
      "on-fill": "#1a1006"
    }
  },
  "panes": {"gap": 6, "radius": 8}
}
```

The `id` has to be the name of the folder.

Now press **Use** at the theme on the settings page. Change a colour in the file and save, and the window follows.

![The window with the theme of this page: warm brown with orange](../pictures/evening-shop-en.png)

## 2. The fields

Only `format`, `id` and `name` have to be there. What you leave out stays as it is in Weavr.

| Field | What it is |
| --- | --- |
| `format` | `1` |
| `id`, `name`, `about`, `version`, `author` | As in [mod.json](mod-reference.md) |
| `look` | `dark` or `light`. Left out, it follows Windows |
| `colours` | One group for `dark`, one for `light` |
| `font` | The font of the terminals, if it is installed |
| `column` | The list of terminals: `width`, and `shown`: `true` is open, `false` is small |
| `panes` | `gap` between panes, up to 32; `radius` of their corners, up to 24 |
| `panels` | Which mods stand where: a list of `{"mod", "side", "size"}` |

## 3. The colours

Written as `#rrggbb`.

| Name | Where |
| --- | --- |
| `screen` | Behind the text of the terminals |
| `base`, `raised` | Behind the window; behind what lies on it |
| `select`, `chosen` | What the mouse is on; what is chosen |
| `tab`, `line`, `border` | Tabs, thin lines, edges |
| `text`, `muted` | Text; text that matters less |
| `accent`, `on-fill` | Buttons and what stands out; text on such a button |
| `working`, `warning`, `danger` | An agent works, needs you, failed |
| `ansi` | A list of the sixteen colours that programs in a terminal use |

**Weavr does not use a colour that makes text hard to read.** The settings page names it under the theme, and the usual colour stands in for it. The signs that protect somebody, such as the one for a shared terminal, cannot be hidden.

If your theme has colours only for `dark`, set `look` to `dark` as well.

## 4. With mods

A theme can say where mods stand:

```json
"panels": [{"mod": "agent-board", "side": "right", "size": 300}]
```

This does not turn a mod on; its owner does that. If the mod is not there, Weavr says so and shows what the gallery has with that `id`. You can also put mods into a folder `mods` of your theme. They come with it and stay off until somebody turns them on.

## Look at others

Weavr's own themes are examples: [Harbour, Paper and Control room](https://github.com/weavr-dev/weavr-app/tree/main/gallery/designs).

## Next

- [Publish it](publish.md)
