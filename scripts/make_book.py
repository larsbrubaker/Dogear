"""Turns a Standard Ebooks book into the plain text Dog Ear reads aloud.

    git clone --depth 1 https://github.com/standardebooks/<book>
    python3 scripts/make_book.py <that folder> <id>

writes web/public/books/<id>/001.txt and on, one file a chapter, and the book's entry in
web/public/books/books.json. Paragraphs are parted by an empty line. The voice says numbers and
money right by itself; what it gets wrong is put into words here: years, "M." before a name, and
roman numerals.
"""

import html
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent / "web/public/books"
# Words a minute of the first voice, for a chapter's length before it is made.
PACE = 174

ONES = ("zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen "
        "fifteen sixteen seventeen eighteen nineteen").split()
TENS = "- - twenty thirty forty fifty sixty seventy eighty ninety".split()
ORDINALS = {"one": "first", "two": "second", "three": "third", "five": "fifth", "eight": "eighth",
            "nine": "ninth", "twelve": "twelfth"}


def words(n):
    if n < 20:
        return ONES[n]
    if n < 100:
        return TENS[n // 10] + ("-" + ONES[n % 10] if n % 10 else "")
    return ONES[n // 100] + " hundred" + (" and " + words(n % 100) if n % 100 else "")


def ordinal(n):
    head, dash, last = words(n).rpartition("-")
    last = ORDINALS.get(last) or (last[:-1] + "ieth" if last.endswith("y") else last + "th")
    return head + dash + last


def year(n):
    head, rest = divmod(n, 100)
    if not rest:
        return words(head) + " hundred"
    return words(head) + (" oh " if rest < 10 else " ") + words(rest)


def roman(text):
    value = {"I": 1, "V": 5, "X": 10, "L": 50, "C": 100, "D": 500, "M": 1000}
    total = 0
    for this, after in zip(text, text[1:] + "I"):
        total += value[this] if value[this] >= value[after] else -value[this]
    return total


SHORT = [("Messrs.", "Messieurs"), ("MM.", "Messieurs"), ("Mme.", "Madame"), ("Mlle.", "Mademoiselle"),
         ("M.", "Monsieur"), ("viz.", "namely"), ("i.e.", "that is"), ("etc.", "et cetera"),
         ("P.S.", "Postscript."), ("&", "and")]


def spoken(text):
    # Invisible marks that keep a line together, and dashes the voice takes for a hyphen.
    text = re.sub("[\u2060\ufeff\u200a]", "", text).replace("\u00a0", " ").replace("\u202f", " ")
    text = re.sub(r"\s*\u2e3a\s*|\s*\u2e3b\s*", " \u2014 ", text)
    for short, whole in SHORT:
        text = re.sub(r"(?<![\w.])" + re.escape(short) + r"(?=[\s,;:!?\u2019\u201d\u2014)]|$)", whole, text)
    text = re.sub(r"\bNo\. (?=\d)", "Number ", text)
    # A king's number, and any other: "Louis XVIII" is the eighteenth.
    kings = r"\b(Louis|Charles|Henry|Henri|Pius|Francis|Leo|Clement|Sixtus|Philip|Alexander|Napoleon|George|Gregory|Urban) ([IVXLC]+)\b"
    text = re.sub(kings, lambda m: f"{m[1]} the {ordinal(roman(m[2]))}", text)
    text = re.sub(r"\b(1[0-9]{3})\b(?![,.]\d)", lambda m: year(int(m[1])), text)
    text = re.sub(r"\b(\d{1,2})(?:st|nd|rd|th)\b", lambda m: ordinal(int(m[1])), text)
    return re.sub(r"\s+", " ", text).strip()


def chapter(path):
    page = path.read_text(encoding="utf8")
    page = page[page.index("<body"):]
    page = re.sub(r'<a [^>]*noteref[^>]*>.*?</a>', "", page, flags=re.S)
    # A table's row is read as a line.
    page = re.sub(r"</t[dh]>\s*", ", ", page)
    page = re.sub(r"<tr\b[^>]*>(.*?)</tr>", r"<p>\1</p>", page, flags=re.S)
    page = re.sub(r"<br\s*/?>", " ", page)
    parts = re.findall(r"<(h[1-6]|p)\b[^>]*>(.*?)</\1>", page, flags=re.S)
    parts = [html.unescape(re.sub(r"<[^>]+>", "", body)) for _, body in parts]
    return [spoken(p) for p in parts if p.strip()]


def main(source, book):
    text = Path(source) / "src/epub/text"
    package = (Path(source) / "src/epub/content.opf").read_text(encoding="utf8")
    order = re.findall(r'<itemref idref="(chapter-[\w-]+)\.xhtml"', package)
    title = html.unescape(re.search(r'<dc:title id="title">(.*?)<', package)[1])
    author = html.unescape(re.search(r'<dc:creator id="author">(.*?)<', package)[1])
    folder = HERE / book
    folder.mkdir(parents=True, exist_ok=True)
    chapters = []
    for number, name in enumerate(order, 1):
        first, *rest = chapter(text / f"{name}.xhtml")
        assert re.fullmatch("[IVXLC]+", first), f"{name} starts with {first!r}"
        heading = rest[0].rstrip(".")
        lines = [f"Chapter {words(number)}. {heading}{'' if heading[-1] in '!?' else '.'}", *rest[1:]]
        (folder / f"{number:03}.txt").write_text("\n\n".join(lines) + "\n", encoding="utf8")
        count = len(" ".join(lines).split())
        plain = html.unescape(re.search(r"<title>(.*?)</title>", (text / f"{name}.xhtml").read_text(encoding="utf8"))[1])
        chapters.append({"id": f"{number:03}", "title": f"{number}. {plain.split(': ', 1)[1]}",
                         "media": f"read:{book}/{number:03}", "secs": round(count / PACE * 60)})
    shelf = HERE / "books.json"
    shows = json.loads(shelf.read_text(encoding="utf8"))["shows"] if shelf.exists() else []
    shows = [s for s in shows if s["id"] != book]
    shows.append({"id": book, "kind": "book", "title": title, "author": author,
                  "art": f"books/{book}/cover.jpg", "episodes": chapters})
    shelf.write_text(json.dumps({"shows": shows}, ensure_ascii=False, indent=1) + "\n", encoding="utf8")
    print(f"{title}: {len(chapters)} chapters, {sum(c['secs'] for c in chapters) / 3600:.1f} hours")


main(*sys.argv[1:])
