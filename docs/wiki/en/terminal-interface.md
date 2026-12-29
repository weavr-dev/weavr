---
title: The terminal interface
summary: Weavr inside the terminal you already use. How to open it, move in it and leave it running, also over SSH.
order: 11
group: In the terminal
---

# The terminal interface

Type `weavr` in a project folder and Weavr opens inside your terminal. It works on Windows, Linux and macOS.

```sh
cd shop
weavr
```

![The terminal interface: workspaces on the left, tabs at the top, two panes, the status row at the bottom](../pictures/terminal-interface-en.png)

## Move in it

- **With the mouse:** click a pane, a tab or a name on the left. `[≡]` opens the menu of a pane, `[x]` closes it.
- **With the list of commands:** `F1`, then type a word.
- **With keys:** press `Ctrl+B`, let go, then press one key. `?` shows all of them. The [table of keys](keyboard-and-mouse.md) has them too.

Everything else that you type goes to the program in the pane.

## Leave it, and come back

`Ctrl+B`, then `d`. Everything keeps running. Type `weavr` again to come back.

This also helps on a server: open an SSH connection, start `weavr` there, and let the connection break. The programs go on, and `weavr` shows them again after the next login.

## Show only one terminal

```sh
weavr session attach api
```

This shows one terminal in the whole window. `Ctrl+B`, then `d` leaves it running.

## Weavr inside Weavr

`weavr` does not open a second time in one of its own panes. Open another workspace from the list on the left instead. If a program inside needs `Ctrl+B` itself, press `Ctrl+B` twice: the second one goes to the program.

Some commands are refused inside a Weavr terminal, because an agent there could use them in your name: logging in, sharing, inviting, accepting a question, updating. Do them in the interface itself (`Ctrl+B`, then `S`, `t`, `q` or `s`), in the app, or in a terminal outside Weavr. [All commands](commands.md) marks them.

## Copy and paste

- Drag over text to copy it. A double click copies a word, a triple click a line.
- Hold `Shift` while you drag to select with your own terminal program.
- Paste as you always do. Weavr asks first if several lines would go into a shell.

## Colours

**Settings** → **Colours**. **Automatic** follows the background of your terminal. If the colours look wrong, see [troubleshooting](troubleshooting.md).

## What the terminal interface does not have

Messages in the team, mods and themes, and pinned terminals are only in the [desktop app](desktop-app.md).

## Next

- [Keyboard and mouse](keyboard-and-mouse.md)
- [All commands](commands.md)
