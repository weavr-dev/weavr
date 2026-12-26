"""Makes sources.md from check/sources.txt: finds the line of every place named there.

    python check/sources.py --core <weavr> --app <weavr-app>

A line of sources.txt is `what is said | where | what to look for`. `where` begins with `w:` (weavr),
`a:` (weavr-app), `h:` (a page of the program's help) or `s:` (a page of weavr.dev, without a line).
`key:x.y` looks for a text of the catalog. The line that begins with `@` names the commits. Ends with 1 if something is not found any more."""
import json, os, re, sys
sys.stdout.reconfigure(encoding="utf-8")
HERE = os.path.dirname(os.path.abspath(__file__))
args = sys.argv[1:]
roots = {"w": args[args.index("--core") + 1], "a": args[args.index("--app") + 1]}
full = {"w": "weavr", "a": "weavr-app"}
def flat(what, before=""):
    for key, value in what.items():
        if isinstance(value, dict): yield from flat(value, f"{before}{key}.")
        else: yield f"{before}{key}", value
def lines(path):
    with open(path, encoding="utf-8") as file: return file.read().split("\n")
missing, out, page, count = [], [], None, 0
out.append("# Where each page comes from\n")
out.append("Made by `check/sources.py` from `check/sources.txt`.\n")
for row in lines(os.path.join(HERE, "sources.txt")):
    if not row.strip(): continue
    if row.startswith("@ "):
        out[1] = out[1].rstrip() + f" Lines are those of {row[2:]}.\n"
        continue
    if row.startswith("# "):
        page = row[2:]
        out.append(f"\n## {page}\n\n| What the page says | Source |\n| --- | --- |")
        continue
    what, where, seek = [part.strip() for part in row.split(" | ", 2)]
    kind, path = where.split(":", 1)
    count += 1
    if kind == "s":
        out.append(f"| {what} | https://weavr.dev/{path} |"); continue
    if kind == "h":
        text = lines(os.path.join(HERE, "help", "en.txt"))
        at = next((i for i, l in enumerate(text) if l.strip() == f"##### weavr {path}".strip()), None)
        found = at is not None and any(seek in l for l in text[at:at + 60])
        if not found: missing.append(row)
        out.append(f"| {what} | `weavr {path} --help`: {seek} |".replace("weavr  --help", "weavr --help")); continue
    if not os.path.exists(os.path.join(roots[kind], path)):
        missing.append(row); continue
    text = lines(os.path.join(roots[kind], path))
    if seek.startswith("key:"):
        value = dict(flat(json.loads("\n".join(text)))).get(seek[4:])
        last = seek[4:]
        at = next((i for i, l in enumerate(text) if value is not None and l.strip().rstrip(",") == f'"{last}": {json.dumps(value, ensure_ascii=False)}'), None)
    else:
        at = next((i for i, l in enumerate(text) if seek in l), None)
    if at is None:
        missing.append(row); continue
    shown = seek.replace('|', '\\|').replace('`', '')
    out.append(f"| {what} | {full[kind]} `{path}:{at + 1}` (`{shown}`) |")
with open(os.path.join(HERE, "..", "sources.md"), "w", encoding="utf-8", newline="\n") as file:
    file.write("\n".join(out) + "\n")
for row in missing: print("NOT FOUND", row)
print(f"{count} places, {len(missing)} not found")
sys.exit(1 if missing else 0)
