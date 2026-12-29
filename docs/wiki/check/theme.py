"""Follows weavr-app crates/model/src/theme.rs `unreadable` for a design.json on the dark colours."""
import json, sys
sys.stdout.reconfigure(encoding="utf-8")
DARK = dict(screen=0x081315, base=0x0B1A1D, raised=0x12292D, select=0x164043, chosen=0x1A5552, tab=0x12292D, line=0x1C363A,
            border=0x568288, text=0xE6F4F1, muted=0x8FB0AE, accent=0x5CF2C2, working=0x00D8DA, warning=0xFFC46B, danger=0xFF8A80)
DARK["on-fill"] = 0x06201B
ANSI = [0x1B2B2F, 0xFF8A93, 0x7CE8B5, 0xFFC46B, 0x7DB8FF, 0xD3A6F5, 0x59D8E6, 0xCFE3E0, 0x7C9A9D, 0xFFA3AA, 0x9DF5CF, 0xFFD891,
        0xA6CFFF, 0xE2C2FA, 0x8BECF5, 0xFFFFFF]
def lum(c):
    def f(v):
        v /= 255
        return v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4
    return 0.2126 * f(c >> 16) + 0.7152 * f(c >> 8 & 255) + 0.0722 * f(c & 255)
def contrast(a, b):
    a, b = sorted((lum(a), lum(b)), reverse=True)
    return (a + 0.05) / (b + 0.05)
def unreadable(t, ansi):
    backs = ["screen", "base", "raised", "select"]
    pairs = [(w, b, 4.5) for w in ("text", "muted", "accent", "working", "warning", "danger") for b in backs]
    pairs += [(w, "chosen", 4.5) for w in ("text", "accent", "working", "warning")]
    pairs += [("muted", "tab", 4.5)] + [("on-fill", f, 4.5) for f in ("accent", "warning", "danger")]
    pairs += [("border", b, 3) for b in backs[:3]]
    out = [(w, b, round(contrast(t[w], t[b]), 2)) for w, b, least in pairs if contrast(t[w], t[b]) < least]
    return out + [("ansi", i) for i, c in enumerate(ansi) if i not in (0, 7, 8, 15) and contrast(c, t["screen"]) < 3]
if __name__ == "__main__":
    theme = json.load(open(sys.argv[1], encoding="utf-8"))
    named = theme["colours"]["dark"]
    unknown = set(named) - set(DARK) - {"ansi"}
    t = {**DARK, **{k: int(v[1:], 16) for k, v in named.items() if k != "ansi"}}
    print("not known:", unknown or "none", "· hard to read:", unreadable(t, ANSI) or "none")
