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

They stay on the computers of the people who wrote and read them, up to 2,000 for each account. Beyond that the oldest one of whoever wrote most goes. What you wrote and what still waits for somebody stays.

- They pass through Weavr's server. If a teammate's computer is off, an encrypted message may **wait there for up to three days**. It goes on when that computer is on, also if yours is off by then, and is deleted at the server.
- It also waits on your computer and goes from there when both are on. You see how far it came, as told below. After 14 days it is given up, and you are told.
- Your other computers get your messages too.
- Somebody who joins later does not see what was written before.

A Windows notification names the person, never the text.

## How far your message came

Below each message of your own stands a sign. Rest the pointer on it, and Weavr says it in a sentence.

| Sign | It means |
| --- | --- |
| A clock | It is still on your computer, and goes as soon as it can |
| One tick | It waits at the server until their computer is on |
| Two ticks | It is at everybody's computer |
| Two ticks with a line below, in colour | Everybody has read it |
| A triangle | Three days are over and somebody does not have it yet. Weavr goes on trying for 14 days in all. After that the same sign says that it does not try any more |

In a team the one who is furthest behind decides: if four of five have it, there are not two ticks yet. Whoever left the team does not count. Weavr does not show who has it and who does not.

Where you or a teammate have to do something, that stands in words beside the sign, for example that Weavr is old there. A message that was refused has only words. So has every message while the local service is from before the signs.

### Tell that I read

When you open a room and its window is in front, your computer tells the computers of those who wrote there that you have read it. A notification, the number in the list or a command that ran by itself do not count as reading. The word goes encrypted, like a message.

If you do not want that, turn off **Tell that I read** in **Settings** → **Team**. It works both ways:

- Nobody hears any more that you read something. Their message then stays at two ticks, and nothing says why.
- You do not see it of others either.

It holds at once, for this computer and for the phones that read through it, so set it at each of your computers. What you read while it is off is not told later. What was told before stays told.

## How a message travels

Weavr encrypts a message on the computer where it is written, for the computers of the people who are to read it and for your own other computers. Each computer makes a key for this by itself: there is nothing to set up. A phone or a browser shows and writes messages through your own computer, so it needs no key.

> Nobody outside the project has reviewed this encryption. So assume that the server could read what passes through it, and **put no passwords or keys into a message.** What the server learns is on the page [what the server sees](what-the-server-sees.md).

### What "not encrypted" means

Versions of Weavr from before this do not know the encryption. So that everybody has time to update, what is not encrypted still goes for two weeks after the first version that encrypts.

| You see | It means |
| --- | --- |
| **Not encrypted for mert**, at the field where you write | Weavr is old at mert's computer, or cannot keep a key there. What you write goes to mert as before |
| **not encrypted**, at a message | It came to you that way. A command in it never runs by itself |
| mert wrote something that was not encrypted, and it is not shown | mert's key is known already, and this came without. Mostly mert wrote it at a second computer that has an old Weavr. Update it there |

**After the last day** a message that is not encrypted is neither sent nor shown. Yours waits until Weavr is updated there, for 14 days at most. The day stands in the program, and no setting moves it.

**A computer with Linux** keeps its key in the keyring of the desktop, if there is one, as in GNOME. While the keyring is locked, messages wait. GNOME Keyring, KWallet with its Secret Service and KeePassXC are such keyrings; only GNOME's was tried with Weavr. After you installed one, log in once more. Where there is none, such as on a server, no key is kept: until the last day everything there goes on as before, and afterwards no message comes there or leaves it. That concerns you if you read messages on a phone through such a computer.

### A teammate has a new computer

The first time your computer hears of a teammate, it takes the computers and keys that the server names, and remembers them. A computer that comes later is not taken by itself. It gets no messages, and what is written there is not shown to you. A line above the messages says so:

- **elif has another computer that you know.** Then elif confirms the new one there, and you have nothing to do. If elif does not have that computer any more, elif takes it out of the account first. After that the line has the button for you, as below.
- **elif has no other.** The line says that somebody writes as elif from a new computer. Call elif and ask. If it is true, press **It is elif**. Or press **Compare by a code**, which is surer: with the press your computer takes the key that the server names, with the code the one that you two compared.

You see the same line when Weavr is updated at a computer only after the last day.

Does a line say that a key is not the one you know, or that something came in elif's name that elif's computer did not send? Then tell elif, and not in Weavr.

### Your own new computer

1. Log in there. Open the messages and press **Show the code**.
2. At one of your earlier computers Weavr asks whether the new one is yours. Press **Yes, type its code** and type the 16 letters and digits.

