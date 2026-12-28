# Plan: Naming a pull request or an issue while writing to the team (`conversation-7`)

> Spec: [`conversation-7`](../specs/2026-12-28-conversation-7.md) · Date: 2026-12-28 · Status: 🟡 delegated approval

All of it is in `weavr-app`; service, protocol and server do not change.

1. **One's own commands** (`conversation-5` v1.1, `conversation-4` v1.2). First red test: nobody else shows a command, and `/` offers one's own.
2. **Numbers.** One pull request, in this order:
   - Without a window: the notation read and written, its address, the filter, git's settings, GitHub's answer. First red tests: AC-2, AC-7, AC-8, AC-9.
   - Asking: which repositories, which login, how often, and what is said when nothing comes, with a stand-in for `gh`. First red tests: AC-3, AC-4, AC-5.
   - On the screen: the list, the pressable number, the actions, small sizes and the screen reader. First red tests: AC-1, AC-6, AC-10, AC-11.

Going back: revert the pull request. Messages keep the notation as text.
