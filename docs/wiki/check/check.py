"""Checks the wiki. Needs only Python 3.

    python check/check.py                      links, both languages, commands
    python check/check.py --online             also asks every address on the web
    python check/check.py --core <weavr> --app <weavr-app>
                                               also interface labels and keys, from the two repositories

Ends with 1 if anything is wrong."""
import json, os, re, sys, urllib.request
import markdown
sys.stdout.reconfigure(encoding="utf-8")

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
HERE = os.path.dirname(os.path.abspath(__file__))
args = sys.argv[1:]
def option(name):
    return args[args.index(name) + 1] if name in args else None
if option("--root"):
    ROOT = os.path.abspath(option("--root"))
CORE, APP, ONLINE = option("--core"), option("--app"), "--online" in args
wrong, notes = [], []
def bad(page, what):
    wrong.append(f"{page}: {what}")
def read(path):
    with open(path, encoding="utf-8") as file:
        return file.read()

# ---- pages ----
GROUPS = {"Start": "Başlangıç", "Use": "Kullanım", "From elsewhere": "Başka yerden", "In the terminal": "Terminalde", "Together": "Birlikte",
          "Make it yours": "Kendine göre", "Safety and help": "Güvenlik ve yardım"}
FENCE = re.compile(r"^( *)```(\w*)\n(.*?)^\1```$", re.S | re.M)
class Page:
    def __init__(self, lang, name):
        self.lang, self.name, self.at = lang, name, f"{lang}/{name}"
        text = read(os.path.join(ROOT, lang, name))
        head = re.match(r"---\n(.*?)\n---\n", text, re.S)
        self.head = dict(l.split(": ", 1) for l in head[1].splitlines() if ": " in l) if head else {}
        self.body = text[head.end():] if head else text
        self.first = text[:head.end()].count("\n") + 1 if head else 1
        self.blocks = [(kind, re.sub(r"^" + pad, "", code, flags=re.M)) for pad, kind, code in FENCE.findall(self.body)]
        self.prose = FENCE.sub("", self.body)
        self.heads = re.findall(r"^(#+) (.+)$", self.prose, re.M)
        self.spans = re.findall(r"`([^`\n]+)`", self.prose)
        bare = re.sub(r"`[^`\n]+`", "", self.prose)
        self.links = [(text, to) for text, to in re.findall(r"(?<!!)\[([^\]]*)\]\(([^)\s]+)\)", self.prose)]
        self.pictures = re.findall(r"^ *<!-- picture: (.+) -->$", self.prose, re.M)
        self.images = [to for to in re.findall(r"!\[[^\]]*\]\(([^)\s]+)\)", self.prose)]
        self.bold = [b for b in re.findall(r"\*\*([^*]+)\*\*", self.prose)]
        self.tables = [len(t.strip().splitlines()) for t in re.findall(r"(?:^ *\|.*\n)+", self.prose, re.M)]
        self.bare = bare

names = {lang: sorted(n for n in os.listdir(os.path.join(ROOT, lang)) if n.endswith(".md")) for lang in ("en", "tr")}
for name in sorted(set(names["en"]) ^ set(names["tr"])):
    bad(name, "is there in one language only")
pages = {lang: {n: Page(lang, n) for n in names[lang]} for lang in names}
index = read(os.path.join(ROOT, "index.md")) if os.path.exists(os.path.join(ROOT, "index.md")) else ""
pictures = read(os.path.join(ROOT, "pictures.md")) if os.path.exists(os.path.join(ROOT, "pictures.md")) else ""

