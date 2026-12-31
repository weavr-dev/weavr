---
title: Settings
summary: Every setting of the desktop app and of the terminal interface, what it does and what it is at the start.
order: 9
group: Use
---

# Settings

The app and the terminal interface each keep their own settings. If you use both and want to turn something off, such as **Go on after a restart**, turn it off in both. Your account, what you share, remote access and automatic updates are the same everywhere.

## In the desktop app

Open them with `Ctrl+,`. They stand where your terminals are, which go on meanwhile; `Esc` or **Back to the terminals** leads back. Every change works at once.

![The settings of the app, open on the page "Look and language"](../pictures/settings-look-en.png)

### Look and language

| Setting | Choices | At the start |
| --- | --- | --- |
| **Colours** | As Windows, Dark, Light | As Windows |
| **Language** | As Windows, English, Türkçe | As Windows |
| **Text size in terminals** | 9 to 28 | 13 |
| **List of terminals** | On, off. Off, it is small | On |
| **List of terminals when it is small** | Icons, Names, Hidden | Icons |
| **Only agents in the list** | On, off. Other terminals are in the tabs | On |
| **Only titles in the list** | On, off. On, each terminal has one line | Off |
| **Background work in one row** | From how many pieces on, 1 to 20, or Never | More than 3 |
| **F1 opens the command list** | On, off | On |

[The desktop app](desktop-app.md) says what the list shows and what the small one does. A [theme](mods-and-themes.md) can bring its own colours.

### Terminals

| Setting | What it does | At the start |
| --- | --- | --- |
| **Conversation history bar** | Claude Code and Codex always open with the bar at the right, on which your messages stand, and not in their full screen mode. This holds in Weavr only: their own settings stay as they are. A `codex` that you type in a shell opens as you have it set. Terminals that are open get it when they are opened again | On |
| **Say when the bar is off** | If Claude Code fills the whole screen all the same, the head of the terminal says so. A click leads to these settings | On |
| **Before closing a terminal** | **Always ask**, or **Close at once** what is idle. Where something goes on, Weavr asks in any case | Close at once |
| **Go on after a restart** | Agents and shells start again by themselves, in every workspace. No agent begins to work by itself | On |
| **Show pasted text open** | In Claude Code, up to 50 pasted lines stand in your message as if you had typed them. Off, Claude Code folds them to one line | On |
| **Start Weavr's service when I sign in** | The local service starts as soon as you sign in to the computer, without a window. [Remote access](browser.md), if it is on, then works before you open Weavr | Off |
| **Open the window as well** | The app opens too. With **Go on after a restart** on, your terminals then go on by themselves | Off |

About the last two:

- Terminals from before wait until the window is open. With the service alone you reach your workspaces from a browser and can open new terminals there.
- **Nothing starts before you have signed in** to Windows or to the Mac. After a power cut the computer has to come on again, and you have to sign in.
- To turn it off, turn off the first switch: the second goes with it. Nothing that runs ends by that.
- If you turned Weavr off in the settings of Windows, both switches stand still, and a button leads to the place where you can allow it again. A Mac does not tell Weavr about its Login Items: look there yourself.
- A Weavr that you built yourself or that runs from another folder cannot start by itself.

### Usage

How much of your accounts is used, and when each limit is full again. Weavr asks the program of the agent itself and reads no login; the values stay on this computer. Codex and Antigravity tell it, and Claude Code after its first answer in a terminal that Weavr started, unless you have a status line of your own. A tool that does not is named with that.

| Setting | Choices | At the start |
| --- | --- | --- |
| **Show below the list** | On, off. One bar for each tool: its fullest limit, in the colour of a warning from 80 % on | On |
| **Ask by itself** | On, off. Every 15 minutes while the window is in front, for agents that run in Weavr | On |

### Mods and themes

Find, install and turn off mods and themes. See [mods and themes](mods-and-themes.md).

### Notifications

Windows notifications come only while the window of Weavr is not in front. They name the terminal or the person, never what was asked or what is on a screen.

