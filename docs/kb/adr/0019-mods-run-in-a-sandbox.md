# ADR-0019: Mods run inside the app, in a sandbox, with permissions their owner sees

- **Status:** Accepted · amended by: ADR-0024 (the app tells the local service the names of mods of the gallery that are on, for the daily count; a mod itself still sends it nothing)
- **Date:** 2026-12-25
- **Decided by:** Founder, for the goal ("people should be able to build their own things here and bring them into the app", translated) and, on 2026-12-25, for bringing it in with its new dependency; the way under delegated approval
- **Related:** ADR-0006, ADR-0014, WR-ARC-02, WR-SEC-03, WR-SEC-04, WR-SEC-06, WR-SEC-07, `mods-1`, `mods-2`, `mods-3`, `mods-4`

## Context

People want to shape Weavr themselves: another look, a panel of their own, news from a service they use. Whoever installs such an addition runs code by somebody they do not know, on a computer with their projects and agents on it. The app acts as its owner towards the local service, so code inside the app that could send any request could also share terminals, release answers and turn on remote access.

## Options

1. **An addition is a program of its own** that talks to the local service. Any language works, and a crash stays outside. But a program can do everything its user can. A list of permissions would only describe what it asks Weavr for, and a person would read it as protection.
2. **Scripts in the app with full access.** The most freedom for authors. "Read the code first" is then the only protection, and hardly anybody does.
3. **Scripts in the app, in an engine that has nothing but what Weavr hands it.** Fewer possibilities at first; every door is one Weavr built, named and can close.

## Decision

Option 3.

- A **mod** is a folder with a manifest and JavaScript. It runs in an embedded engine (QuickJS through the `rquickjs` crate, MIT) in a thread of its own, with limits on time, memory and depth. The engine has no files, no network, no programs and no modules besides the mod's own.
- Everything beyond that is a permission in the manifest. The owner sees them one by one, in words, before the mod is turned on. A version that asks for more stays off until its owner agrees again.
- **A mod never sends a request to the local service.** It gets a view of the terminals that can only be read, and may run commands from a short list, all of which only show something or open the place where a person decides. What moves the owner around the app works only right after the owner pressed something in that mod.
- **Text a mod wants to give to an agent is shown to the owner first.** The owner can choose, per mod, that this is not asked again.
- **A mod may have an agent started, with a permission of its own** (✅ 2026-12-26, decided by: founder: triggers that start an agent, without asking only where that is allowed for that very mod; the way under delegated approval, `mods-3`). The mod names an agent that Weavr knows, a workspace that Weavr lists, and a task; no program, no model and no option. The app shows this first too, and the owner can choose otherwise per mod, apart from the choice about lines. It is the app that sends the request to the local service, after its own checks.
- **What goes unseen stays small and can be read afterwards** (🟡, `mods-3`). It is shown first all the same where somebody else could see the result; it waits while the agent answers a teammate or waits for its owner; it is counted for all mods together; and the owner has a list of what each mod did. What the app cannot find out counts as the case in which it asks or waits. The app holds these rules, because the local service does not know mods.
- **Running a program is a permission of another kind** and is shown so: the program can do everything its user can. The names of the programs are listed in the manifest.
- A **design** describes how the whole window looks and which mods stand where. It is data only and cannot do anything.

"Plugin" and "mod" are the same thing. The word is mod.

## Consequences

- One new dependency. It is C code, compiled into the app; `unsafe_code = "forbid"` still holds for ours. A flaw in the engine is a flaw in the app, so its versions are followed.
- What mods can do is an interface with a version (`format`), and is kept as carefully as the local channel.
- The local service and the terminal interface know nothing of mods. Whoever wants something that runs without the app needs another slice.
- **The gallery is open to everybody** (✅ 2026-12-26, decided by: founder; the way under delegated approval): it lists what people publish in repositories of their own, and nobody at Weavr has to look at it first. So the list protects nobody. What protects is the sandbox and the window in which the owner reads what a mod may do.
- **An agent can be led by words that strangers wrote,** also when the mod itself uses only its owner's words: the agent reads what it is sent to. No check in Weavr can tell. The words beside the switch say so, and the questions that the tool asks before it changes something stay on (threat 19 in `60`).
- The other way remains open: a program of its own can still be given a narrow channel later, with a plain warning.