# ---- the header, links, pictures ----
addresses = set()
for lang in pages:
    orders = {}
    for name, p in pages[lang].items():
        for key in ("title", "summary", "order", "group"):
            if not p.head.get(key):
                bad(p.at, f"the header has no {key}")
        for key, value in p.head.items():
            if ": " in value or " #" in value or value[:1] in "\"'[]{}&*!|>%@`#-":
                bad(p.at, f"YAML cannot read this without quotation marks: {key}")
        if not p.heads or p.heads[0] != ("#", p.head.get("title", "")):
            bad(p.at, "the first heading is not the title of the header")
        if orders.setdefault(p.head.get("order"), name) != name:
            bad(p.at, f"order {p.head.get('order')} is taken by {orders[p.head.get('order')]}")
        if f"{lang}/{name}" not in index:
            bad(p.at, "is not in index.md")
        for _, to in p.links:
            if to.startswith("https://"):
                addresses.add(to)
            elif "#" in to:
                bad(p.at, f"link to a heading, which is another one in the other language: {to}")
            elif to not in names[lang]:
                bad(p.at, f"dead link: {to}")
            elif to == name:
                bad(p.at, "links to itself")
        for what in p.pictures:
            if what not in pictures:
                bad(p.at, f"picture not in pictures.md: {what}")
        if len(re.findall(r"<!--", p.prose)) != len(p.pictures):
            bad(p.at, "a comment that is not <!-- picture: what it shows --> on a line of its own")
        for to in p.images:
            if "://" in to or not os.path.exists(os.path.join(ROOT, lang, to)):
                bad(p.at, f"there is no picture {to} in the wiki")
        if len(re.findall(r"!\[", p.prose)) != len(p.images):
            bad(p.at, "a picture is not written as ![what it shows](../pictures/file.png)")
for to in re.findall(r"\]\(([^)\s]+\.md)\)", index):
    if not os.path.exists(os.path.join(ROOT, to)):
        bad("index.md", f"dead link: {to}")

# ---- what weavr.dev can show ----
# It draws the pages with the same markdown.py, and shows no new wiki at all while one form is not known to it.
def picture(to, says):
    path = os.path.join(ROOT, "en", to)
    if not re.fullmatch(r"\.\./pictures/([\w-]+/)*[\w.-]+\.png", to) or not os.path.exists(path):
        raise ValueError(f"{to}: there is no such picture in pictures/")
    with open(path, "rb") as file:
        data = file.read()
    whole = data[:8] == b"\x89PNG\r\n\x1a\n" and data[12:16] == b"IHDR" and data.endswith(b"IEND\xaeB`\x82")
    if not whole or len(data) > 1 << 20 or not all(0 < int.from_bytes(data[at:at + 4], "big") <= 4000 for at in (16, 20)):
        raise ValueError(f"{to}: not a PNG of at most 4000 x 4000 and 1 MB")
    return ""
for lang in pages:
    for name, p in pages[lang].items():
        if not re.fullmatch(r"(?!(index|tr)\.)[a-z0-9]+(-[a-z0-9]+)*\.md", name):
            bad(p.at, "its name is its address: small letters, digits and -, and neither index nor tr")
        if not p.head.get("order", "1").isdecimal():
            bad(p.at, "order is not a number")
        try:
            markdown.page(p.body, p.first, picture=picture)
        except markdown.Unknown as e:
            bad(f"{p.at}, line {e.line}", f"{e} (weavr.dev cannot show it)")

if ONLINE:
    for address in sorted(addresses):
        try:
            asked = urllib.request.Request(address, headers={"User-Agent": "docs-check"})
            page = urllib.request.urlopen(asked, timeout=20).read().decode("utf-8", "replace")
            place = address.partition("#")[2]
            if place and address.startswith("https://weavr.dev/") and f'id="{place}"' not in page:
                bad("address", f"{address}: the page has no such place")
        except Exception as e:
            bad("address", f"{address}: {e}")

# ---- both languages ----
SAME = {"https://weavr.dev/install.html": "https://weavr.dev/kurulum.html", "https://weavr.dev/mods.html": "https://weavr.dev/modlar.html"}
def plain(code):
    code = re.sub(r"<[^<>\n]*[^<>\W][^<>\n]*>", "<>", code) if "=>" not in code else code
    code = re.sub(r'"(?:[^"\\\n]|\\.)*"', '""', code)
    code = re.sub(r"`[^`]*`", "``", code)
    return re.sub(r"\s*(#|//) .*", "", code).strip()
