"""Makes HTML of the Markdown that the wiki and the READMEs of mods are written in: headings, paragraphs,
lists, tables, code, notes (>), bold and leaning words, links and pictures.

Whatever else stands there is `Unknown`, with its line, so that no page ever shows a raw sign. All text
passes `safe`, and no HTML of an author is passed on. `<!-- picture: … -->` holds the place of a picture
that is still to be taken, and shows nothing.

weavr.dev draws the pages with this file, and the check of the wiki (weavr-dev/weavr, docs/wiki/check) has the
same one, byte for byte: what the check lets pass can be shown. Change both.
"""

import collections
import html
import re
import unicodedata

#: So many signs in one paragraph, item or cell, and so many lists in lists: a page of nothing but signs takes no time.
LONGEST, DEEPEST = 4000, 6

Heading = collections.namedtuple("Heading", "level id text")
FENCE = re.compile(r"(`{3,}|~{3,}) *([\w+-]*) *$")
ITEM = re.compile(r"([-*+]|\d{1,9}[.)]) +(?=\S)")
HEADING = re.compile(r"(#{1,6}) +(\S.*?)(?: +#+)? *$")
MISSING = re.compile(r"<!-- picture: .+ --> *$")
PICTURE = re.compile(r"!\[([^\[\]]+)\]\(([^\s()<>]+)\) *$")
LINE = re.compile(r" *\|?( *:?-+:? *\|)+( *:?-+:? *)?\|? *$")
WORDS = re.compile(r"""
    \\(?P<sign>[!-/:-@\[-`{-~])
  | (?P<ticks>`+)(?!`)(?P<code>.+?)(?<!`)(?P=ticks)(?!`)
  | (?<!!)\[(?P<says>(?:`[^`]*`|\\.|[^\[\]`\\])+)\]\((?P<to>[^\s()<>]+)\)
  | <(?P<address>https://[^\s<>]+)>
  | \*\*(?=\S)(?P<strong>(?:`[^`]*`|[^`])+?)(?<=\S)\*\*
  | (?<![\w*])\*(?=[^\s*])(?P<em>(?:`[^`]*`|[^`*]|\*\*)+?)(?<=[^\s*])\*(?![\w*])
  | (?<!\w)_(?=[^\s_])(?P<em_>(?:`[^`]*`|[^`])+?)(?<=[^\s_])_(?!\w)
""", re.X | re.S)
#: Signs that mean something in Markdown or HTML and were not understood.
LEFT = re.compile(r"[`*]|~~|\]\(|!\[|\]\[|\[\^|^\[[ xX]\] |^\[[^\]]+\]:|(?<!\w)__(?=\S)|<[A-Za-z/!?]|&\w+;|&\#|\\$|^\#+\w", re.M)
ADDRESS = re.compile(r"https://[^\s\"'<>\\]+|[\w.][\w./-]*(#[\w-]+)?")


class Unknown(Exception):
    def __init__(self, line, what):
        super().__init__(what)
        self.line = line


def safe(text):
    """Also braces, which mark the places to fill in in the page around."""
    return html.escape(text, quote=True).replace("{", "&#123;").replace("}", "&#125;")


#: Names of other parts of a page on weavr.dev, which no heading may have as well.
TAKEN = {"main", "menu", "words", "wiki-pages", "wiki-here"}


def place(text):
    """The name of a heading in an address."""
    flat = unicodedata.normalize("NFD", text.lower().replace("ı", "i"))
    return re.sub(r"[^a-z0-9]+", "-", re.sub(r"[\u0300-\u036f'’]", "", flat)).strip("-") or "part"


def nowhere(to, says):
    raise ValueError(f"nobody knows the picture {to}")


