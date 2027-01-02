---
title: What the server sees
summary: What Weavr connects to, what stays on your computer, what passes through Weavr's server, what is stored there, and where protection ends.
order: 24
group: Safety and help
---

# What the server sees

Without an account no server stands between you and your terminals: they run on your computer, and what is in them stays there. With an account your computer keeps a connection to Weavr's server until you log out. It carries questions, answers and messages between people, and finds your computer for your browser.

## What Weavr connects to

| When | Where to | What is learned there |
| --- | --- | --- |
| Every hour, by itself | weavr.dev, for the newest version | That a Weavr asks, and whether it has the app. When it gets a new version, also for which system |
| Only if there is a newer version | GitHub, whether it names the same file | That a Weavr is about to go to this version. For the app also for which system |
| When you open the gallery in the app | weavr.dev for the list and for the README of the entry you open, GitHub for what you install | At weavr.dev, that somebody opened the gallery, and which entries. At GitHub, what you install |
| When you type `#` in a [message to your team](team-messages.md) | GitHub, through its program `gh` on your computer | Which repositories your workspaces belong to, up to five of them, and your login there |
| Once a day, only if you said yes to the daily count | Weavr's server, app.weavr.dev, also without an account | Which version you have and for which system; each mod from the gallery that is on, one at a time |
| While you are logged in | Weavr's server, app.weavr.dev | What the next table says |

As with every connection, the other side also sees your network address and the time. The two looks for a new version say nothing about your account, the name of your computer, your terminals or your projects, and not which version you have. The switch **Settings** → **Updates** → **Update automatically** in the app, or `weavr update --off` [turns both off](update-and-uninstall.md).

**The daily count.** Weavr asks once whether it may count this computer, in the app or in the terminal interface, wherever you see it first. One answer holds for both. Without a yes nothing is sent, and it does not ask again. After a yes it goes to app.weavr.dev, because weavr.dev only hands out files. There is no name and no identifier in it, and nothing about your account, terminals or projects. If you have an account, your computer is connected to the same address, but the count comes over a connection of its own and is not brought together with your account. Your network address is not written down with it. Only sums for each day are kept, and they stand for computers whose user said yes. Change your answer in the settings of either, in the app under **Updates**, or with `weavr count --on` and `weavr count --off`. **What is sent** in the settings and `weavr count` show the exact messages. Where `WEAVR_NO_COUNT` is `1`, Weavr neither asks nor counts.

Two things in Weavr make connections of their own. A mod reaches only the addresses you [allowed it](mods-and-themes.md). Your AI tools connect to their providers.

## Who sees what

| What | Where it is | Does the server see it? |
| --- | --- | --- |
| What is in your terminals, project paths, environment variables, files | Only on your computer | No |
| A question to a teammate, and the answer | On both computers | They pass through it and are not stored there. Below the table stands more |
| Messages in the team | On the computers of those who wrote and read them | They pass through it and may wait there for up to three days. Below the table stands more |
| Messages in the team, on their way between your computer and your own phone | Only at the two ends | No, they are encrypted between the two. On their way to teammates they pass through as above |
| Your terminals in your own browser | Only at the two ends | No, they are encrypted between your computer and your browser |
| A terminal that a teammate [watches live](sharing.md) | Only at the two ends | No, it is encrypted between your computer and their browser. It sees who is connected to which terminal, when and how much passes |
| Names, descriptions and states of the terminals you share, and the names of the team commands you show | On your computer | While you are connected, yes |
| Whether remote access is on at your computer | On your computer | While it is connected, yes. It is not stored there |
| That an agent on a computer has finished or waits for you, only if you turned on notices on a phone | Passes through to the phone | Yes: which computer and when, not which agent or terminal. It is not stored there |
| Account, names of your computers and teams, members, and what is shared with whom | On the server | Yes. It tells your teammates' computers the names of yours |
| The public key of each of your computers, for which others [encrypt messages](team-messages.md) | On the server | Yes. Your teammates' computers get it from there |
| Who asked whom, about which terminal and when, and whether it arrived | On the server and your computer | Yes, without the content |
| Keys and login of this computer | In the secure store of your system | Only what the server issued itself |

**Questions, answers and messages.** On the way all of them are protected like a page with a lock in the browser. A message is also encrypted on the computer of whoever writes it, for the computers of those who are to read it. In the first two weeks after this began, a message still goes without that to somebody whose Weavr is older or cannot keep a key; [messages in the team](team-messages.md) says how you see it. Nobody outside the project has reviewed this encryption. So assume that the server could read all of these while they pass: **passwords and keys do not belong in a question, an answer or a message.** The server also needs to know who writes to whom, when and from which computer, and it sees about how long a message is.

