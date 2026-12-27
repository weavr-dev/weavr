---
title: Sharing
summary: What each choice allows, what it risks, for how long it lasts, and how to take it back.
order: 15
group: Together
---

# Sharing

Nobody in your team sees anything of your computer until you share it. When you share, you choose four things: **what**, **with whom**, **what they may do** and **for how long**.

You need an [account](account.md) and a [team](teams.md).

## Share a terminal

- **App:** right click the terminal and choose **Share…**, or press `Ctrl+Shift+S` in it.
- **Terminal interface:** `Ctrl+B`, then `S`.
- **Command**, in a terminal outside Weavr:

  ```sh
  weavr grant @elif api --ask --duration 2h
  ```

Before anything is shared, Weavr shows in words what the other person will be able to do and what not. Read it to the end.

![The window for sharing: with whom, what, for how long, and what they can and cannot do](../pictures/share-a-terminal-en.png)

## What they may do

| Choice | They can | They cannot |
| --- | --- | --- |
| **only see it and its state** | See its name, and whether its agent is busy | Ask anything |
| **see it and ask its agent** | Also ask questions, which the agent in that terminal answers | Type, or watch the screen |

As a command: `--ask` is the second row. `--capability` gives exactly one thing: `discover`, `status` or `ask`.

Whatever you choose, nobody can type in your terminal, watch its screen, or open your files directly.

### What asking can still lead to

A question is given to the agent that is open in that terminal. **It works with the permissions you gave it there.** So an answer can contain what the agent can read: code, file names, settings. And a question can lead the agent to use a tool.

So:

- Share the terminal of the project the person may know, not every terminal.
- Do not let people ask an agent that runs without asking you for permissions.
- Leave the approval on, as described next.

## What you approve

| **You approve** | What happens | Think of |
| --- | --- | --- |
| **each question** (the usual choice) | You say yes to each question. The answer then goes back by itself | You do not see the answer before it leaves |
| **each question and each answer** | You are asked twice | The most careful choice |
| **each answer** | Questions go to your agent without you. You read each answer first | A question can lead your agent to use a tool before you have read it |
| **nothing** | Questions and answers go without you | The answers leave before you have seen them. Only for people and projects where that is fine |

As a command: `--approve` with `questions`, `both`, `answers` or `nothing`.

Two limits always hold. Without your yes, at most 30 questions an hour reach your agent. And an answer that Weavr could only read from the screen always waits for you, because it may hold too many or too few lines.

## With whom

A teammate, or everyone in the team. **Everyone includes whoever joins the team later.**

```sh
weavr grant everyone api --capability status --duration 7d
```

## One terminal, a workspace, or the computer

| What | It reaches |
| --- | --- |
| One terminal | Only this one |
| **All of** a workspace | Every terminal in that folder, **also ones you open later** |
| **This computer** | Every terminal here, also ones you open later, with their names |

```sh
weavr grant @elif --workspace --ask --duration 4h
```

A workspace share follows the folder in which a terminal runs, not the place where it stands in your list.

## For how long

15 minutes, 1 hour, 4 hours, 1 day, 1 week, or until you take it back. As a command any time up to 365 days, such as `30m` or `7d`, or `unlimited`. One hour is the usual choice.

A share without an end is easy to forget. Look at your list from time to time.

## See and take back

A terminal that a teammate can reach has a sign: `●` in the terminal interface, and the word "shared" in the app.

In the app, right click the terminal, in the list or in its pane, and choose **End sharing**, below **Share…**. It ends every share of that one terminal at once, without a question. The menu of a tab has it too. If the tab has several terminals, there is a row for each shared one, with its name.

- **A wider share still reaches it** in that row: you also share its workspace or the whole computer. That goes on.
- No such row: the terminal is not shared by itself.

Everything you share stands under **Settings** → **Team**. Press **End it** beside a share to take it back. As commands:

```sh
weavr grants
weavr revoke @elif api
weavr revoke --all --everything
```

The first lists what you share and what is shared with you. The second takes one share back. The third ends what you shared as "everything on this computer", with everyone.

It works at once. Answers that were already sent cannot be taken back.

These also end shares: logging out, and leaving the team. While [another account](account.md) is active on this computer, they pause.

## Next

- [Questions and answers](questions.md)
- [What the server sees](what-the-server-sees.md)
