---
title: Keyboard and mouse
summary: Every key and every mouse action, for the desktop app and for the terminal interface.
order: 8
group: Use
---

# Keyboard and mouse

You need only one key: `F1` opens a list of all commands, in the app and in the terminal interface. Everything else is a shortcut.

If a program in the terminal needs `F1` itself, turn **F1 opens the command list** off in the [settings](settings.md).

## The desktop app

These keys work wherever the keyboard is. All other keys go to the program in the terminal. On a Mac the usual ones work as well: `Cmd+C`, `Cmd+V`, `Cmd+X`, `Cmd+A`, `Cmd+T` for a new tab, `Cmd+W` to close one, `Cmd+F` to find, `Cmd+,` for the settings, `Cmd++` and `Cmd+-` for the size of the text, and `Cmd+Q`.

### Commands with a key

| Key | What it does |
| --- | --- |
| `F1` or `Ctrl+Shift+P` | Command list |
| `Ctrl+Shift+G` | Next one that needs you |
| `Ctrl+Shift+N` | New terminal, choose which |
| `Ctrl+Shift+T` | New tab with a shell |
| `Ctrl+Shift+D` | Split side by side |
| `Ctrl+Shift+E` | Split top and bottom |
| `Ctrl+Shift+Z` | Show this pane alone, and back |
| `Ctrl+Shift+R` | Rename this terminal |
| `Ctrl+Shift+S` | Share this terminal |
| `Ctrl+Shift+Y` | Move the pane with the arrows |
| `Ctrl+Shift+W` | Close the pane |
| `Ctrl+Shift+X` | End the program |
| `Ctrl+Shift+O` | Open a workspace |
| `Ctrl+Tab` | Next tab |
| `Ctrl+Shift+Tab` | Previous tab |
| `Ctrl+1` to `Ctrl+9` | Go to the tab with this number |
| `Ctrl+Shift+PageUp` | Move the tab to the left |
| `Ctrl+Shift+PageDown` | Move the tab to the right |
| `Ctrl+Alt+Left`, `Ctrl+Alt+Right`, `Ctrl+Alt+Up`, `Ctrl+Alt+Down` | To the pane on that side |
| `Ctrl+Alt+Shift+Left` | Make the pane narrower |
| `Ctrl+Alt+Shift+Right` | Make the pane wider |
| `Ctrl+Alt+Shift+Up` | Make the pane lower |
| `Ctrl+Alt+Shift+Down` | Make the pane higher |
| `Ctrl+Shift+F` | Find in this terminal |
| `Ctrl+Shift+H` | Pin this line, or take its pin away |
| `Ctrl+Shift+C` | Copy the selection |
| `Ctrl+Shift+V` | Paste |
| `Ctrl+Shift+Q` | Questions |
| `Ctrl+Shift+M` | Team messages |
| `Ctrl+,` | Settings |
| `Ctrl++`, `Ctrl+=` | Larger text |
| `Ctrl+-` | Smaller text |
| `Ctrl+Shift+B` | Make the list of terminals small or open |
| `Ctrl+Shift+L` | Move the keyboard to the list of terminals |
| `Ctrl+Shift+K` | Cut off everyone, end live sharing, turn remote access off |

These have no key and stand in the command list: say what a terminal is for, pin it to the top of the list, put it in the background, pin or unpin the tab, give the pane a tab of its own or move it to one side, move the tab with the arrows, rename or close a tab, undo the last move or closing, move the list, a panel or the messages to another side, put the sides back as usual, close the tabs that ended, continue the agents that were open, move a workspace up or down, go to the earlier or the later prompt.

### In a terminal

| Key | What it does |
| --- | --- |
| `Ctrl+C` | Copies if text is selected; otherwise it interrupts the program |
| `Ctrl+V`, `Shift+Insert` | Paste |
| `Shift+Enter` | A new line in the message to an agent |
| `Shift+PageUp`, `Shift+PageDown` | Read what went by |
| Menu key | The menu of the terminal |
| `Tab`, then `Enter` | Below a program that ended: to its buttons, such as Start again |

If you paste text with a line break into a shell that would run each line at once, Weavr shows the first lines and asks. An agent, or a shell that takes a paste as a whole, gets the text without a question.

In Claude Code, up to 50 pasted lines stand in your message as if you had typed them. **Show pasted text open** in **Settings**, **Terminals** turns this off; then Claude Code folds them to one line. Longer text, or more than 5,000 characters, is folded in any case. Claude cannot tell open text from your own words, so read what came from somebody else before you send it.

### In the list of terminals

| Key | What it does |
| --- | --- |
| `Up`, `Down`, `Home`, `End` | Move |
| `Left`, `Right` | Fold and unfold |
| `Enter` | Go there |
| `Alt+Up`, `Alt+Down` | Move the workspace or the tab |
| Menu key or `Shift+F10` | Its menu |
| `Esc` | Back to the terminal |

### In the window for a new terminal

