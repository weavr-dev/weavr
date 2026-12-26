---
title: The desktop app
summary: A tour of the Windows app, with the list on the left, tabs and panes, messages, and what goes on when you close it.
order: 9
group: Use
---

# The desktop app

The app is for Windows 10 and 11. It is an early version. It shows the same workspaces and terminals as the `weavr` command. [Install Weavr](install.md) says how to get it.

![The whole window with its parts numbered](../pictures/parts-of-the-window-en.png)

## The parts of the window

- **The list on the left** has every workspace with its terminals, and pinned terminals at the top. A sign and a word say what each agent does. What teammates share with you stands below.
- **Tabs** stand above the panes. `Ctrl+1` to `Ctrl+9` go to them.
- **Panes** show the terminals. The head of a pane has the name of the terminal and a menu.
- **Search or run a command** at the top left opens the command list, as `F1` does.

## The command list

`F1` or `Ctrl+Shift+P`. Type a part of a name: a command, a terminal, a workspace, a tab. Enter goes there or does it. The key of a command stands beside it.

You need not know the exact word. "zoom" finds showing a pane alone, "kill" finds ending a program.

## Work with terminals

A right click on a terminal, in the list or in its pane, opens the menu with everything you can do with it: rename it, say what it is for, pin it, share it, find text, put it in the background, close it.

**Find:** `Ctrl+Shift+F` looks in what the terminal wrote, also in what went by.

**Select and copy:** drag over the text, then `Ctrl+C`. If the program uses the mouse itself, hold `Shift` while you drag.

**A new line in a message to an agent:** `Shift+Enter`.

[Keyboard and mouse](keyboard-and-mouse.md) has all keys.

## What it tells you

- Short messages inside the window, for terminals that you do not see at that moment. A click goes there.
- Windows notifications, only while the window is not in front. They name the terminal or the person, never the content.

Choose which ones you want in **Settings** → **Notifications**.

## Working with a team

| To do this | Key | Page |
| --- | --- | --- |
| Share a terminal | `Ctrl+Shift+S` | [Sharing](sharing.md) |
| See and answer questions | `Ctrl+Shift+Q` | [Questions and answers](questions.md) |
| Write to teammates | `Ctrl+Shift+M` | [Messages in the team](team-messages.md) |

Messages in the team are only in the app.

## Mods and themes

Only the app has them: panels, commands and whole looks that other people published or that you wrote. See [mods and themes](mods-and-themes.md).

## Closing the window

Closing the window ends nothing. Your terminals belong to the local service and go on running. Open Weavr again and they are there.

To end programs, end them one by one, or stop the service. This ends all of them:

```sh
weavr daemon stop
```

## The app and the terminal interface together

Both show the same terminals, and you can have both open. The size of a terminal is one size for all who look at it, so it may change when you go from one to the other.

## Next

- [Settings](settings.md)
- [Mods and themes](mods-and-themes.md)
