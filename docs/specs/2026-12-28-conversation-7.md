# Spec: Naming a pull request or an issue while writing to the team (`conversation-7`)

> Version: v1 · Slice: 7/? · Date: 2026-12-28 · Status: 🟡 asked for by the founder (2026-12-28); details under delegated approval · Module: `conversation` (surface: desktop app)
> Based on: WR-ARC-02, WR-SEC-03, WR-SEC-06, WR-SEC-07, WR-UI-05, WR-UI-09, ADR-0010

## 1. Problem and goal

"Could you look at the one about the prices?" sends its reader to GitHub to search. A number alone does not say in which repository, and is typed from memory.

Goal: whoever types `#` sees the open pull requests and issues of the projects they work in, narrows them by typing, and picks one. Whoever reads the message is there with one press.

**Out of scope.** Closed ones, other services than github.com, changing anything at GitHub, showing in a message how a pull request stands.

## 2. Boundary

| # | What crosses | From → to | Shape |
| --- | --- | --- | --- |
| G-1 | Open pull requests and issues | GitHub → `gh` on this computer → surface | Query, read-only |
| G-2 | Which one is meant | Writer → readers | A few characters in the text of a message (`talk`), which stays as it is |
| G-3 | A press on it | Reader → their own browser | An address the reader's app builds itself |

The login of Weavr at GitHub has no right to repositories and gets none. The list comes from `gh`, GitHub's own program, which its owner logged in for themselves, as for the mods. Weavr's service and server take no part and learn nothing new. No new concept: a number in a message is text.

## 3. Behaviour

### 3.1 While writing

| # | Behaviour |
| --- | --- |
| N-1 | `#` at the beginning of a word opens the open pull requests and issues, the newest first. A button below the field does the same. Keys, mouse and Escape are those of the other lists (W-4 of [`conversation-5`](2026-12-26-conversation-5.md)) |
| N-2 | Digits leave the numbers that begin with them, an equal one first. Letters leave the titles that have a word beginning with them; `-` stands between several words, because a space ends the list. Fifty rows are drawn at most; typing brings the others |
| N-3 | A row has a sign for pull request, draft or issue, the number, the title, who opened it, and the repository. A screen reader says all of it |
| N-4 | **Which repositories.** Those that git's settings in the folders of the workspaces name as a remote at github.com: first the workspace in front, then the others in the order of the column; in each `origin`, then `upstream`, then the rest. Five at most. Of each the newest 50 pull requests and 50 issues. No program is started to find them |
| N-5 | **Which login.** The one Weavr is logged in with, if `gh` has it, otherwise the one that is active in `gh`. The list says which. Nothing is switched |
| N-6 | GitHub is asked while the list is open and what is known is older than a minute, never for a key. Meanwhile the earlier list stays. After a failure it is asked again after 15 seconds at the earliest. Another account begins anew, and other workspaces are asked about at once |
| N-7 | Instead of an empty list it says what is missing: `gh` is not installed, `gh` has no login, GitHub does not answer, no workspace belongs to a repository at github.com, or nothing is open. If only some repositories do not answer, the others are listed and one line names the first that is missing |

### 3.2 What is written and what is read

| # | Behaviour |
| --- | --- |
| M-1 | A pick writes GitHub's own notation with a space after it: `example/shop#123`. It means the same on every computer and at GitHub, and an older app shows it as text |
| M-2 | **Only this is sent.** Title, author and state are not: a reader may have no right to them. The notation does tell the room that a repository of this name exists, also a private one. Whoever does not want that does not pick it |
| M-3 | A reader sees `shop#123`, set off as something to press; pointing at it shows the whole name. Written by hand it is the same |
| M-4 | A press opens `https://github.com/example/shop/issues/123`, which GitHub leads on to the pull request if it is one. The address is built from the three parts, never taken from the text |
| M-5 | It counts only as a word of its own and if each part is what GitHub allows: an owner of up to 39 letters, digits, `-` and `_`, a repository of up to 100 letters, digits, `-`, `_` and `.` that is not `.` or `..`, and a number from 1 of up to 10 digits. Everything else stays plain text |
| M-6 | Among the actions of the message, for the first three in it: open it at GitHub, and copy its address. An agent gets it as it gets every message, with the notation in the quoted text (3.4 of [`conversation-4`](2026-12-25-conversation-4.md)). Nothing else |

### 3.3 What GitHub says is data

Titles and logins were written by anybody. They are shown on one line, without control characters and signs that turn the direction of writing, and cut at 200 characters. They are kept in memory only, and reach no message, no agent, no log and no notification. A row whose number, login or kind has not the right shape is left out.

## 4. Decisions (🟡)

| Id | Decision |
| --- | --- |
| D-1 | `gh`, not a right for Weavr: a login that could read all private repositories is too much for a list |
| D-2 | The notation, not an address: it is short, readable in every app, and names what is sent |
| D-3 | Shortened to `shop#123` for the reader although two owners can have a `shop`: the whole name is in the hint, in the actions, and in the line that says what is opened |
| D-4 | No look at GitHub for the reader: a message would otherwise make their computer ask for something its writer chose |
| D-5 | Five repositories and one minute: enough for the projects somebody works in, and few enough to ask at once |

## 5. Acceptance

AC-1 `#`, digits and words narrow the list as in N-2, and in `me#1`, `a/b#1` or `##` no list opens · AC-2 a pick is what a reader's app recognises, for every allowed name · AC-3 ten keys ask GitHub once · AC-4 each case of N-7 has its line, and Enter then sends as ever · AC-5 the login of Weavr is used in the spelling of `gh`, another one only if it is missing, and the list names it · AC-6 no title is in what is sent, nor in the line for an agent · AC-7 the address begins with `https://github.com/` whatever the text has in it, and what breaks M-5 is not pressable · AC-8 a title with control characters, signs of direction, line breaks or 10,000 characters is one short line · AC-9 remotes in all forms git writes for github.com are found, also in a worktree, and those of other hosts are not · AC-10 list, lines and message fit where the messages stand narrow or low at a side, in both languages · AC-11 everything can be done without a mouse

## 6. Known gaps

- Older ones than the newest 50 of a kind are not in the list; their notation can be written by hand.
- A remote that names github.com by an alias of the SSH settings is not found.
- The command line, the terminal interface and the browser show no messages yet.