class Writer:
    def __init__(self, link, picture, code, ids):
        self.link, self.picture, self.code, self.ids = link, picture, code, ids
        self.heads = []

    # ---- words ----

    def words(self, text, line):
        if len(text) > LONGEST:
            raise Unknown(line, "a text this long")
        out, at = [], 0
        for found in WORDS.finditer(text):
            out.append(self.plain(text[at:found.start()], line + text.count("\n", 0, at)))
            out.append(self.one(found, line + text.count("\n", 0, found.start())))
            at = found.end()
        return "".join(out) + self.plain(text[at:], line + text.count("\n", 0, at))

    def plain(self, text, line):
        if left := LEFT.search(text):
            raise Unknown(line + text.count("\n", 0, left.start()), f"{text[left.start():left.start() + 20].splitlines()[0]!r} is not known here")
        return safe(text)

    def one(self, found, line):
        said = found.groupdict()
        if said["sign"]:
            return safe(said["sign"])
        if said["code"]:
            code = said["code"]
            code = code[1:-1] if code[0] == code[-1] == " " and code.strip() else code
            # Shorter code stays on one line where there is room for it.
            return ('<code class="long">' if len(code) > 36 else "<code>") + f"{safe(code)}</code>"
        if said["strong"]:
            return f"<strong>{self.words(said['strong'], line)}</strong>"
        if leaning := said["em"] or said["em_"]:
            return f"<em>{self.words(leaning, line)}</em>"
        to = said["to"] or said["address"]
        return f'<a href="{safe(self.known(self.link, line, to))}">{self.words(said["says"], line) if said["says"] else safe(to)}</a>'

    def known(self, know, line, to, *more):
        """What `link` or `picture` makes of an address. Only https and what lies beside the text gets there."""
        if not ADDRESS.fullmatch(to):
            raise Unknown(line, f"no address for a page: {to}")
        try:
            return know(to, *more)
        except ValueError as wrong:
            raise Unknown(line, str(wrong)) from None

    # ---- blocks ----

    def blocks(self, lines, deep=0):
        """`lines` are pairs of number and text."""
        if deep > DEEPEST:
            raise Unknown(lines[0][0], "lists or notes this deep in each other")
        out, at = [], 0
        while at < len(lines):
            number, text = lines[at]
            if not text.strip():
                at += 1
            elif text.startswith(" "):
                raise Unknown(number, "a line further in that belongs to no list")
            elif fence := FENCE.match(text):
                end = next((n for n in range(at + 1, len(lines)) if lines[n][1].rstrip() == fence[1]), None)
                if end is None:
                    raise Unknown(number, "code without an end")
                out.append(self.code(fence[2], "\n".join(line for _, line in lines[at + 1:end])))
                at = end + 1
            elif heading := HEADING.match(text):
                out.append(self.heading(len(heading[1]), heading[2], number))
                at += 1
            elif MISSING.match(text):
                at += 1
            elif shown := PICTURE.match(text):
                out.append(f"<figure>{self.known(self.picture, number, shown[2], shown[1])}</figure>")
                at += 1
            elif re.fullmatch(r"-{3,} *", text):
                out.append("<hr>")
                at += 1
            elif text.startswith("|"):
                end = next((n for n in range(at, len(lines)) if not lines[n][1].startswith("|")), len(lines))
                out.append(self.table(lines[at:end]))
                at = end
            elif text.startswith(">"):
                end = next((n for n in range(at, len(lines)) if not lines[n][1].startswith(">")), len(lines))
                inside = self.blocks([(n, re.sub("^> ?", "", line)) for n, line in lines[at:end]], deep + 1)
                out.append(f'<div class="note">{inside}</div>')
                at = end
            elif ITEM.match(text):
                made, at = self.list(lines, at, deep)
                out.append(made)
            else:
                end = at + 1
                while end < len(lines) and lines[end][1].strip() and not self.begins(lines[end][1]):
                    end += 1
                if re.match(r"-{3,} *$", lines[end][1] if end < len(lines) else "") or re.search(r"\n=+ *$", "\n".join(line for _, line in lines[at:end])):
                    raise Unknown(number, "a heading with a line below it")
                out.append(f"<p>{self.text(lines[at:end])}</p>")
                at = end
        return "\n".join(out)

    @staticmethod
    def begins(line):
        """Whether something else than more of a paragraph begins here."""
        return line.startswith(("|", ">")) or any(kind.match(line) for kind in (FENCE, HEADING, ITEM, MISSING, PICTURE)) or re.fullmatch(r"-{3,} *", line)

    def text(self, lines):
        return self.words("\n".join(line.strip() if n else line.rstrip() for n, (_, line) in enumerate(lines)), lines[0][0])

    def heading(self, level, text, number):
        made = self.words(text, number)
        said = html.unescape(re.sub("<[^>]+>", "", made))
        taken = TAKEN | {head.id for head in self.heads}
        name = self.ids[len(self.heads)] if self.ids else place(said)
        same, n = name, 2
        while name in taken:
            name, n = f"{same}-{n}", n + 1
        self.heads.append(Heading(level, name, said))
        return f'<h{level} id="{name}">{made}</h{level}>'

    def list(self, lines, at, deep):
        first = ITEM.match(lines[at][1])
        ordered, out = first[1][0].isdigit(), []
        while at < len(lines) and (item := ITEM.match(lines[at][1])) and item[1][0].isdigit() == ordered:
            wide, end = item.end(), at + 1
            while end < len(lines) and (not lines[end][1].strip() or len(lines[end][1]) - len(lines[end][1].lstrip()) >= wide
                                        or lines[end - 1][1].strip() and not self.begins(lines[end][1])):
                end += 1
            inside = [(lines[at][0], lines[at][1][wide:])] + [(n, line[wide:] if not line[:wide].strip() else line) for n, line in lines[at + 1:end]]
            while not inside[-1][1].strip():
                inside.pop()
            made = self.blocks(inside, deep + 1)
            # Its first paragraph has a room of its own only if an empty line follows it.
            if not any(not line.strip() for _, line in inside):
                made = re.sub(r"\A<p>(.*?)</p>\n?", r"\1", made, flags=re.S)
            out.append(f"<li>{made}</li>")
            at = end
        start = int(first[1][:-1]) if ordered else 1
        tag, more = ("ol", f' start="{start}"' if start != 1 else "") if ordered else ("ul", "")
        return f"<{tag}{more}>\n" + "\n".join(out) + f"\n</{tag}>", at

    def table(self, lines):
        if len(lines) < 2 or not LINE.match(lines[1][1]):
            raise Unknown(lines[0][0], "a table without a line below its heads")
        rows = []
        for number, line in lines[:1] + lines[2:]:
            cells = [cell.strip().replace("\\|", "|") for cell in re.split(r"(?<!\\)\|", line.strip().removeprefix("|").removesuffix("|"))]
            if rows and len(cells) != len(rows[0]):
                raise Unknown(number, f"{len(cells)} cells below {len(rows[0])} heads")
            rows.append([self.words(cell, number) for cell in cells])
        heads = "".join(f'<th scope="col">{cell}</th>' for cell in rows[0])
        body = "\n".join("<tr>" + "".join(f"<td>{cell}</td>" for cell in row) + "</tr>" for row in rows[1:])
        return f'<div class="table"><table>\n<thead><tr>{heads}</tr></thead>\n<tbody>\n{body}\n</tbody>\n</table></div>'


def page(text, first=1, link=lambda to: to, picture=nowhere, code=lambda kind, text: f"<pre><code>{safe(text)}</code></pre>", ids=None):
    """The HTML of a text whose first line has the number `first`, and its headings. `link` makes an address of
    what a link names, `picture` the HTML for a picture and what it shows, `code` that for a block of code with
    its language; each of them raises ValueError for what it does not know. `ids` names the headings."""
    writer = Writer(link, picture, code, ids)
    made = writer.blocks([(first + n, line.rstrip("\r").expandtabs(4)) for n, line in enumerate(text.split("\n"))])
    return made, writer.heads
