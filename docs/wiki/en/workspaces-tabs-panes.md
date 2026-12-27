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

### Move a pane or a tab

In the app you can put a terminal beside another one, or give it a tab of its own. Its program goes on meanwhile.

<!-- picture: A pane on its way: the place it will take is painted beside another pane -->

Drag a pane by its head, or a tab by its name. The place it will take is painted, and words beside the pointer say what will happen.

| Let it go here | What happens |
| --- | --- |
| Over a pane | It goes beside that pane: left, right, above or below, whichever side is nearest |
| At the outer edge, where a tab has several panes | It goes beside all of them |
| In the row of tabs, where the line is | A pane becomes a tab of its own, a tab goes to that place |

- To get into another tab, hold still over it for a moment. It comes to the front, and you go on to its panes.
- A tab takes all its panes along. The tab in front cannot go into its own panes: hold still over another tab first.
- `Esc` before you let go: everything stays where it was.
- Where a pane would become too small, you read **Not enough room here** and nothing changes. Nothing goes to another workspace, and nothing goes beside a pane that is shown alone.
- The programs get their new size only when you let go.

**Without the mouse:** `Ctrl+Shift+Y` takes the pane in hand, and so does **Move…** in the menu of a terminal. For a whole tab, use **Move…** in the menu of the tab. The arrows choose the place, `PageUp` and `PageDown` show another tab, `Enter` puts it there, `Esc` leaves it where it was.

The menu of a terminal also has the short ways, as far as they would change something: **Give it a tab of its own**, **Move to the left**, **Move to the right**, **Move up** and **Move down**.

**Moved by mistake?** A short message says where it went, with **Undo** for about 8 seconds. After that, **Undo the last move or closing** in the command list still puts it back, until a pane is opened, closed, moved or given another size, or you go to another workspace.

### Pin a tab

A tab that you always need can be pinned: right click on it, **Pin the tab**.

- In the app, **Unpin the tab** in the same menu takes the pin away. Both are also in the command list, and in the menu of a pane that is alone in its tab.
- In the terminal interface, `Ctrl+B` and a capital `P` does the same and takes the pin away again, as **Unpin the tab** in the menu does.

Pinned tabs stand before all others. In the terminal interface they have a sign before their name. In the app they are small, and a thin line stands behind the last one. A small tab shows the sign of its program, two letters of its name, what the program does, and an eye while teammates can reach it. Point at it to read the rest.

- A pinned tab is not closed: not by a key or a click, not by putting it in the background, not together with other ended tabs, and not because a helper in it finished. If you try, Weavr says that it is pinned. In the app that message has the button **Unpin**, and in the menu of the tab **Put in the background** and **Close the tab** cannot be chosen.
- If it has several panes, you can close them down to the last one.
- Its program can end, or you end it. The tab stays and shows that. Once no terminal is left in it, it goes when the workspace is opened again.
- Drag another tab between two pinned ones and it is pinned too. Drag a pinned one past a tab that is not pinned, and it no longer is. In the app you read **It will be pinned** or **It will be unpinned** beside the pointer, and **Undo** gives back the place and the pin.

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