def same_link(to):
    for en, tr in SAME.items():
        to = to.replace(tr, en)
    return to
for name in set(names["en"]) & set(names["tr"]):
    en, tr = pages["en"][name], pages["tr"][name]
    if [h for h, _ in en.heads] != [h for h, _ in tr.heads]:
        bad(name, f"other headings: {len(en.heads)} and {len(tr.heads)}")
    if [(k, plain(c)) for k, c in en.blocks] != [(k, plain(c)) for k, c in tr.blocks]:
        for a, b in zip(en.blocks, tr.blocks):
            if (a[0], plain(a[1])) != (b[0], plain(b[1])):
                bad(name, f"another block of code: {plain(a[1])[:60]!r} and {plain(b[1])[:60]!r}")
        if len(en.blocks) != len(tr.blocks):
            bad(name, f"{len(en.blocks)} and {len(tr.blocks)} blocks of code")
    if sorted(same_link(t) for _, t in en.links) != sorted(same_link(t) for _, t in tr.links):
        a, b = sorted(same_link(t) for _, t in en.links), sorted(same_link(t) for _, t in tr.links)
        bad(name, f"other links: {[x for x in a if a.count(x) != b.count(x)] + [x for x in b if a.count(x) != b.count(x)]}")
    if en.tables != tr.tables:
        bad(name, f"other tables: {en.tables} and {tr.tables}")
    if len(en.pictures) + len(en.images) != len(tr.pictures) + len(tr.images):
        bad(name, "another number of pictures")
    if en.head.get("order") != tr.head.get("order") or GROUPS.get(en.head.get("group")) != tr.head.get("group"):
        bad(name, "another order or group")
    a, b = (sorted(re.sub(r"<[^>]*>", "<>", re.sub(r'"[^"]*"', '""', s)) for s in p.spans if s.startswith(("weavr ", "--", "Ctrl", "WEAVR"))) for p in (en, tr))
    if a != b:
        bad(name, f"other commands or keys in the text: {sorted(set(a) ^ set(b)) or 'their number'}")

# ---- commands ----
def help_of(lang):
    known = {}
    for block in read(os.path.join(HERE, "help", f"{lang}.txt")).split("##### weavr")[1:]:
        first, _, text = block.partition("\n")
        known[tuple(first.split())] = text
    return known
HELP = help_of("en")
SUBS = {path: {p[len(path)] for p in HELP if len(p) == len(path) + 1 and p[:len(path)] == path} for path in HELP}
OPTIONS = {path: set(re.findall(r"(?<![\w-])--?[A-Za-z][\w-]*", "\n".join(l for l in text.splitlines() if re.match(r"\s+(-\w, )?--?\w", l) or "Usage" in l))) for path, text in HELP.items()}
LEAVES = [p for p in HELP if p and (not SUBS[p] or p[0] in ("agents", "skill", "inbox", "devices", "remote") and "<COMMAND>" not in HELP[p])]
seen = set()
def look(page, line):
    line = re.sub(r"\s+#\s.*$", "", line.strip())
    line = re.sub(r'"(?:[^"\\]|\\.)*"', "TEXT", line)
    line = re.sub(r"\s+--(\s.*)?$", "", line)
    words = line.split()[1:]
    path = ()
    while words and words[0] in SUBS[path]:
        path += (words.pop(0),)
    seen.add(path)
    if words and SUBS[path] and not words[0].startswith("-") and not OPTIONS[path] - {"-h", "--help", "-V", "--version", "--verbose", "--json", "--force"}:
        if not re.search(r"\[[A-Z]|<[A-Z@]", HELP[path].split("Usage:")[1].splitlines()[0].replace("[OPTIONS]", "").replace("[COMMAND]", "").replace("<COMMAND>", "")):
            bad(page, f"there is no `weavr {' '.join(path + (words[0],))}`")
    for word in words:
        name = word.split("=")[0]
        if name.startswith("-") and name not in OPTIONS[path] and name != "--help":
            bad(page, f"`weavr {' '.join(path)}` has no {name}")
