// Runs the example mod of the wiki against Weavr's own prelude (a copy of
// weavr-app crates/mods/src/prelude.js) with a made-up world. The checks of the parts and of
// mod.json follow crates/model/src/parts.rs and mods.rs. It is not the app itself.
// node try.js            the finished example
// node try.js <main.js>  another script, for example one of the earlier steps
const fs = require("fs"), path = require("path"), vm = require("vm"), assert = require("assert");
const here = __dirname;
const manifest = JSON.parse(fs.readFileSync(path.join(here, "mod.json"), "utf8"));
const main = fs.readFileSync(process.argv[2] ?? path.join(here, "main.js"), "utf8");

// mods.rs `Written`: any other field is an error.
const FIELDS = ["format", "id", "name", "about", "version", "author", "home", "main", "panel", "commands", "permissions", "settings"];
for (const field of Object.keys(manifest)) assert(FIELDS.includes(field), `mod.json: ${field}`);
assert(/^[a-z0-9][a-z0-9-]{0,38}[a-z0-9]$/.test(manifest.id));
for (const p of Object.keys(manifest.permissions)) assert(["terminals", "folders", "notify", "send", "net", "run"].includes(p));

const now = Date.now(), calls = [], said = [];
const terminal = (id, name, state, minutes) => ({ id, name, workspace: "shop", agent: "Claude Code", about: null, state, since: now - minutes * 60000, started: now - 9e6, shared: false, current: false, folder: null });
const world = { language: "en", theme: { dark: true }, workspace: { name: "shop", folder: null },
  terminals: [terminal("a", "api", "waiting", 3), terminal("b", "tests", "working", 1), terminal("c", "web", "waiting", 12)] };
const settings = Object.fromEntries((manifest.settings ?? []).map((s) => [s.id, s.default]));
const context = vm.createContext({ Date });
const make = vm.runInContext(fs.readFileSync(path.join(here, "prelude.js"), "utf8"), context);
const host = { call: (id, name, about) => calls.push([id, name, JSON.parse(about)]), said: (line) => said.push(line) };
const api = make(host, { world, settings, store: {} });
vm.runInContext(main, context, { filename: "main.js" });

// parts.rs
const COLOURS = ["text", "muted", "accent", "working", "warning", "danger", "border", "line", "screen", "base", "raised", "select", "chosen", "on-fill"];
const LOOKS = {
  group: ["gap", "pad", "width", "height", "grow", "wrap", "align", "spread", "back", "border", "radius", "press", "tip"],
  text: ["text", "size", "colour", "weight", "mono", "cut", "grow"], badge: ["text", "size", "colour", "weight", "mono", "cut", "grow"],
  button: ["text", "press", "main", "danger", "off"], icon: ["name", "size", "colour", "label", "press"], sign: ["state"],
  bar: ["value", "colour"], field: ["id", "label", "hint", "value", "change", "enter"], switch: ["label", "on", "press"], line: [], space: [],
};
function check(part) {
  if (part === null || typeof part !== "object") return;
  const group = ["column", "row", "scroll"].includes(part.is);
  const known = group ? LOOKS.group : LOOKS[part.is];
  assert(known, `not a part: ${JSON.stringify(part)}`);
  for (const key of Object.keys(part)) if (key !== "is" && !(group && key === "of")) assert(known.includes(key), `${part.is}: ${key}`);
  for (const key of ["colour", "back", "border"]) if (part[key]) assert(COLOURS.includes(part[key]) || /^#[0-9a-f]{6}$/i.test(part[key]), part[key]);
  (part.of ?? []).forEach(check);
}
const texts = (part) => part === null || typeof part !== "object" ? [] : [part.text, ...(part.of ?? []).flatMap(texts)].filter((t) => t !== undefined);
const presses = (part) => part === null || typeof part !== "object" ? [] : [part.press, ...(part.of ?? []).flatMap(presses)].filter((t) => t !== undefined);

const tree = JSON.parse(api.view());
check(tree);
console.log("shows:", texts(tree).join(" | "));
const [press] = presses(tree);
if (press !== undefined) { api.hear(1, "press", JSON.stringify([press, null])); api.lost(); console.log("press on the first row:", JSON.stringify(calls.at(-1)?.slice(1))); }
api.hear(2, "command", JSON.stringify(["longest"]));
console.log("after the command:", JSON.stringify(calls.at(-1)?.slice(1)));
const before = calls.length;
if (api.nextTime() > 0) {
  api.tick(20001); api.tick(40002); api.tick(60003);
  console.log("notices after a minute:", JSON.stringify(calls.slice(before).map((c) => c.slice(1))));
}
api.lost();
if (said.length) console.log("said:", said);
console.log("ok");
