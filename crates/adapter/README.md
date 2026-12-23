# Coding tools in Weavr

What Weavr knows about a coding tool is in at most three places. Start with the first; the others are only needed for more.

| You want | Add or change | Code? |
| --- | --- | --- |
| Weavr shows what the tool does: working, waiting for you, finished, work in the background | `templates/<id>.json`, and its line in `BUILT_IN` (`src/template.rs`) | No |
| It can be started from the interface and with `weavr agents start`, and reads the skill | A row in `Provider` (`crates/types/src/provider.rs`) | A few lines |
| It can be asked questions, or its own records are read | `src/tools/<tool>.rs` and its line in `tools::of` | One file |

No other code names a tool; a test (`a_tool_is_named_only_in_its_own_places`) keeps it that way.

## A new version draws its screen differently

1. Open the tool in Weavr, bring it to the screen that is read wrongly, and run from another terminal: `weavr agents explain <session>`. It names the rule that decided, and whether the input row is seen.
2. `weavr agents template <tool>` prints the template and says where a copy of your own goes. The copy is used at once, without a restart. Change it until `explain` is right in every state: idle, working, a permission question, another question, a menu you opened yourself.
3. Copy your file over `templates/<id>.json`, record the screen under `tests/screens/<tool>/` and add it to `tests/screens.rs`. Paths, names and models in a recording are invented ones.

Anyone can do the first two steps without building Weavr.

## The template

| Field | Meaning |
| --- | --- |
| `id`, `name`, `programs` | The stable name, the product's own name, and the program names without `.exe` |
| `scripts` | Folders its script lies in, when Node.js, Bun or Deno runs it: `node_modules/<package>` |
| `rows` | How many of the last rows that are not empty are read |
| `rules` | From top to bottom; the first that fits decides. `all`: every text is there. `any`: one of them. `row_starts`: a row begins like this; `{spinner}`, `{star}`, `{skip}` and `{name}` stand for changing parts. `covered`: only while something else stands where the input row is |
| `stage` in a rule | `thinking`, `tool`, `working`, `waiting`, or `null` for a view behind which anything may go on. Without a rule that fits the tool is idle |
| `input` | How the input row begins and how the hint in an empty one is written. **Only with it is a question ever typed into the tool.** Add it when every menu and dialog was seen to be told apart from the empty row |
| `background`, `answer` | How work that goes on after a turn is shown, and which rows are not part of an answer |

Put questions first: a screen that is taken for work while the tool waits is the worst mistake, because nobody is told.

## The adapter

`Tool` (`src/tools/mod.rs`) starts from "cannot". Say `Support::Yes` only for what a test in `tests/real_providers.rs` has shown with the real program; the read-only run above all. Run them with `cargo test -p weavr-adapter --test real_providers -- --ignored`.