From then on messages go to the new one too, and your teammates' computers hear that it is yours. If it is not yours, press **Log it out**.

On the first day your computer takes your own other computers as the server names them, too. For two weeks a line names each of them: they get your messages. If one is not yours, log it out.

A computer without the app joins with a command, in a terminal outside Weavr: `weavr devices code` shows its code. At an earlier computer you can type it with `weavr devices confirm "Laptop"` as well.

### You reinstalled your computer, or the old one is gone

Then you log in anew, and for Weavr that is a new computer. The old one still stands in your account, but nobody can type a code there any more. As long as it stands there, your teammates cannot confirm the new one, and what you write waits.

1. Take the old one out of your account: in the app under **Settings** → **Team**, or with `weavr devices remove "Desktop"` in a terminal outside Weavr. Look at the name twice: take out the old one, not the one you sit at.
2. Tell your teammates, on a call. At each of them a line now says that somebody writes as you from a new computer. They press **It is …** with your name.

What you wrote meanwhile then comes by itself, if it is not older than 14 days.

### Compare with a teammate

Whoever wants to be sure compares once. Under **Settings** → **Team** stand the computers of your teammates, and how each of them came to be known.

1. Call your teammate. Do not send the code in Weavr or in another chat.
2. One of you presses **Show a code here** and reads it out. The other one presses **Type the code here** and types it.

The code works once, for five minutes and at most five tries. After that each of the two computers knows the other one by what the two of you compared.

As commands, in a terminal outside Weavr:

```sh
weavr team computers
weavr team compare @elif
weavr team compare @elif --enter
weavr team confirm @elif
```

The first lists the computers of the team and how each is known here. The second shows a code, the third takes the one that is read out to you. The last says, as **It is elif** does, that a new computer is really theirs: ask them first.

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
- The sign 🔓 before a message says that it was not encrypted. Behind the name of a room it says that what you write there would go that way.
- Below your own messages stand the same signs as at the computer. A press on one says what it means.
- What you see there counts as read. **Tell that I read** at the computer decides whether its writer hears of it.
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

Turn **Runs by itself** on at the command. It needs a certain terminal, not the one in front. The first call from each computer still shows you a card. Once you have pressed **Give it to the agent** there, the next messages from that computer that call the command go to the agent without a card, as soon as the agent is free. A message that reaches you more than an hour after it was written always shows the card: what it asks for may no longer fit. A notice says who called it and where it went, and so does the message.

> Know what you allow: anybody in your teams who writes this command to you starts work on your computer. You have not read the message then, and the agent works with the permissions it has in that terminal.

You are asked with a card as before:

- if you never gave the agent a command from that computer
- if the message was **not encrypted**
- if the terminal is shared live with somebody, or Weavr cannot tell
- if the terminal is not open or has no agent
- if the file with the instructions is gone
- after 10 commands in an hour, all of them counted together
- if the agent was not free for ten minutes
- for messages that came while the app was closed

Teammates see only the name of a command, not its file and not its terminal. They see the instructions if you give them the command.

### Give a command to the team

If everybody is to have the same `/review`, nobody has to copy files about. Under **Team commands** choose **Give it to the team** at your command. You see the whole text that goes, and after your press it stands in the room of the team.

- **Do not put passwords, keys or private paths into it.** Everybody in the team gets the whole text.
- Files that the text names do not go with it. Weavr says so if it finds some.
- It goes as up to four messages, with the same encryption and the same waiting as every message. Together they hold 30 KB of text.
- If you change the instructions, or somebody joins the team later, give the command again.

Your teammates see a card: "deniz gave the team /review."

### Turn on a command from a teammate

1. Choose **Read and turn on** at the card.
2. Read the text to its end. Your agent will follow it with the permissions that it has in your terminal.
3. Choose which terminal gets it, and whether your **Teammates see its name**.
4. Press **Turn it on**.

From then on it works like a command of your own, with three differences:

- **It never runs by itself.** You decide at a card each time.
- You cannot change its text. If its maker changes it, a new card says so, and **the text that you turned on works until you say yes to the new one**.
- It answers only to messages of the team it came from.

You have one command of a name. If you have a `/review` already, rename or remove it first, or choose **Make it my own**: that makes a copy under another name, which is yours to change.

In an earlier version of Weavr, on a phone and in a browser the command stands there as an ordinary message with its text.

## Next

- [Questions and answers](questions.md)
- [What the server sees](what-the-server-sees.md)