for lang in pages:
    for p in pages[lang].values():
        lines = [l for kind, code in p.blocks if kind in ("sh", "powershell", "") for l in code.splitlines()]
        for line in [l for l in lines if re.match(r"\s*weavr( |$)", l)] + [s for s in p.spans if re.match(r"weavr( |$)", s)]:
            if re.fullmatch(r"weavr[-.\w/]*", line) and line != "weavr":
                continue
            look(p.at, line)
    listed = set()
    for span in pages[lang].get("commands.md", Page).spans if "commands.md" in pages[lang] else []:
        words = span.split()
        if words and words[0] == "weavr":
            path = ()
            for word in words[1:]:
                if word not in SUBS[path]:
                    break
                path += (word,)
            listed.add(path)
    for leaf in LEAVES:
        if leaf not in listed:
            bad(f"{lang}/commands.md", f"`weavr {' '.join(leaf)}` is missing")
every = {o for some in OPTIONS.values() for o in some}
for lang in pages:
    for p in pages[lang].values():
        for span in p.spans:
            if re.fullmatch(r"--[a-z-]+", span) and span not in every:
                bad(p.at, f"no command has the option {span}")

# ---- what must not be there ----
NOT = [(r"--dev\b", "an option for developers"), (r"weavr team policy", "there is no such command"),
       (r"--capability (view|control|task)", "not released"), (r"C:\\\\?Users\\", "a path of somebody's computer"),
       (r"/(home|Users)/\w+", "a path of somebody's computer"), (r"\b\d{1,3}(\.\d{1,3}){3}\b", "an address of a server"),
       (r"[\w.]+@[\w-]+\.(com|dev|org|net)\b", "an e-mail address"), (r"https?://(?!weavr\.dev|github\.com/weavr-dev|raw\.example|weavr\.example\.org)[\w.-]+", "a foreign address"),
       (r"\bTODO\b|\bXXX\b|@@", "unfinished")]
for lang in pages:
    for p in pages[lang].values():
        text = read(os.path.join(ROOT, lang, p.name))
        for pattern, why in NOT:
            for hit in re.finditer(pattern, text):
                if hit[0] != "https://app.weavr.dev" and "api.example.com" not in hit[0]:
                    bad(p.at, f"{hit[0]!r}: {why}")

for folder, _, files in os.walk(ROOT):
    where = os.path.relpath(folder, ROOT).replace(os.sep, "/")
    if where.split("/")[0] in ("en", "tr", "pictures") or where.split("/")[0].startswith("_"):
        continue
    for file in files:
        # This file names what it looks for.
        if not file.endswith((".md", ".txt", ".json", ".js", ".py")) or file == "check.py":
            continue
        for pattern, why in NOT:
            if why in ("an option for developers", "there is no such command", "not released", "unfinished"):
                continue
            for hit in re.finditer(pattern, read(os.path.join(folder, file))):
                if hit[0] != "https://app.weavr.dev" and "api.example.com" not in hit[0]:
                    bad(f"{where}/{file}", f"{hit[0]!r}: {why}")

# ---- the examples ----
example = os.path.join(HERE, "example")
for lang in pages:
    for page, files in (("write-a-mod.md", ("mod.json", "main.js")), ("make-a-theme.md", ("design.json",))):
        if page in pages[lang]:
            codes = [c.strip() for _, c in pages[lang][page].blocks]
            for file in files:
                if read(os.path.join(example, file)).strip() not in codes:
                    bad(f"{lang}/{page}", f"is not the same as check/example/{file}")
    for p in pages[lang].values():
        for kind, code in p.blocks:
            if kind == "json":
                try:
                    json.loads(code if code.lstrip().startswith("{") else "{" + code + "}")
                except ValueError as e:
                    bad(p.at, f"a block of JSON cannot be read: {e}")

