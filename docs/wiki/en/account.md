---
title: Account and login
summary: What an account is for, how to log in and out, how to use several accounts, and how to manage your computers.
order: 13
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

![The code to enter at GitHub, on the Team page of the app](../pictures/login-code-en.png)

Is everything connected? The app says so at the bottom left: **Team, online**. As commands:

```sh
weavr whoami
weavr status
```

**On Linux** a login outlasts a restart of the computer if your desktop has a keyring, as GNOME does. The keyring usually opens when you log in to the desktop, and Weavr waits for it ([if it stays locked](troubleshooting.md)). Where there is none, such as on a server, a login lasts until the restart: log in once more then, with the same command. Your terminals do not need it.

If the connection breaks, only the team is out of reach. Your terminals are not affected.

## Log out

- **App:** **Settings** → **Team** → **Log out**.
- **Command**, in a terminal outside Weavr:

  ```sh
  weavr logout
  ```

This computer leaves the account. Everything you share from it ends, and so does remote access with the browsers you paired. Your terminals go on.

If other accounts are kept on this computer, they stay. `weavr logout --all` logs out of all of them.

## Several accounts on one computer

Do you use two GitHub accounts? Both can stay on this computer, up to five in all. One of them is active. You go from one to the other without GitHub and without a code.

1. **Add the second one**, once. App: **Settings** → **Team** → **Add another account…**. Terminal interface: `Ctrl+B`, then `t`, then the same words. Confirm the login. The new account is active then, and the first one stays.
2. **Switch** whenever you like:
   - **App:** **Settings** → **Team**, then **Switch** beside the account.
   - **Terminal interface:** `Ctrl+B`, then `t`, then **Go on as @deniz**.
   - **Command**, in a terminal outside Weavr:

     ```sh
     weavr accounts
     weavr account use deniz
     ```

While another account is active, your computer is offline for the teammates of the first one:

| Waits until you are back | Goes on | Ends |
| --- | --- | --- |
| What you share, though its time runs on | Terminals and agents | A terminal that you share live |
| Open questions and messages | Workspaces and settings | The connection of a browser |

Remote access goes off with every change and does not come back by itself. The browsers you paired are remembered, so turning it on again is enough.

If a browser is connected or a terminal is shared live, Weavr asks before it ends that. If the server no longer accepts this computer for an account, for example because you removed it there, Weavr leads you to the login.

To take an account off this computer, choose **Remove @deniz from this computer…**; in the app that is the ✕ beside it. What you shared with it from here ends. The account itself stays.

GitHub confirms a login with the account that your browser is logged in with. If that is the wrong one, first go to github.com, click your picture, then "Switch account" and "Add account". Or open the page in a private window.

Does another person take over the computer? Then do not switch, log out of all of them with `weavr logout --all`: whoever uses this computer can go on with every account that is kept on it.

## Your computers

Every computer on which you log in stands in your account. You find them in your browser at app.weavr.dev. As commands:

```sh
weavr devices
weavr devices rename office office-pc
weavr devices remove old-laptop
```

Remove a computer that you lost or no longer use. It is disconnected at once, and what was shared from it ends. You can do this in your browser, or from any of your computers.

## Next

- [Teams](teams.md)
- [What the server sees](what-the-server-sees.md)
