---
title: Workspaces, tabs and panes
summary: How Weavr orders your terminals, how to arrange them, and what happens when you close one.
order: 6
group: Use
---

# Workspaces, tabs and panes

| Word | What it is |
| --- | --- |
| **Workspace** | A project folder with its tabs |
| **Tab** | Panes that you use together for one job |
| **Pane** | The part of the window that shows one terminal |
| **Terminal** | A running program, such as a shell or an agent. It goes on when no pane shows it |

The keys below are those of the desktop app and of the terminal interface. [Keyboard and mouse](keyboard-and-mouse.md) has them all.

## Workspaces

Open a folder as a workspace:

- in the app: **Open a workspace…** below the list on the left, or `Ctrl+Shift+O`
- in the terminal interface: `Ctrl+B`, then `N`
- from a shell:

  ```sh
  weavr workspace open shop
  ```

The left column lists your workspaces and the terminals in each. The order never changes by itself, so you can learn where things are. Drag a workspace or a tab to another place if you want it there.

A right click on a workspace offers **Take it off the list** in the app. Weavr then forgets its tabs. The folder and what is in it stay.

![The left column with two workspaces, a pinned terminal and an agent with background work below it](../pictures/left-column-en.png)

### Pin a terminal

In the app you can keep a terminal at the top of the list, whatever its workspace: right click, **Pin to the top**.

### Say what a terminal is for

One line helps you, your agents and teammates to know whom to ask. In the app right click the terminal and choose **Say what it is for…**. At most 160 characters.

As a command, in a terminal outside Weavr:

```sh
weavr session describe api "The server of the shop, with its database"
```

## Tabs and panes

| To do this | App | Terminal interface: `Ctrl+B`, then |
| --- | --- | --- |
| New terminal, choose which | `Ctrl+Shift+N` | `C` |
| New tab with a shell | `Ctrl+Shift+T` | `c` |
| Split side by side | `Ctrl+Shift+D` | `%` |
| Split top and bottom | `Ctrl+Shift+E` | `"` |
| Show one pane alone, and back | `Ctrl+Shift+Z` | `z` |
| Go to another pane | `Ctrl+Alt+` arrow | arrow |
| Go to a tab by its number | `Ctrl+1` to `Ctrl+9` | `1` to `9` |

Drag the border between two panes to change their size.

### Pin a tab

In the terminal interface a tab that you always need can be pinned: right click on it, **Pin the tab**, or `Ctrl+B` and a capital `P`. The same key, or **Unpin the tab** in its menu, takes the pin away.

- Pinned tabs stand before all others and have a sign before their name.
- A pinned tab is not closed: not by a key or a click, not by putting it in the background, not together with other ended tabs, and not because a helper in it finished. If you try, Weavr says that it is pinned.
- If it has several panes, you can close them down to the last one.
- Its program can end, or you end it. The tab stays and shows that. Once no terminal is left in it, it goes when the workspace is opened again.
- Drag another tab between two pinned ones and it is pinned too. Drag a pinned one past a tab that is not pinned, and it no longer is.

## What the signs mean

The terminal interface uses these signs; the app shows the same with its own icons and words.

| Sign | Meaning |
| --- | --- |
| `!` | Needs you |
| `✓` | Finished |
| `✗` | Ended with an error or a no |
| `–` | Ended |
| `…` | Working |
| `&` | Background work |
| `·` | Nothing new |
| `●` | A teammate can reach it |
| `▲` or `^` | A pinned tab, in the terminal interface |

## Close, background, end

These are three different things.

- **Close the pane** (`Ctrl+Shift+W`, or `Ctrl+B` and `x`). A shell or an agent that does nothing ends. If something still goes on, Weavr asks: end it, or keep it running in the background.
- **Put in the background** (in the menu of the pane, or `Ctrl+B` and a capital `B`). The pane goes, the program goes on. You find it again in the left column.
- **End the program** (`Ctrl+Shift+X`, or `Ctrl+B` and `X`). The program stops.

Closed by mistake? Use **Undo closing** at once: `Ctrl+B` and `u`, or the short message that appears. In the app you have about 8 seconds.

In the app you can choose **Always ask** for closing: **Settings** → **Terminals**. In the terminal interface: **Settings** → **Terminals** → **Always ask before closing**.

## When a program has ended

Its pane stays and shows the last screen, how it ended, and **Start again**. For Claude Code there is also **Continue**, which goes on with the same conversation. The last screen is kept only while the local service runs.

## Helper terminals

An agent can start other terminals, for example a second agent. Such a helper stands below the terminal that started it. It leaves the list by itself about 30 seconds after it ended without an error.

## Next

- [Agents](coding-agents.md)
- [Settings](settings.md)
