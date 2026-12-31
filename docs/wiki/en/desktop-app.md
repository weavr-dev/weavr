---
title: The desktop app
summary: A tour of the app, with the list on the left, tabs and panes, messages, and what goes on when you close it.
order: 5
group: Use
---

# The desktop app

The app is for Windows 10 and 11, where it is an early version, and for macOS as a preview. It shows the same workspaces and terminals as the `weavr` command. [Install Weavr](install.md) says how to get it, and [your first ten minutes](first-steps.md) how to begin.

The pictures here are from Windows. On a Mac the shortcuts are the same, and the usual ones with `Cmd` work too: see [keyboard and mouse](keyboard-and-mouse.md).

There is no app for Linux yet. There Weavr runs in the terminal: see [the terminal interface](terminal-interface.md).

![The whole window with its parts numbered](../pictures/parts-of-the-window-en.png)

## The parts of the window

1. **The list of terminals** has every workspace with its agents, and pinned terminals at the top. A sign and a word say what each agent does and how long ago it finished.
2. **Tabs** stand above the panes. `Ctrl+1` to `Ctrl+9` go to them.
3. **Panes** show the terminals. The head of a pane has the name of the terminal and a menu.
4. **Search or run a command** opens the command list, as `F1` does.
5. **Team shares** has what teammates share with you.

### What the list shows

At first the list has only agents. Shells and other programs are in the tabs; those you pinned and those without a tab are listed too. Turn off **Only agents in the list** in the [settings](settings.md) to see every terminal there.

**Only titles in the list** leaves one line for each terminal: its sign, its picture and its name. Point at it to see the rest.

When an agent runs more than three commands, monitors or sub-agents at once, they share one row that says how many of each there are. Press it to see them one by one, and again to close it. The number is in the settings.

### More room for the terminals

`Ctrl+Shift+B` or the button at the top of the list of terminals makes the list small. A strip stays, with a sign for every terminal, so you still see who waits for you. Point at it, and the whole list opens over the terminals; none of them changes its size. The pin at its top, **Keep it open**, gives it its own room again.

In the [settings](settings.md) you choose whether the strip shows icons or names, or whether nothing stays.

### Put the parts of the window where you want them

What stands beside your terminals can stand at another side. Your terminals and their tabs stay as they are.

| Part | Where it can stand |
| --- | --- |
| The list of terminals | Left or right |
| The panel of a [mod](mods-and-themes.md) | Left, right or at the bottom |
| The [team messages](team-messages.md) | Left or right, or over the terminals, as at first |

**With the mouse:** drag the part near a side of the window. Take the list by the sign and the name at its top, the messages by their title, a panel by its name. A small part is taken by what is left of it. The place it will take is painted, and words beside the pointer say what will happen. Let it go somewhere else, or press `Esc` before you let go, and nothing changes. The programs get their new size only when you let go.

A panel at the bottom shows no name. Drag it by its button with the three dots, or by the empty place below its buttons.

**With its menu:** press the three dots at the top of the part, or right click there or on what is left of a small one.

| Choose this | What happens |
| --- | --- |
| **Move…** | The arrows choose the side, `Enter` puts it there, `Esc` leaves it where it was |
| **Put it at the left**, **Put it at the right** | It goes to that side at once |
| **Put it at the bottom** | The same, for the panel of a mod |
| **Put them over the terminals** | The messages open over the terminals again |
| **Make it small** | A strip of signs stays of the list, two letters of a panel, a sign with the number of new ones of the messages |
| **Keep it open** | A small part gets its own room again |
| **Hide it** | The panel or the messages go. A panel comes back from **Mods** in the list, the messages with `Ctrl+Shift+M`, both where they were |
| **Put the sides back as usual** | See below |

Point at a small part, or press it, and it opens over the terminals. Where the window has no room for a part, the part is small by itself until there is room again.

**Without the mouse:** the command list has the same. Type the name of the part, such as "team messages".

**Moved by mistake?** A short message says where the part went, with **Undo** for about 8 seconds. After that, **Undo the last move or closing** in the command list still puts it back, until you change something at the sides again.

**Put the sides back as usual** is in each of these menus and in the command list. The list stands at the left again, open unless your theme makes it small, the messages open over the terminals, and each panel stands where your theme or its mod wants it, also one that you had hidden. This too can be undone.

## The command list

`F1` or `Ctrl+Shift+P`. Type a part of a name: a command, a terminal, a workspace, a tab. Enter goes there or does it. The key of a command stands beside it.

You need not know the exact word. "zoom" finds showing a pane alone, "kill" finds ending a program.

## Work with terminals

**Open one:** the **+** to the left of the tabs, or `Ctrl+Shift+N`. Choose a shell or an agent, and where it opens.

A right click on a terminal, in the list or in its pane, opens the menu with everything you can do with it: rename it, say what it is for, pin it, share it or end the sharing, find text, put it in the background, close it.

**Move:** drag a pane by its head beside another one, or into the row of tabs. `Ctrl+Shift+Y` does it with the arrows. [Workspaces, tabs and panes](workspaces-tabs-panes.md) says where a pane or a tab can go.

**Find:** `Ctrl+Shift+F` looks in what the terminal wrote, also in what went by.

**Go back:** turn the wheel, or drag the bar at the right edge of the terminal. The bar is there once something went by. A program that fills the whole screen leaves nothing to go back to, so it has no bar.

While you are further up, a button at the bottom right of the terminal says how far, such as "99 lines up". Press it and you are at the newest line again, and what comes next stays in sight.

**Earlier prompts:** with Claude Code, Codex and Antigravity, your last prompts have small marks on that bar, up to 20 of them. Point at a mark to read how the prompt begins, and click to go there. **Earlier prompts…** in the menu of the terminal lists the same ones. There are no marks with OpenCode, nor while an agent fills the whole screen. In Weavr Claude Code does so only if you turn off **Conversation history bar** in the [settings](settings.md), or type `/tui fullscreen`; the head of that terminal then says **History bar off**.

**Pinned lines:** to find a line again, pin it. Point at it and take **Pin this line** from the menu of the terminal, or select in it and press `Ctrl+Shift+H`. It gets a round mark on the bar. The same again takes the pin away. **Pinned lines…** in the menu lists them. They are there with any program, also without an agent, and go when you close the pane or the app. If the words of a line are gone, its mark goes, too.

**At the left of the text** a pin stands beside each pinned line and a speech bubble beside each of your prompts. Click one to pin or unpin its line. When you go to a line, it lights up once, so you see which one it is.

**Select and copy:** drag over the text, then `Ctrl+C`. If the program uses the mouse itself, hold `Shift` while you drag.

**A new line in a message to an agent:** `Shift+Enter`.

[Keyboard and mouse](keyboard-and-mouse.md) has all keys.

## What it tells you

- Short messages inside the window, for terminals that you do not see at that moment. A click goes there.
- Windows notifications, only while the window is not in front. They name the terminal or the person, never the content.
- The icon of Weavr in the taskbar of Windows. While the window is not in front, a strip that moves says that an agent works, and a full yellow one that an agent waits for you. A number says how many agents have finished whose terminals you have not looked at yet; more than nine are `9+`. On a Mac the icon in the Dock has only the number.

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
