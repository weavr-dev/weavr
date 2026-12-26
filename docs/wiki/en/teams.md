---
title: Teams
summary: Create a team, invite people, what the roles may do, and what happens when somebody leaves.
order: 13
group: Together
---

# Teams

In a team you can share terminals with each other, ask each other's agents and write messages. **Being in a team shares nothing by itself.** Everyone decides for their own terminals: see [sharing](sharing.md).

You need an [account](account.md) first.

## Start a team

- **App:** **Settings** → **Team** → **Create a team…**
- **Terminal interface:** `Ctrl+B`, then `t`.
- **Command**, in a terminal outside Weavr:

  ```sh
  weavr team create "Shop"
  ```

You are its owner.

## Invite somebody

```sh
weavr team invite @elif
```

Or **Invite a teammate…** in the app and in the terminal interface. Write the person's GitHub name. You get a link; send it to them yourself. It works once, for that person only, and for a limited time.

If you do not know the name:

```sh
weavr team invite --open
```

This link works once for **whoever uses it first**. Send it only where nobody else can read it.

Look at invitations that nobody has used, and cancel one:

```sh
weavr team invites
weavr team uninvite <ID>
```

## Join

Give Weavr the link that you were sent, or the code in it:

```sh
weavr team join <CODE>
```

In the app: **Settings** → **Team** → **Join with an invite…**

## What the roles may do

| | Owner | Admin | Member |
| --- | --- | --- | --- |
| See the members | Yes | Yes | Yes |
| Invite, and cancel invitations | Yes | Yes | No |
| Remove a member | Yes | Yes, but no owner | No |
| Change a role | Yes | No | No |
| Rename or delete the team | Yes | No | No |
| Make somebody else the owner | Yes | No | No |

A role is only about managing the team. **An owner or admin cannot see your terminals** unless you share them.

```sh
weavr team members
weavr team role @elif admin
```

## Several teams

You can be in more than one. One of them is the active one: commands and windows are about that team.

```sh
weavr teams
weavr team use Shop
```

For one command you can name another team with `--team`.

## Leave, remove, delete

| Command | What happens |
| --- | --- |
| `weavr team leave` | You leave. What you shared there and what was shared with you ends |
| `weavr team remove @elif` | The same, for somebody else |
| `weavr team transfer @elif` | Elif becomes the owner, and you stay as admin |
| `weavr team delete` | The team is gone for everyone. You have to type its name |

The only owner cannot leave. Hand the team over first, or delete it.

Answers that somebody has already received cannot be taken back.

## Next

- [Sharing](sharing.md)
- [Questions and answers](questions.md)
- [Messages in the team](team-messages.md)