It stores no questions and no answers. An encrypted message to a computer that is off may wait there for up to three days. Until then the server also keeps who wrote it and when, for which people and computers it is, and in which team, and can read these. It deletes all of that as soon as the computer has the message, or when the three days are over.

**Notices on your phone.** They are off until you turn them on in the Weavr app on the phone. Before that your computer sends nothing of the kind. After it, your computer tells the server that one of your agents has finished or waits, without the name of the agent, the terminal or the workspace, and without any text. The server passes on the name of the computer and one sentence through Google's service for notifications, on an iPhone also through Apple's, so these companies can see that. For this the server keeps an address of your phone and its language until you turn notices off there, remove the phone or log out on it. To end it for one computer, whatever a phone asks for, turn it off there in the app under **Settings** → **Remote access**, or run `weavr remote notices off`.

Weavr never asks for the keys of your AI tools and does not collect them. What your agent sends to its own provider is between you and that provider.

## What protects you

- **Private by default.** Nobody reaches a terminal that you did not share. Being in a team changes nothing about that.
- **Narrow.** Seeing is not asking, asking is not watching, and watching is not typing.
- **Checked twice.** The server checks a permission, and your computer checks it again before it does anything.
- **Taken back at once.** But what somebody has already received cannot be taken back.
- **A role gives no access.** The owner of a team sees your terminals only if you share them.
- **Only your user.** The local service accepts connections only from programs of your own user account on this computer. It does not listen on the network.

## Where it ends

A page about safety has to say this as well.

**If somebody takes over Weavr's server.** What they can and cannot do:

- They cannot read what is in your terminals from the data on the server, because it is not there.
- If remote access is off, which it is until you turn it on, no browser of yours reaches your terminals. A teammate's browser reaches only the one terminal you share live, for as long as you share it.
- If you use your terminals in the browser: that page comes from the same server. A server that was taken over could send a changed page. While such a page is open in a browser that you paired, it could read the screen and type in your name. The encryption does not help against that. So turn remote access off when you do not need it.
- If a teammate watches one of your terminals live: that page comes from the same server too. A changed page could show the attacker what your teammate sees, which is that one terminal, for as long as it is shared. The encryption does not help against that, and nobody outside the project has reviewed it yet. We accept this risk for watching, because nobody can type that way: your computer refuses it. So share live only what may be seen, and end it when you are done.
- Assume that they could read questions, answers and messages while these pass through.
- They could hold messages back, or name an invented person as a member of your team. The room then says that somebody is new.
- They could name false keys, and so write to you in the name of a teammate, or change what you write to each other. If they did so before your computer first heard of that teammate, you notice it only when you [compare by a code](team-messages.md).
- They could pretend that you gave a permission, or that a teammate asks something, because these come over the server. How your computer can check that by itself is still open; the [security document](https://github.com/weavr-dev/weavr/blob/main/docs/kb/60-security.md) says so too.

**If somebody takes over your GitHub account or your login.** They cannot reach your terminals with it: for that a browser has to be paired with a code that is shown on your computer. The same holds for the login of a teammate with whom you share a terminal live: without the code from you it opens nothing. But they could act in your teams in your name. Remove computers you do not know with `weavr devices remove`.

**If somebody has a browser that you paired,** and it is still logged in, they can do on your computer what you can do. Remove it: see [your terminals in the browser](browser.md).

**If there is harmful software on your computer** that runs under your user, Weavr cannot protect you from it. Commands that share, approve or log in are refused inside Weavr's own terminals, so that an agent does not give permission in your name. This is a gate, not a hard boundary.

**If somebody changes what weavr.dev or GitHub offers.** An update needs the same file at both, so one of the two alone cannot bring you another program that way. This has limits:

- The first installation, and installing by hand, compare with weavr.dev only. [Is this download genuine?](install.md) says how you check more.
- It does not help if somebody can publish at GitHub in our name.
- Whoever controls weavr.dev could hold new versions back, and nobody would tell you.

**When a teammate asks your agent,** it works with the permissions it has in that terminal. [Sharing](sharing.md) says what that means.

## Report a problem

If you find a weakness, do not write it into a public issue. Use [private reporting on GitHub](https://github.com/weavr-dev/weavr/security).

The full rules and the threats that were considered are in the [security document](https://github.com/weavr-dev/weavr/blob/main/docs/kb/60-security.md).

## Next

- [Files that Weavr keeps](files.md)
- [Sharing](sharing.md)