| Setting | At the start |
| --- | --- |
| **An agent needs you** | On |
| **A teammate asks something, or an answer arrives** | On |
| **An agent has finished** | Off |
| **Show on the taskbar icon that agents work** | On |
| **Show on the taskbar icon how many have finished** | On |
| **Short messages inside the window** | On |
| **Offer the Weavr skill** | On |

[The desktop app](desktop-app.md) says what the icon shows. The first of its two switches is also for the strip of an agent that waits for you. A Mac has only the second: **Show on the Dock icon how many have finished**.

### Keyboard

All keys, to look up. They cannot be changed yet.

### Team

Your account, your teams, invitations, members and what you share. See [teams](teams.md).

**Tell that I read** says whether whoever wrote a message hears that you read it. On at first. When it is off, you do not see it of others either. See [messages in the team](team-messages.md).

### Remote access

Your own terminals in your own browser. Off until you turn it on. See [your terminals in the browser](browser.md).

**Tell my phones when an agent has finished** says whether this computer may send [notices to your phone](browser.md). Nothing goes before you turn them on in the phone app.

### Updates

**Update automatically**, **Check for updates**, and **Start Weavr again** for when something hangs. See [update and uninstall](update-and-uninstall.md).

**Daily count** says whether Weavr may [count this computer](what-the-server-sees.md), and **What is sent** shows the exact messages. Off until you say yes. The terminal interface has the same switch: a change here holds there too.

### Experimental

What stands here is not finished. Turned off, everything is as before.

| Setting | Choices | At the start |
| --- | --- | --- |
| **Chat view** | On, off. A right-click on an agent then shows CLI and GUI, see [An agent as a chat](coding-agents.md) | Off |

### About

The version, the licence, the licences of Weavr's parts, and **Star it on GitHub**. Weavr asks for a star once in a line over the terminals; nothing depends on it.

## In the terminal interface

Open them with `Ctrl+B`, then `s`.

| Group | Setting | What it does | At the start |
| --- | --- | --- | --- |
| Look and keys | **Colours** | Automatic, Terminal colours, Weavr, Night, Light background, High contrast | Automatic |
| | **Language** | The language of Weavr's own texts. Commands stay the same | The language of the computer |
| | **Left column** | Workspaces and terminals on the left | Shown |
| | **F1 opens the command list** | Off: `F1` goes to the program | On |
| Alerts | **Sound** | Your terminal's bell when an agent has finished or needs you | On |
| | **Messages on screen** | A line in the corner for an agent that you do not see | On |
| Agents | **AI tools and the Weavr skill…** | Which tools Weavr found, and the [skill](coding-agents.md) | |
| | **Offer the Weavr skill** | One line asks when an agent does not have it | On |
| Terminals | **Go on after a restart** | As in the app | On |
| | **Always ask before closing** | Off: only when something still goes on | Off |
| Team and remote access | **Team…**, **Remote access…** | Your account, your teammates, your browser | |
| Weavr | **Update automatically**, **Check for updates…** | See [update and uninstall](update-and-uninstall.md) | On |
| | **Daily count**, **What is sent** | Whether Weavr may [count this computer](what-the-server-sees.md), and the exact messages | Off |

The text and its size are set in your terminal program, not in Weavr.

## Without a window

| Variable | What it does |
| --- | --- |
| `WEAVR_LANG` | `en` or `tr`: the language of the command and the terminal interface |
| `WEAVR_HOME` | Another folder for everything that Weavr keeps. A Weavr with its own folder has its own service and its own terminals |
| `WEAVR_NO_COUNT` | With the value `1`, the [daily count](what-the-server-sees.md) stays off, whatever was answered, and Weavr does not ask. It is read when the local service starts |
| `CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN` | A variable of Claude Code. If you have set it yourself, it counts for Claude Code, and not **Conversation history bar**. With the value `0` Claude Code may fill the whole screen. It is read when the local service starts |
| `NO_COLOR` | The terminal interface uses no colours |

## Next

- [Keyboard and mouse](keyboard-and-mouse.md)
- [Files that Weavr keeps](files.md)
