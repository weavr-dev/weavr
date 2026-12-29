---
title: Mods and themes
summary: What mods and themes add to the app, how to find and install them, and what a permission means.
order: 18
group: Make it yours
---

# Mods and themes

A **mod** adds something to the desktop app: a panel, commands or notices. A **theme** changes how the whole window looks. People write them and publish them on GitHub; you install them inside the app.

They are only in the desktop app, not in the terminal interface.

## Find and install

1. Open **Settings** → **Mods and themes** → **Browse**.
2. Look for a name, an owner or what it does.
3. Choose one. Its page opens in place of the list: read what it may do and its README. **Open on GitHub** shows its files, **Back** goes to the list.
4. Press **Install**.
5. A mod: press **Turn on**, read the list once more and agree. A theme: press **Use**.

Nothing runs before you turn it on.

![The gallery in the settings: a mod, a theme and another mod, each with its owner](../pictures/gallery-en.png)

![The page of one mod: who wrote it, what it may do, and its README](../pictures/gallery-entry-en.png)

The same list is on [weavr.dev/mods.html](https://weavr.dev/mods.html).

### Some to begin with

| Name | What you get |
| --- | --- |
| Agent board | A panel with a card for every agent. Who needs you stands first; a click goes there |
| Status line | One line below the terminals: how many agents wait, work and are done, and the time |
| To do | A list for each workspace. One press gives an item to the agent in front |
| Sentences | What you tell agents again and again, one press away |
| Left behind | What is not committed or not pushed yet, in every workspace |
| The day | How long each agent worked today, and how long it waited for you |
| Pull requests | Your open pull requests on GitHub with their checks, by repository. Merge from the panel, or have an agent review one. **History** keeps what it told you, and you can put its texts in your own words |
| Waiting on GitHub | Reviews, issues and failing branches that wait for you |
| Triggers | Rules you make yourself: when something happens to a pull request or an agent, give an agent a task, set a label, run failed checks again or tell you. It never merges |
| Harbour, Paper, Control room | Themes: deep blue with room between the panes; light like paper; a view for many agents at once |

### Not from the gallery

At the end of **Installed** you can write where a mod or theme is:

- a public repository on GitHub: `owner/repository`
- a folder in it: `owner/repository/folder`
- a certain tag or branch: `owner/repository@v1.2`
- a folder on this computer, with its whole path

A private repository does not work. Copy its folder to your computer and give the path.

## What a permission means

A mod runs in a sandbox. It cannot open files or use the network by itself. What it wants beyond drawing its panel, it has to say, and you see it in words before you turn it on.

| It may | Think of |
| --- | --- |
| Nothing besides drawing its panel and keeping its own notes | The safest kind |
| See the names of your workspaces and terminals and what the agents there are doing | Names can say something about your work |
| See where your workspaces are on this computer | Paths can contain your name |
| Show you notices | Always with the name of the mod |
| Give a line to an agent | You see every line first, unless you turn **Lines for agents without asking** on |
| Start agents and give them a task | You see each one first, unless you turn **Starts agents without asking** on. They work on your own plan |
| Talk to certain addresses | What the mod knows can go there |
| See which accounts you are logged in with, in Weavr and in GitHub's program `gh`, and work on GitHub as any of them | What it does there is done in your name |
| Start certain programs | **These programs can do everything you can.** Agree only if you trust the author |

A mod can **never** read what is written in your terminals, share something, end a program or answer a question.

A mod gets what its own version asks for and you agreed to, and nothing else. If a newer version asks for more, the mod stays off until you agree again.

### Lines that nobody shows you first

**Lines for agents without asking** and **Starts agents without asking** are switches in the settings of one mod, and they are off at first. The same switch stands on the card that shows you a line or a new agent, for example **From now on Triggers writes to agents without asking**. It counts once you press **Send** or **Start** on that card; with **Not now** nothing changes. Where Weavr shows you the card in any case, there is no switch on it. You turn it off again in the settings of the mod.

Think before you turn it on: an agent then works without you, and what it reads can be written by anybody. These limits hold also then, and no mod can change them:

- A line or a new agent is shown to you first where a teammate could see the terminal, or where Weavr cannot tell.
- It is also shown to you first if the mod was updated or started again while it waited.
- From all your mods together, at most 20 lines and 6 new agents an hour go without being shown. At most three agents that mods started are open at the same time.
- **What this mod did**, on its page, lists its last lines and the agents it started, and whether you saw them first. The list stays on this computer.
- **Mods may act without asking** ends it for all mods at once when you turn it off.

### Who has looked at it?

Anybody can publish. The app writes on each entry whether somebody at Weavr has looked at this version. At Weavr's own mods and themes somebody has; at those of other people usually nobody has. Even if somebody has, that is no promise that it is safe. Look at the files, the owner and the list of what it may do.

## Look after them

Every mod that is on and has a panel stands under **Mods** in the list of terminals. A press shows its panel or hides it. Drag a panel by its name to another side of the window, or use the three dots at its top: [the desktop app](desktop-app.md) says how. **Make it small**, there or in the head of the panel, leaves only two letters of its name at that side: point at them, and the panel opens beside them, so that you can go on to the next two letters.

A panel that is only a line high, such as a status line, shows no buttons. Right-click it for the same menu: it also has **Settings of this mod** and **Show its buttons**. The two letters of a small panel have this menu too, by a right click, and the panel that opens beside them has it at its three dots.

In the settings, under **Installed**, each mod is one row that you can turn on or off or remove. **Settings** opens its own page:

- Its own settings, and **Where it stands**: left, right, top, bottom or as a window. You can also drag the edge of its panel.
- **Show its panel** and **Show its buttons**.
- Below them, its errors and what it wrote, if there is anything.
- **Update** appears when there is a newer version. Nothing is replaced before you press.
- **Remove** takes its folder and everything it kept away.

A mod that is too slow, uses too much memory or fails three times in a row is stopped. Your terminals notice nothing. **Start again** tries once more.

If a new version is too slow or uses too much memory before it works, it is stopped and the version before it still runs. The panel and the settings say so, and **Start again** tries the new one once more.

To go back to the usual look, press **Use** at the first theme, "Weavr".

## Next

- [Write your first mod](write-a-mod.md)
- [Make a theme](make-a-theme.md)
- [Publish it](publish.md)
