# ADR-0027: A package of its own for the calls to the taskbar

- **Status:** Accepted
- **Date:** 2026-12-29
- **Decided by:** Founder
- **Related:** WR-RS-08, ADR-0007, ADR-0008, ADR-0019, `arrange-7`

## Context

The founder wants the icon in the taskbar to say that agents work, that one waits, and how many have finished (`arrange-7`). Windows offers this through the interface `ITaskbarList3` alone. The crate `windows`, which the app uses already, marks every call of that interface as unsafe. The toolkit of the window has nothing for it, and none of our dependencies wraps it. Windows has a newer interface for a number on the icon. By Microsoft's description it needs an app with a package identity, which ours is not, and it has no strip.

The whole workspace of the app sets `unsafe_code = "forbid"`, and ADR-0019 states that this holds for the app in which mods run. `forbid` cannot be lifted for one file: it has to become `deny` first.

What would be unsafe, all of it on a thread of its own:

| Calls | What can go wrong |
| --- | --- |
| `CoInitializeEx`, `CoUninitialize`, `CoCreateInstance` | Ending more often than beginning, or before the object is let go; using the object on another thread. All three stay inside one function, once for each change |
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

## Decision

Option 1. The calls exist only in `crates/taskbar/src/windows.rs` of the app's repository. With `forbid` the compiler itself refuses unsafe code in the program that runs mods, whoever writes an `allow` there; with option 2 that is a test which searches texts, and which can be changed in the same pull request. The border is narrow by nature: a number for the window, a state, a picture and a sentence go in, and nothing comes back. It costs one more package, its own short list of lints, because a package takes over either all of the workspace's or none, and its name in the test of the packages.

Three crates become direct dependencies of that package. All are built for the toolkit already, in the same versions, so nothing new is downloaded:

- `raw-window-handle` 0.6, for the number of the window (MIT, Apache-2.0 or Zlib);
- `objc2-app-kit` 0.3 (Zlib, Apache-2.0 or MIT) and `objc2-foundation` 0.3 (MIT), on macOS only.

`windows` 0.62 gets the features `Win32_Foundation`, `Win32_System_Com`, `Win32_UI_Shell` and `Win32_UI_WindowsAndMessaging`, which the toolkit has turned on already, and no others.

## Consequences

- `tests/standards.rs` of the app turns red if another package than this one leaves the lints of the workspace, if the workspace gives up `forbid`, or if there is unsafe code in a second file. In that one file every unsafe block says why it is sound; a lint asks for it.
- ADR-0019 stays true: `forbid` holds for everything a mod can reach.
- If a call fails or there is no taskbar, the icon stays as it is and the app goes on. Nothing is written to a log.
- To take it back, the package is removed and the switches with it. Nothing else depends on it.
- Updated files: `51` (WR-RS-08), `adr/README.md`.

[Decision records](README.md)
