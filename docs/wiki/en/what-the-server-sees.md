---
title: What the server sees
summary: What stays on your computer, what passes through Weavr's server, what is stored there, and where protection ends.
order: 24
group: Safety and help
---

# What the server sees

Without an account Weavr goes to the network for two things: once a day it looks at weavr.dev for a new version, which you can [turn off](update-and-uninstall.md), and when you open the gallery it gets the list from weavr.dev and what you install from GitHub. Everything else happens on your computer. The short version of this page is [what Weavr sends, and when](https://weavr.dev/install.html#sends).

With an account your computer keeps a connection to Weavr's server. It carries questions, answers and messages between people, and finds your computer for your browser.

## Who sees what

| What | Where it is | Does the server see it? |
| --- | --- | --- |
| What is in your terminals, project paths, environment variables, files | Only on your computer | No |
| A question to a teammate, and the answer | On both computers | While it passes through, yes. It is not stored there |
| Messages in the team | On the computers of those who wrote and read them | While they pass through, yes. They are not stored there |
| Your terminals in your own browser | Only at the two ends | No, they are encrypted between your computer and your browser |
| Names, descriptions and states of the terminals you share, and the names of the team commands you show | On your computer | While you are connected, yes |
| Account, names of your computers and teams, members, and what is shared with whom | On the server | Yes |
| Who asked whom, about which terminal and when, and whether it arrived | On the server and your computer | Yes, without the content |
| Keys and login of this computer | In the secure store of your system | Only what the server issued itself |

Everything on the way is encrypted. For questions, answers and messages the server is one end of that encryption, so it could read them while it passes them on. **Do not put passwords or keys into a question, an answer or a message.**

Weavr never asks for the keys of your AI tools and does not collect them. What your agent sends to its own provider is between you and that provider.

## What protects you

- **Private by default.** Nobody reaches a terminal that you did not share. Being in a team changes nothing about that.
- **Narrow.** Seeing is not asking, and asking is not typing.
- **Checked twice.** The server checks a permission, and your computer checks it again before it does anything.
- **Taken back at once.** But what somebody has already received cannot be taken back.
- **A role gives no access.** The owner of a team sees your terminals only if you share them.
- **Only your user.** The local service accepts connections only from programs of your own user account on this computer. It does not listen on the network.

## Where it ends

A page about safety has to say this as well.

**If somebody takes over Weavr's server.** What they can and cannot do:

- They cannot read what is in your terminals from the data on the server, because it is not there.
- If remote access is off, which it is until you turn it on, no browser reaches your terminals.
- If you use your terminals in the browser: that page comes from the same server. A server that was taken over could send a changed page. While such a page is open in a browser that you paired, it could read the screen and type in your name. The encryption does not help against that. So turn remote access off when you do not need it.
- They could read questions, answers and messages while these pass through.
- They could pretend that you gave a permission, or that a teammate asks something, because these come over the server. How your computer can check that by itself is still open; the [security document](https://github.com/weavr-dev/weavr/blob/main/docs/kb/60-security.md) says so too.

**If somebody takes over your GitHub account or your login.** They cannot reach your terminals with it: for that a browser has to be paired with a code that is shown on your computer. But they could act in your teams in your name. Remove computers you do not know with `weavr devices remove`.

**If somebody has a browser that you paired,** and it is still logged in, they can do on your computer what you can do. Remove it: see [your terminals in the browser](browser.md).

**If there is harmful software on your computer** that runs under your user, Weavr cannot protect you from it. Commands that share, approve or log in are refused inside Weavr's own terminals, so that an agent does not give permission in your name. This is a gate, not a hard boundary.

**When a teammate asks your agent,** it works with the permissions it has in that terminal. [Sharing](sharing.md) says what that means.

## Report a problem

If you find a weakness, do not write it into a public issue. Use [private reporting on GitHub](https://github.com/weavr-dev/weavr/security).

The full rules and the threats that were considered are in the [security document](https://github.com/weavr-dev/weavr/blob/main/docs/kb/60-security.md).

## Next

- [Files that Weavr keeps](files.md)
- [Sharing](sharing.md)
