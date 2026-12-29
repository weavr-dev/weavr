# How this wiki is kept

The text of the wiki that weavr.dev shows. It is for people who **use** Weavr or write mods. Rules for developing Weavr are in [`docs/kb/`](../kb/), not here. Everything else in this repository is in English; the pages in `tr/` are translations for users, like the message catalogs.

| File | What it is |
| --- | --- |
| `en/` | The pages in English |
| `tr/` | The same pages in Turkish, under the same file names |
| [`index.md`](index.md) | The order and the groups |
| [`pictures.md`](pictures.md) | Pictures that are still to be taken |
| [`sources.md`](sources.md) | For every page: which file and line of the program says so |
| `check/` | The check, the list behind `sources.md`, the help texts and the examples it compares with |

## Correct something

1. Change the page in `en/`.
2. Change the same place in `tr/`. A page whose two languages say different things is a mistake. If you do not know one of them, say so in the pull request; somebody else adds it.
3. Run the check, see below.
4. Open a pull request.

A typing error in one language needs only that language.

## The header of a page

```text
---
title: Teams
summary: Create a team, invite people, what the roles may do, and what happens when somebody leaves.
order: 14
group: Together
---
```

| Field | Rule |
| --- | --- |
| `title` | The same words as the first heading of the page |
| `summary` | One sentence or two. The site and search engines show it. No colon followed by a space, because the header is YAML |
| `order` | A number that no other page has; the same in both languages |
| `group` | One of the seven: Start, Use, From elsewhere, In the terminal, Together, Make it yours, Safety and help. In Turkish: Başlangıç, Kullanım, Başka yerden, Terminalde, Birlikte, Kendine göre, Güvenlik ve yardım |

A new page needs a file in both languages and a row in `index.md`. Number 23 is kept for "Pull requests and triggers".

## How to write

- What the reader wants to do comes first. Short sentences, no advertising.
- **The app first,** then the browser, then the command line: in the order of the pages, within a page, and for its first picture. Only what the app does. A page that somebody on Linux or macOS meets early says at its top where they go on.
- **Only what is released.** What is planned is not described as if it were there.
- Check every sentence in the program, not in a specification: a specification says what is meant, the program says what is.
- Names of buttons and settings are written **bold**, exactly as in the message catalogs: `apps/weavr/messages/` here, `locales/` in the repository `weavr-app`. In Turkish the text of the same key.
- Address the reader as "you", in Turkish as "sen".
- Link to other pages by file name (`teams.md`), without a heading (`#…`), because headings differ between the languages. Links to anything outside the wiki are whole addresses, so that they work in the repository and on the site.
- Only these forms: headings, paragraphs, lists, tables, code, notes (`>`), bold and leaning words, links, and a picture on a line of its own (PNG, at most 4000 × 4000 and 1 MB). weavr.dev cannot show HTML, footnotes or struck words, and shows no new version of the wiki while one is in it. The check names the file and the line.
- The name of a file is the address of its page, so it stays when the title changes: small letters, digits and `-`.
- A picture that is still missing is a comment, `<!-- picture: what it shows -->`, and has a section in `pictures.md`.
- Examples use the project `shop` and the made-up people deniz and elif.
- Never: real names, accounts, paths or output of a computer; keys; anything about how the server is run; a weakness that is not public. For a weakness use [private reporting](https://github.com/weavr-dev/weavr/security).

## Check

Python 3 is enough. The first of these runs on every pull request. From the folder `docs/wiki`:

```sh
python check/check.py
python check/check.py --online
python check/check.py --core <weavr> --app <weavr-app>
```

The first looks at headers, links between pages, forms that weavr.dev cannot show, the same headings, tables, code and commands in both languages, every command and option against the help of the program, and the examples. The second also asks every address on the web. The third also compares the names of buttons and the tables of keys with the two repositories. It ends with 1 if something is wrong. Lines with `look:` are for a person to judge: text in bold that is no label of the program.

`check/markdown.py` is the file that draws the pages on weavr.dev, byte for byte. A form that it does not know is therefore wrong here too. It changes only together with weavr.dev. After changing the check, run `python check/test-check.py`.

When a new version changes commands, renew `check/help/en.txt` and `check/help/tr.txt`: the output of `--help` of every command, each after a line `##### weavr <command>`.

`sources.md` is made, not written:

```sh
python check/sources.py --core <weavr> --app <weavr-app>
```

It reads `check/sources.txt`, whose first line names the commits, and says which places it no longer finds. Those pages have to be read again. The lines are right for those commits only.

The example of the page "Write your first mod" runs without the app, with Node:

```sh
node check/example/try.js
```