`Up` and `Down` or `1` to `9` choose the program, `Left` and `Right` choose where it opens, `Enter` starts it.

### While you move a pane or a tab with the keys

| Key | What it does |
| --- | --- |
| `Left`, `Right`, `Up`, `Down` | Choose the place, up into the row of tabs too |
| `PageUp`, `PageDown` | Show another tab |
| `Enter` | Puts it there |
| `Esc` | Leaves it where it was |

[Workspaces, tabs and panes](workspaces-tabs-panes.md) says where it can go.

The list of terminals, a panel or the team messages move in the same way after **Move…** in their menu. Then `Left`, `Right` and, for a panel, `Down` choose the side. [The desktop app](desktop-app.md) says more.

### Mouse

| Do this | What happens |
| --- | --- |
| Click | Goes to a pane, a tab or a terminal in the list |
| Right click | Opens the menu of a terminal, a tab, a workspace, or a part at a side of the window |
| Double click on a tab | Renames it |
| Middle click on a tab | Closes it |
| Double click on the head of a pane | Shows it alone, and back |
| Drag the head of a pane, or a tab | Moves it beside another pane or into the row of tabs; hold still over a tab to get into it |
| Drag a workspace, a tab or a pinned terminal in the list | Moves it up or down |
| Drag the border between panes, or the edge of the list, of a panel or of the messages | Changes the size; a double click on the edge of one of these sets it back |
| Drag the list by its sign and name, or a panel or the messages by their name | Puts it at another side of the window |
| Point at the list, a panel or the messages while they are small | Opens it over the terminals |
| Drag the bar at the right of a terminal | Reads what went by |
| Click on "99 lines up" at the bottom right of a terminal | Goes to the newest line |
| Click on a mark on that bar | Goes to that earlier prompt |
| Drag over text | Selects it |
| Double click, triple click | Selects a word, a line |
| `Ctrl+` click on a web address | Opens it |
| Wheel | Reads what went by |
| `Ctrl+` wheel | Larger or smaller text |
| Hold `Shift` | Selects, also when the program in the terminal uses the mouse itself |

## The terminal interface

Press `Ctrl+B`, let go, then press one of these. Capital letters need `Shift`. If you wait a moment after `Ctrl+B`, a sheet with all keys appears.

![The sheet with all keys that appears after Ctrl+B](../pictures/key-sheet-en.png)

### Terminals

| Key | What it does |
| --- | --- |
| `C` | New terminal, choose which |
| `c` | New tab with a shell |
| `r` | Rename the terminal |
| `f` | Find in this terminal |
| `x` | Close the pane |
| `u` | Undo closing |
| `B` | Put it in the background |
| `X` | End the program |

### Panes

| Key | What it does |
| --- | --- |
| `%` | Split side by side |
| `"` | Split top and bottom |
| `←` `→` `↑` `↓` | Go to the pane on that side |
| `Ctrl+←` `Ctrl+→` `Ctrl+↑` `Ctrl+↓` | Change the size |
| `z` | Show the pane alone, or all again |
| `m` | Menu of the pane |

### Tabs

| Key | What it does |
| --- | --- |
| `1` to `9` | Go to the tab with this number |
| `n`, `p` | Next tab, previous tab |
| `<`, `>` | Move the tab to the left, to the right |
| `P` | Pin the tab, or unpin it |
| `,` | Rename the tab |
| `&` | Close the tab |

### Go to

| Key | What it does |
| --- | --- |
| `g` | What needs you |
| `a` | Agents |
| `w` | Workspaces |
| `N` | New workspace |
| `{`, `}` | Move the workspace up, down |

### Team

| Key | What it does |
| --- | --- |
| `q` | The question waiting for you |
| `S` | Share this terminal |
| `t` | Team |

### Weavr

| Key | What it does |
| --- | --- |
| `Space` | All commands |
| `?` | Help with all keys |
| `s` | Settings |
| `b` | Hide or show the left column |
| `k` | Cut off everyone connected, end live sharing, turn remote access off |
| `d` | Leave Weavr; everything keeps running |
| `Ctrl+B` | Sends `Ctrl+B` to the program |
| `Esc` | Cancel |

### Mouse

| Do this | What happens |
| --- | --- |
| Click | Goes to a pane, a tab or a name on the left |
| Click on `[≡]`, `[x]` | Opens the menu of the pane, closes the pane |
| Right click | Opens a menu; with a selection it copies |
| Middle click on a tab | Closes it |
| Drag a border | Changes the size |
| Drag a tab or a workspace | Moves it |
| Drag in a pane | Copies the text |
| Double click, triple click | Copies a word, a line |
| `Ctrl+` click on a web address | Opens it |
| Wheel | Scrolls back, up to 10,000 lines |
| `Shift` and drag | Selects with your own terminal program |

If you paste several lines into a shell, Weavr asks first, because each line would run at once. An agent gets the text as a whole.

## Next

- [The desktop app](desktop-app.md)
- [The terminal interface](terminal-interface.md)
