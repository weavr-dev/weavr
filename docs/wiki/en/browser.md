---
title: Your terminals in the browser
summary: Reach your own computer from your own browser or phone. How to turn it on, pair, use it, and turn it off.
order: 10
group: From elsewhere
---

# Your terminals in the browser

You can open the terminals of your computer in your own browser, for example on your phone. This is **off until you turn it on**. It is for you alone: teammates cannot use it. To let a teammate watch one terminal, [share it](sharing.md).

> **Know what it is.** Whoever uses a paired browser that is logged in can do on this computer what you can do: see every terminal, type, and start any program. Pair only browsers that are yours.

You need:

- an [account](account.md) on this computer
- a computer that is on and connected
- a current browser: Chrome or Edge 133, Firefox 130, Safari 17, or newer

## Turn it on and pair a browser

1. On your computer, open **Settings** → **Remote access** and turn it on. In the terminal interface: `Ctrl+B`, `s`, **Remote access…**.
2. Choose **New code for a browser**. You see a code.
3. On the other device open **app.weavr.dev** and log in with **the same account**.
4. Choose your computer and type the code.

The code works once and for five minutes. Type it only into your own browser, and give it to nobody.

Before the code Weavr says what a paired browser may do, and that its page comes from Weavr's server. What follows from that is in [what the server sees](what-the-server-sees.md). In short: turn remote access off when you do not need it.

![The code for a browser, on the page Remote access](../pictures/browser-code-en.png)

As commands, in a terminal outside Weavr:

```sh
weavr remote on
weavr remote pair
```

### With a phone

The app, the command and the terminal interface show a picture (a QR code) with the code.

1. Point your phone's camera at the picture and open the address it finds.
2. Log in with **the same account** if you are asked to. The code waits for you, but its five minutes go on.
3. The code is filled in. Read what the browser will be able to do, then press **Pair**.

Opening the address alone pairs nothing. If you see no picture, make the window or the terminal larger: the terminal interface needs at least 90 columns and 28 rows. You can also type the code.

Should your computer be reachable after a restart, before you open Weavr there? Turn on **Start Weavr's service when I sign in** in the [settings](settings.md) of the app.

You pair a browser once. After that logging in at app.weavr.dev is enough. A browser that you have not used for 90 days is forgotten.

## What you can do there

| You can | You cannot |
| --- | --- |
| See all your workspaces and terminals, and what agents do in the background | Share a terminal |
| Type into terminals and answer your own agents | Answer questions from teammates |
| Open a new shell in a workspace | Change settings or the account |
| Rename and end terminals | |
| Read and write [messages of your teams](team-messages.md), in the app on a phone and only once you turned that on for it | |

What is on the screen travels encrypted between your computer and your browser, and the server that passes it on cannot read it. This has a limit, because the page itself comes from that server: see [what the server sees](what-the-server-sees.md).

**Back to the newest line:** while you read further up, a button at the bottom of the terminal says how far, such as "99 lines up". Press it and you are at the end again. On a phone the keyboard stays as it is, open or closed.

**Find a line again:** right click on it, or hold a finger on it, and choose **Pin this line**. **Pinned lines and prompts…** in the menu of the terminal leads to your pins and to what you last wrote to the agent. The pins go when you close the page.

### On a phone

One terminal fills the screen, at a size that fits. The button at the top opens the list. Above the keyboard is a row with `Esc`, `Ctrl`, **Copy**, **Paste**, **New line** and `Enter`. The dots beside it open the arrows, `Tab` and the other keys, and they stay until you press the dots again. **Copy** shows the text of the terminal: hold a word to choose it, or press **Copy the screen**.

<!-- picture: A terminal on a phone, with the row of keys above the keyboard -->

### In a browser on a computer

- The size of a terminal follows your computer. **Fit to this screen** gives it to the browser.
- Some keys belong to the browser, such as `Ctrl+W` and `Ctrl+T`. Send them from the menu **Send key**.
- `F6` takes the keyboard out of the terminal and back.

### Notices on your phone

The app for phones is still being tried by a small group: nobody else can get it yet. It can tell you that an agent has finished or waits for you. This is off until you turn it on in the app. The notice names the computer, not the agent or the terminal.

- An agent that finished is told about if it worked for at least 30 seconds.
- Nothing is sent about a terminal that you have in front of you: open in a browser or on the phone, or in a window on the computer that you used within the last two minutes. If you leave a window standing open, you hear of its agents again after that.
- **Settings** → **Remote access** in the app has a switch that ends it for this computer, whatever a phone asks for. `weavr remote notices off` does the same, and `weavr remote` shows how it stands.

What the server learns from it is on the page [what the server sees](what-the-server-sees.md).

## See that somebody is connected

While a browser is connected, the computer says so: the app in its window, the terminal interface with a red `● REC` at the bottom right.

If no Weavr window is open, there is no sign on the screen. This command shows it at any time:

```sh
weavr remote
```

## Cut it off, turn it off

| To do this | How |
| --- | --- |
| Cut every browser off at once | `Ctrl+Shift+K` in the app; `Ctrl+B`, then `k` in the terminal interface |
| Turn it off | The switch on the page **Remote access**, or `weavr remote off` |
| Remove one browser | **Remove** on the page **Remote access**, or `weavr remote forget phone` |

Cutting off also **turns remote access off**. Otherwise the browser would be back within seconds.

What was typed in the browser may still run. Weavr names the terminals; look at them, and end what you do not know.

**Did you lose the phone?** Remove its browser here, or turn remote access off. That shuts it out of your terminals: a login alone does not reach them. If somebody used the connection meanwhile, treat the computer as if they had sat at it.

Logging out of the account on this computer also ends every pairing. When you change to [another account](account.md), remote access goes off, and the pairings are remembered.

## If it does not connect

See [troubleshooting](troubleshooting.md).

## Next

- [What the server sees](what-the-server-sees.md)