# ---- labels and keys, from the two repositories ----
def flat(what, before=""):
    for key, value in what.items():
        if isinstance(value, dict):
            yield from flat(value, f"{before}{key}.")
        else:
            yield f"{before}{key}", value
if CORE and APP:
    for lang in pages:
        texts = [v for f in (f"{CORE}/apps/weavr/messages/{lang}.json", f"{APP}/locales/{lang}.json") for _, v in flat(json.loads(read(f)))]
        labels = {re.sub(r"[…\[\]:]|\.$", "", t).strip().casefold() for t in texts}
        for p in pages[lang].values():
            for bold in p.bold:
                if re.sub(r"[…\[\]:]|\.$", "", bold).strip().casefold() not in labels:
                    notes.append(f"{p.at}: bold and not a text of the program: {bold}")
    # A label in English has to be the text of the same key in Turkish, at the same place of the page.
    def keyed(lang):
        out = {}
        for f in (f"{CORE}/apps/weavr/messages/{lang}.json", f"{APP}/locales/{lang}.json"):
            for key, text in flat(json.loads(read(f))):
                out.setdefault(short(text), set()).add((f[-30:-8], key))
        return out
    def short(text):
        return re.sub(r"[…\[\]:]|\.$", "", text).strip().casefold()
    keys_en, keys_tr = keyed("en"), keyed("tr")
    for name in set(names["en"]) & set(names["tr"]):
        en, tr = pages["en"][name], pages["tr"][name]
        if len(en.bold) != len(tr.bold):
            bad(name, f"{len(en.bold)} and {len(tr.bold)} texts in bold")
            continue
        for one, other in zip(en.bold, tr.bold):
            wanted = keys_en.get(short(one))
            if wanted and not wanted & keys_tr.get(short(other), set()):
                known = sorted({t for t, k in keys_tr.items() if k & wanted})
                notes.append(f"tr/{name}: **{one}** is {known} in the program, not {other!r}")
    table = re.search(r"pub const TABLE.*?^\];", read(f"{APP}/crates/model/src/keymap.rs"), re.S | re.M)[0]
    app_keys = {k for keys in re.findall(r"&\[((?:\"[^\"]+\"(?:, )?)+)\]", table) for k in re.findall(r'"([^"]+)"', keys)}
    ours = read(f"{CORE}/apps/weavr/src/tui/keymap.rs").split("mod tests")[0]
    tui_keys = {k.replace('\\"', '"') for k in re.findall(r'\(b"(?:[^"\\]|\\.)*",\s*"((?:[^"\\]|\\.)*)"\)', ours)}
    for lang in pages:
        if "keyboard-and-mouse.md" in pages[lang]:
            text = pages[lang]["keyboard-and-mouse.md"]
            for key in sorted(app_keys):
                if key not in text.spans and not re.fullmatch(r"Ctrl\+[2-8]", key):
                    bad(text.at, f"a key of the app is missing: {key}")
            for key in sorted(tui_keys):
                if key not in text.spans:
                    bad(text.at, f"a key of the terminal interface is missing: {key}")
            known = app_keys | {s for s in text.spans if not s.startswith("Ctrl+Shift+") and not s.startswith("Ctrl+Alt+")}
            for span in text.spans:
                if span not in known:
                    bad(text.at, f"the app has no key {span}")
    notes.append(f"keys compared: {len(app_keys)} of the app, {len(tui_keys)} of the terminal interface")

for note in notes:
    print("  look:", note)
for one in wrong:
    print("WRONG", one)
count = {lang: len(pages[lang]) for lang in pages}
print(f"{count['en']} English and {count['tr']} Turkish pages, {sum(len(p.links) for l in pages.values() for p in l.values())} links, "
      f"{len(addresses)} addresses{' asked' if ONLINE else ''}, {len(seen)} different commands named, {len(LEAVES)} in the help")
print("wrong:", len(wrong))
sys.exit(1 if wrong else 0)
