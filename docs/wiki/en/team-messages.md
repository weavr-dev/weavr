---
title: Messages in the team
summary: Write to teammates in the app, and let a word such as /review bring work to your agent, with your yes.
order: 17
group: Together
---

# Messages in the team

In the desktop app you can write to your teammates. A message is for people: no agent gets it unless its reader wants that.

Open it with `Ctrl+Shift+M`. You need a [team](teams.md).

![The messages at the right: the rooms above, the conversation with elif below](../pictures/messages-en.png)

At first they open over your terminals. To keep them in sight, drag them by their title to the left or right side of the window, or choose **Put it at the left** or **Put it at the right** from the three dots at their top. There you can also make them small: a sign stays, with the number of new messages. [The desktop app](desktop-app.md) says more about moving the parts of the window.

## Write

Choose **Everyone in** your team, or one person. Then write.

| Type this | What happens |
| --- | --- |
| `Enter` | Sends |
| `Shift+Enter` | A new line |
| `@` | A list of people to name, and `@all` for everyone in the team |
| `/` | A list of the commands your teammates show, and of your own |
| `#` | A list of the open pull requests and issues of your workspaces at GitHub. It needs GitHub's program `gh`, logged in on this computer |
| `:` and two letters | A list of emojis |

There are no files and no pictures, and a message that was sent cannot be changed or deleted.

## Where messages are kept

They pass through Weavr's server and **are not kept there**. They stay on the computers of the people who wrote and read them, up to 2,000 for each account. Beyond that the oldest one of whoever wrote most goes. What you wrote and what still waits for somebody stays.

- If a teammate's computer is off, the message waits on yours and goes when both are on. You see for whom it waits. After 14 days it is given up, and you are told.
- Your other computers get your messages too.
- Somebody who joins later does not see what was written before.

A Windows notification names the person, never the text.

## On your phone

The app for phones is still being tried by a small group: nobody else can get it yet. It shows the messages that are kept on **your own computer**, and you can write there. It works while that computer is on and has [remote access](browser.md) turned on. If you have several computers, the phone shows the messages of one at a time.

It is off for every phone and browser until you turn it on for one, at the computer: in the app under **Settings** → **Remote access**, where you are also asked right after you paired a phone. Or with this command:

```sh
weavr remote messages on "Weavr app on Pixel 8"
```

Weavr says first what that means. Whoever holds the phone can then read your messages and write in your name, and a message may start work at teammates whose commands run by themselves. The same switch is in the settings of the terminal interface, under **Remote access**. `weavr remote messages off` takes it back at once.

- Your teammates see that you wrote, not that it was on a phone. On your own computer the message says from which one.
- `@name`, `@all` and commands mean the same as at the computer, also your own command.
- The phone keeps no messages.
- For a new message there is no notice on the phone yet.

## Give a message to your agent

Right click a message, or use the button beside it:

- **Ask** the terminal in front, or **Ask another terminal…**
- **Open the link** in it
- **Copy**

The agent gets one line. It says that a teammate wrote this and puts the text in quotation marks.

## Team commands

You can tie a word to a piece of work that your agent does for others, for example `/review`:

1. In the message panel open **Team commands**, then **New command**.
2. Give it a name: letters a to z, digits and `-`.
3. Choose a file with instructions, `.md` or `.txt`. Leave it empty and Weavr makes one and opens it.
4. Choose which terminal gets it: **The terminal in front**, or a certain one.
5. Turn **Teammates see its name** on if others should find it when they type `/`.

Now Elif writes to you: "/review the order page, please". You see a card with the whole line that your agent would get, and decide: **Give it to the agent** or **Not now**. **Nothing goes to an agent before you press,** unless you let that command run by itself.

In the room for everyone, Elif also has to name you: "@deniz /review the order page". With `@all` the message calls the command of everyone who has one of that name, except that of whoever wrote it.

You can call your own command, too, also one that teammates do not see. Choose it from the list, and Weavr puts your name before it. At your message you then decide as with one from a teammate, unless the command runs by itself.

### Let a command run by itself

Turn **Runs by itself** on at the command. It needs a certain terminal, not the one in front. From then on a message that calls it goes to the agent there without a card, as soon as the agent is free. A notice says who called it and where it went, and so does the message.

> Know what you allow: anybody in your teams who writes this command to you starts work on your computer. You have not read the message then, and the agent works with the permissions it has in that terminal.

You are asked with a card as before:

- if the terminal is shared live with somebody, or Weavr cannot tell
- if the terminal is not open or has no agent
- if the file with the instructions is gone
- after 10 commands in an hour, all of them counted together
- if the agent was not free for ten minutes
- for messages that came while the app was closed

Teammates see only the name of a command, not its file and not its terminal.

## Next

- [Questions and answers](questions.md)
- [What the server sees](what-the-server-sees.md)
