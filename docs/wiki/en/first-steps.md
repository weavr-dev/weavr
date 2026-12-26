---
title: Your first ten minutes
summary: Open a project, start an agent beside your terminal, leave, and come back to everything still running.
order: 3
group: Start
---

# Your first ten minutes

You need Weavr ([install it](install.md)) and, for the third step, a coding agent such as Claude Code, Codex or OpenCode. No account is needed.

## 1. Open your project

In a terminal:

```sh
cd shop
weavr
```

Or in the desktop app: open Weavr from the Start menu, press `Ctrl+Shift+O` and choose the folder.

The folder is now a workspace, and a terminal is open in it. It is a normal terminal: type what you always type.

![The first start in a terminal: the workspace on the left, one terminal, and the welcome window](../pictures/first-start-en.png)

## 2. Find a command

Press `F1`. A list opens. Type a word of what you want, such as "split", and press Enter.

You never have to learn a key: every command, terminal and setting is in this list. In a terminal you also reach it with a click on **≡ Weavr** at the top left.

## 3. Start an agent beside your terminal

1. Open **New terminal…**: in the app with `Ctrl+Shift+N`, in a terminal with `Ctrl+B` and then `C` (a capital C).
2. Choose the agent. Those that Weavr finds on your computer are in the list.
3. Choose where it opens: in a new tab, or at the right of the terminal you have.
4. Press Enter.

You can also just type `claude`, `codex` or the name of your tool in a terminal, as you always do. Weavr recognises it.

Give the agent something to do. Its row on the left says "working", and "waiting for you" when it asks something.

## 4. Go where you are needed

Open a second tab and work there. When the agent has finished or asks something, you see it on the left and in a short message. Press `Ctrl+Shift+G` in the app, or `Ctrl+B` and then `g` in a terminal, and you are there.

## 5. Leave, and come back

Close the window of the app. In a terminal press `Ctrl+B`, then `d`.

Everything goes on running. Open Weavr again, or type `weavr` in the same folder, and it is all there.

From outside you can look at what runs:

```sh
weavr sessions
```

## 6. Ask an agent without disturbing it

The agent in the terminal `api` knows the project. Ask it from any terminal:

```sh
weavr ask api "Which port does this service use?"
```

The answer comes from a separate run that only reads. The agent's own work goes on. This works with Claude Code, Antigravity and OpenCode 2; see [agents](coding-agents.md).

## Next

- [Workspaces, tabs and panes](workspaces-tabs-panes.md)
- [Agents](coding-agents.md)
- [Keyboard and mouse](keyboard-and-mouse.md)
- [Work with a team](teams.md)
