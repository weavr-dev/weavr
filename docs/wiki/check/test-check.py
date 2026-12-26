"""Puts mistakes into a copy of the wiki, one at a time, and wants check.py to name each with its line.

    python check/test-check.py"""
import os, shutil, subprocess, sys, tempfile, unittest

HERE = os.path.dirname(os.path.abspath(__file__))
PAGE = "teams.md"

def png(wide, tall, more=0):
    return b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR" + wide.to_bytes(4, "big") + tall.to_bytes(4, "big") + bytes(5 + more) + b"\0\0\0\0IEND\xaeB`\x82"

class Forms(unittest.TestCase):
    def said(self, more, picture=None, name=PAGE, order="13"):
        """What the check says of the page with `more` at its end in both languages, and the line of `more`."""
        with tempfile.TemporaryDirectory() as folder:
            root = os.path.join(folder, "wiki")
            shutil.copytree(os.path.join(HERE, ".."), root, ignore=shutil.ignore_patterns("check"))
            for lang in ("en", "tr"):
                with open(os.path.join(root, lang, PAGE), encoding="utf-8") as file:
                    text = file.read()
                os.rename(os.path.join(root, lang, PAGE), os.path.join(root, lang, name))
                with open(os.path.join(root, lang, name), "w", encoding="utf-8", newline="\n") as file:
                    file.write(text.replace("\norder: 13\n", f"\norder: {order}\n") + f"\n{more}\n")
            if picture is not None:
                os.makedirs(os.path.join(root, "pictures"), exist_ok=True)
                with open(os.path.join(root, "pictures", "one.png"), "wb") as file:
                    file.write(picture)
            done = subprocess.run([sys.executable, os.path.join(HERE, "check.py"), "--root", root], capture_output=True)
            out = done.stdout.decode("utf-8")
            self.assertEqual(done.returncode != 0, "WRONG" in out, done.stderr.decode("utf-8", "replace"))
            return [line for line in out.splitlines() if line.startswith("WRONG")], text.count("\n") + 2

    def test_what_the_pages_use_passes(self):
        self.assertEqual(self.said("## More\n\n> **Note.** A [link](sharing.md) and `<b>`.\n\n1. One\n\n   ```sh\n   weavr --version\n   ```\n\n![what](../pictures/one.png)",
                                   png(1400, 48))[0], [])

    def test_a_form_that_the_site_does_not_know_is_named_with_its_line(self):
        for more in ("Press <kbd>F1</kbd>.", "~~old~~", "A note[^1].", "- [ ] to do", "[a][b]", "Teams\n=====", "&copy; deniz", "`open",
                     "| a | b |\n| --- | --- |\n| c |", "[a](http://weavr.dev/)", "![a](../pictures/one.png) and more"):
            with self.subTest(more):
                wrong, line = self.said(more, png(1400, 900))
                self.assertTrue([one for one in wrong if f"en/{PAGE}, line " in one and line <= int(one.split(", line ")[1].split(":")[0]) <= line + 2], wrong)

    def test_a_picture_that_the_site_does_not_take(self):
        for picture in (b"<svg/>", png(4001, 900), png(1400, 900, 1 << 20)):
            wrong, line = self.said("![a](../pictures/one.png)", picture)
            self.assertTrue([one for one in wrong if f"en/{PAGE}, line {line}: ../pictures/one.png" in one], wrong)

    def test_a_name_that_is_no_address_and_an_order_that_is_no_number(self):
        for name in ("Teams.md", "tr.md", "our_teams.md"):
            self.assertTrue([one for one in self.said("", name=name)[0] if f"en/{name}: its name" in one], name)
        self.assertIn(f"WRONG en/{PAGE}: order is not a number", self.said("", order="last")[0])

if __name__ == "__main__":
    unittest.main()
