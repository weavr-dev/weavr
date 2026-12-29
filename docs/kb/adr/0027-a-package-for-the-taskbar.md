# ADR-0027: A package of its own for the calls to the taskbar

- **Status:** Proposed
- **Date:** 2026-12-29
- **Decided by:** Waiting for the founder
- **Related:** WR-RS-08, ADR-0007, ADR-0008, ADR-0019, `arrange-7`

## Context

The founder wants the icon in the taskbar to say that agents work, that one waits, and how many have finished (`arrange-7`). Windows offers this through the interface `ITaskbarList3` alone. The crate `windows`, which the app uses already, marks every call of that interface as unsafe. The toolkit of the window has nothing for it, and none of our dependencies wraps it. Windows has a newer interface for a number on the icon. By Microsoft's description it needs an app with a package identity, which ours is not, and it has no strip.

The whole workspace of the app sets `unsafe_code = "forbid"`, and ADR-0019 states that this holds for the app in which mods run. `forbid` cannot be lifted for one file: it has to become `deny` first.

What would be unsafe, all of it on a thread of its own:

| Calls | What can go wrong |
| --- | --- |
| `CoInitializeEx`, `CoUninitialize`, `CoCreateInstance` | Ending more often than beginning; using the object on another thread |
| `ITaskbarList3`: `HrInit`, `SetProgressState`, `SetProgressValue`, `SetOverlayIcon` | A window that is gone. Windows answers with an error; it reads nothing of ours but the words, which live until the call returns |
| `CreateIconFromResourceEx`, `DestroyIcon` | A picture with wrong lengths, or one that is destroyed twice. The picture is drawn by us, never by a mod or a file; Windows makes a copy of its own, so it is destroyed right after the call |
| `FindWindowW` for the taskbar | Nothing: it is asked whether the taskbar is still the same one after it was started again |

Listening for the message with which Windows announces a new taskbar would need a function of ours inside the window of the toolkit. That is more unsafe code in a worse place, and is not proposed.

macOS needs no unsafe code: the label of the Dock icon is set with `objc2-app-kit`, which the toolkit builds already.

## Options

1. **A package `crates/taskbar`** with one safe function, "this window has this look". It has `unsafe_code = "deny"` and one file with `allow`; the app, the model and the engine for mods keep `forbid`.
2. **`deny` for the whole workspace and one file in the app with `allow`,** and a test that finds unsafe code anywhere else, as the core does it.
3. **A crate that somebody else wrote for this.** The unsafe calls would be there all the same, unread by us, and it is one more dependency to follow.
4. **No strip and no number.** On macOS the number would still be possible.

## Proposal

Option 1. With `forbid` the compiler itself refuses unsafe code in the program that runs mods, whoever writes an `allow` there; with option 2 that is a test which searches texts, and which can be changed in the same pull request. The border is narrow by nature: a number for the window, a state, a picture and a sentence go in, and nothing comes back. It costs one more package, its own short list of lints, because a package takes over either all of the workspace's or none, and its name in the test of the packages.

Two crates become direct dependencies of that package. Both are built today for the toolkit, in the same versions, so nothing new is downloaded:

- `raw-window-handle` 0.6, for the number of the window (MIT, Apache-2.0 or Zlib);
- `objc2-app-kit` 0.3 with `objc2-foundation`, on macOS only (MIT; Zlib or Apache-2.0).

`windows` 0.62 gets the features `Win32_Foundation`, `Win32_System_Com`, `Win32_UI_Shell` and `Win32_UI_WindowsAndMessaging`, which the toolkit has turned on already.

## Consequences

- A test of the app turns red if another package than this one leaves the lints of the workspace, or if this one has unsafe code in a second file.
- ADR-0019 stays true: `forbid` holds for everything a mod can reach.
- If a call fails, the icon stays as it is and the app goes on.
- To take it back, the package is removed and the switches with it. Nothing else depends on it.
- To update once accepted: `51` (WR-RS-08), `adr/README.md`.

[Decision records](README.md)
