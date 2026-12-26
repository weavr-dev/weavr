---
title: Account and login
summary: What an account is for, how to log in and out, how to change the user, and how to manage your computers.
order: 12
group: Together
---

# Account and login

You need no account for your own terminals and agents. An account is for two things:

- [working with a team](teams.md)
- [your terminals in your own browser](browser.md)

Logging in shares nothing by itself.

## Log in

You log in with GitHub. Weavr never asks for your GitHub password.

- **App:** **Settings** → **Team** → **Log in with GitHub**.
- **Terminal interface:** `Ctrl+B`, then `t`, then **Connect with GitHub**.
- **Command**, in a terminal outside Weavr:

  ```sh
  weavr login
  ```

Weavr shows an address and a code. Open the address in your browser, enter the code and confirm. The computer is then in your account, with a name that you can change.

<!-- picture: The code to enter at GitHub, on the Team page of the app -->

Is everything connected?

```sh
weavr whoami
weavr status
```

If the connection breaks, only the team is out of reach. Your terminals are not affected.

## Log out

- **App:** **Settings** → **Team** → **Log out**.
- **Command**, in a terminal outside Weavr:

  ```sh
  weavr logout
  ```

This computer leaves the account. Everything you share from it ends, and so does remote access with the browsers you paired. Your terminals go on.

## Change the user

Do you use two GitHub accounts, or does another person take over the computer? Choose **Change user…** on the **Team** page of the app, or in the team window of the terminal interface.

The account that is logged in stays until the other one is confirmed. If you stop on the way, nothing has changed.

| Ends on this computer | Stays |
| --- | --- |
| Everything you share with teammates | Terminals and agents |
| Open questions, theirs and the answers to yours | Workspaces and settings |
| Remote access, with the browsers you paired | Team commands, messages and earlier questions |

Messages and earlier questions belong to the account they came with. They are shown again when that account is logged in here again.

GitHub confirms with the account that your browser is logged in with. If that is the wrong one, first go to github.com, click your picture, then "Switch account" and "Add account". Or open the page in a private window.

With the command it takes two steps: `weavr logout`, then `weavr login`.

## Your computers

Every computer on which you log in stands in your account.

```sh
weavr devices
weavr devices rename office office-pc
weavr devices remove old-laptop
```

Remove a computer that you lost or no longer use. It is disconnected at once, and what was shared from it ends. You can do this from any of your computers, or in your browser at app.weavr.dev.

## Next

- [Teams](teams.md)
- [What the server sees](what-the-server-sees.md)
