---
title: Publish a mod or a theme
summary: Put it into a public repository with the right topic, and it appears in the gallery by itself.
order: 22
group: Make it yours
---

# Publish a mod or a theme

You need nobody's permission. Two things make your work appear in the gallery, in the app and on [weavr.dev/mods.html](https://weavr.dev/mods.html).

## 1. A public repository

Put the files into a **public** repository on GitHub. `mod.json` or `design.json` has to be **at its root**, not in a folder:

```text
long-wait/
├── mod.json
├── main.js
├── README.md
└── LICENSE
```

## 2. The topic

On the page of the repository press the wheel beside **About** and add the topic:

| What it is | Topic |
| --- | --- |
| A mod | `weavr-mod` |
| A theme | `weavr-theme` |

The list is made again from time to time, so it takes a while, usually a few hours. A fork or an archived repository is not listed. Weavr can take something off the list.

## What people see

- from your file: `name`, `about`, `version`, and what a mod may do
- from GitHub: the name of your account, the repository, its stars, its licence and the day of the last change
- whether somebody at Weavr has looked at this version. **Usually nobody has**, and the app says so

The `author` in your file is not shown there, because anybody can write any name.

Good entries have:

- an `about` that says what one gets, not how it is made
- a README that shows a picture
- a licence
- as few permissions as possible

Before you publish, look for things that should not be public: paths of your computer, names of customers, keys.

## Try it as others will

1. In the app: **Settings** → **Mods and themes** → **Installed**. At the end write the address, `owner/repository`, and press **Install**.
2. Your own copy has the same `id`. Weavr asks before it replaces it.

This also works before the repository has the topic, and with a tag or a branch: `owner/repository@next`.

## A new version

Push to the repository. People get one certain commit, the one in the list. When you push another, they are offered it, whatever `version` says, and nothing is replaced until they press **Update**. Still, raise the `version`: people read it.

What the mod kept and its settings stay. If the new version asks for more permissions, it stays off until people agree.

## The same id twice

Your `id` is yours only in your own repository. Somebody else can use the same one. Then people see both, each with its owner.

## Take it away

Remove the topic, or make the repository private. It leaves the list the next time that is made. Copies that people installed stay on their computers.

## Next

- [Reference for mods](mod-reference.md)
