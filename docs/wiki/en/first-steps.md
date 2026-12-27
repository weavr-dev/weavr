---
title: Your first ten minutes
summary: Open the app and a project, start an agent beside your terminal, leave, and come back to everything still running.
order: 3
group: Start
---

# Your first ten minutes

You need Weavr ([install it](install.md)) and, for the third step, a coding agent such as Claude Code, Codex or OpenCode. No account is needed.

These are the steps in the app for Windows. Linux and macOS have no app yet: there, or if you prefer a terminal, go on with "The same in a terminal" at the end of this page.

## 1. Open your project

Open Weavr from the Start menu. The first time it asks for a folder: press **Browse…** and choose the one of your project.

The folder is now a workspace. Under **Start something** click **Command line (shell)**, and a terminal opens in that folder. It is a normal terminal: type what you always type.

Another project later? **Open a workspace…** stands below the list on the left; the key is `Ctrl+Shift+O`.

## 2. Find a command

Click **Search or run a command** at the top left, or press `F1`. A list opens. Type a word of what you want, such as "split", and press Enter.

You never have to learn a key: every command, terminal and setting is in this list.

## 3. Start an agent beside your terminal

1. Click the **+** to the left of the tabs, or press `Ctrl+Shift+N`.
2. Beside **Where** choose **Right**. The agent then opens at the right of the terminal you have, not in a new tab.
3. Click the agent, and it starts. Those that Weavr finds on your computer are in the list.

![The window for a new terminal: a shell and four agents to choose from, and where it opens](../pictures/new-terminal-en.png)

You can also just type `claude`, `codex` or the name of your tool in a terminal, as you always do. Weavr recognises it.

Give the agent something to do. Its row on the left says "working", and "waiting for you" when it asks something.

## 4. Go where you are needed

Open a second tab and work there. When the agent has finished or asks something, you see it on the left and in a short message. Click one of the two, or press `Ctrl+Shift+G`, and you are there.

## 5. Leave, and come back

Close the window. Everything goes on running. Open Weavr again from the Start menu, and it is all there.

## 6. Ask an agent without disturbing it

Suppose the agent in a terminal named `api` knows the project; the name is the one in its row on the left. Ask it from any other terminal, for example from a new tab with a shell (`Ctrl+Shift+T`):

```sh
weavr ask api "Which port does this service use?"
```

The answer comes from a separate run that only reads. The agent's own work goes on. This works with Claude Code, Antigravity and OpenCode 2; see [agents](coding-agents.md).

## The same in a terminal

On Linux and macOS this is the way, and on Windows it works as well. In the folder of your project:

```sh
cd shop
weavr
```

The folder is now a workspace, and a terminal is already open in it.

![The first start in a terminal: the workspace on the left, one terminal, and the welcome window](../pictures/first-start-en.png)

| To do this | In the terminal |
| --- | --- |
| Find a command | `F1`, or a click on **≡ Weavr** at the top left |
| Start an agent | `Ctrl+B`, then `C` (a capital C). Choose the agent and where it opens, then press Enter |
| Go where you are needed | `Ctrl+B`, then `g` |
| Leave; everything goes on running | `Ctrl+B`, then `d` |
| Come back | Type `weavr` in the same folder |

You ask an agent with the command of the sixth step. From outside you can look at what runs:

```sh
weavr sessions
```

More is on the page [the terminal interface](terminal-interface.md).

## Next

- [The desktop app](desktop-app.md)
- [Workspaces, tabs and panes](workspaces-tabs-panes.md)
- [Agents](coding-agents.md)
- [Keyboard and mouse](keyboard-and-mouse.md)
- [Work with a team](teams.md)
