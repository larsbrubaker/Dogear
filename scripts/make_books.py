"""Turns Standard Ebooks books into the plain text Dog Ear reads aloud.

    python3 scripts/make_books.py <folder of their repositories> <where to>

makes, for each line of scripts/books.txt (a book's id here, its repository, the commit it is of):

    <id>/text.txt       what is read: paragraphs parted by an empty line, chapters by a form feed
    <id>/chapters.json  the chapters' names and about how long each takes
    <id>/cover.jpg
    books.json          every book: id, title, author and how long it takes in all

books.json is kept in this repository, in web/public/books. The rest is too much for it, so it is
packed (`tar -czf books.tar.gz -C <where to> .`) and released, and `web/scripts/get-books.ts` puts
it beside the page. The voice says money and
most numbers right by itself; what it gets wrong is put into words here: years, titles such as
"M." and "Dr.", and roman numerals.
"""

import json
import re
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

LIST = Path(__file__).resolve().parent / "books.txt"
# Words a minute of the first voice, for a chapter's length before it is made.
PACE = 174
# A chapter is kept whole on the device, so a very long one is parted. Not in a book that was out
# before this was so: its chapters' numbers are what people's places are kept by.
LONGEST = 6000
WHOLE = {"monte-cristo"}
# Pages of a book that aren't the book.
SKIP = {"titlepage", "imprint", "colophon", "copyright-page", "halftitlepage", "dedication", "epigraph", "endnotes",
        "loi", "toc", "bibliography", "index", "glossary", "z3998:dramatis-personae", "acknowledgements",
        "acknowledgments"}
EPUB = "{http://www.idpf.org/2007/ops}type"
OPF = "{http://www.idpf.org/2007/opf}"
DC = "{http://purl.org/dc/elements/1.1/}"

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
    if n < 1010:
        return "one thousand" + (" and " + words(n - 1000) if n > 1000 else "")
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
         ("M.", "Monsieur"), ("Mr.", "Mister"), ("Mrs.", "Missus"), ("Dr.", "Doctor"), ("Prof.", "Professor"),
         ("Capt.", "Captain"), ("Col.", "Colonel"), ("Gen.", "General"), ("Lieut.", "Lieutenant"),
         ("Lt.", "Lieutenant"), ("Sergt.", "Sergeant"), ("Sgt.", "Sergeant"), ("Rev.", "Reverend"),
         ("Hon.", "Honourable"), ("Esq.", "Esquire"), ("Jr.", "Junior"), ("Sr.", "Senior"), ("Bros.", "Brothers"),
         ("viz.", "namely"), ("i.e.", "that is"), ("e.g.", "for example"), ("etc.", "et cetera"), ("vs.", "versus"),
         ("Ltd.", "Limited"), ("Vol.", "Volume"),
         ("P.S.", "Postscript."), ("&", "and")]


def spoken(text):
    # Invisible marks that keep a line together, and dashes the voice takes for a hyphen.
    text = re.sub("[\u2060\ufeff\u200a]", "", text).replace("\u00a0", " ").replace("\u202f", " ")
    text = text.replace("\u017f", "s").replace("\u2011", "-").replace("\u201a", ",").replace("\u22ee", "").replace("\u2015", "\u2014")
    text = re.sub(r"\s*\u00b0(?=\w)", " degrees ", text)
    text = re.sub(r"\s*\u00b0", " degrees", text)
    text = re.sub(r"(\d)\u2032", r"\1 minutes", text)
    # The voice knows no Greek letters.
    text = re.sub("[\u02b9\u0370-\u03ff\u1f00-\u1fff]+", "", text)
    text = re.sub(r"\s*\u2e3a\s*|\s*\u2e3b\s*", " \u2014 ", text)
    for short, whole in SHORT:
        text = re.sub(r"(?<![\w.])" + re.escape(short) + r"(?=[\s,;:!?\u2019\u201d\u2014)]|$)", whole, text)
    text = re.sub(r"\bNo\. (?=\d)", "Number ", text)
    text = re.sub(r"\bSt\. ?(?=[A-Z])", "Saint ", text)
    text = re.sub(r"\bSt\.(?!\w)", "Street", text)
    text = re.sub(r"\b(1[0-9]{3})\b(?![,.]\d)", lambda m: year(int(m[1])), text)
    text = re.sub(r"\b(\d{1,2})(?:st|nd|rd|th)\b", lambda m: ordinal(int(m[1])), text)
    # An empty cell of a table leaves its comma.
    text = re.sub(r"\s*,(\s*,)+", ",", re.sub(r"\s+", " ", text)).strip()
    return re.sub(r"^,\s*", "", text)


def roles(el):
    return set((el.get(EPUB) or "").split())


def tag(el):
    return el.tag.rsplit("}", 1)[-1] if isinstance(el.tag, str) else ""


COUNTED = {"chapter", "book", "volume", "vol.", "act", "scene", "part", "section", "canto", "no.", "article", "page",
           "figure", "plate", "number", "letter", "class", "type", "world", "war", "chap.", "psalm", "corinthians"}


def flat(el):
    """The words in `el`, notes left out, roman numerals put into words."""
    out = []

    def number(text):
        numeral = text.strip().rstrip(".").upper()
        if not re.fullmatch("[IVXLCDM]+", numeral):
            return text
        n = roman(numeral)
        before = re.split(r"[\s\u2014\u201c\u2018(]+", "".join(out).strip())
        last = before[-1] if before else ""
        # A king's: "Louis XVIII" is the eighteenth.
        if re.fullmatch(r"[A-Z][\w\u2019-]+", last) and last.lower() not in COUNTED and last != "I":
            return "the " + ordinal(n)
        return words(n) if n < 1000 else year(n)

    def walk(el):
        name = tag(el)
        if name in ("br", "td", "th") and out:
            out.append(" " if name == "br" else ", ")
        if not name or "noteref" in roles(el) or name in ("img", "figure", "math", "svg"):
            return
        if "z3998:roman" in roles(el) and len(el) == 0:
            out.append(number(el.text or ""))
        else:
            out.append(el.text or "")
            for child in el:
                walk(child)
                out.append(child.tail or "")

    walk(el)
    return spoken("".join(out).lstrip(", "))


LEAF = {"p", "h1", "h2", "h3", "h4", "h5", "h6", "tr"}
HOLDS = LEAF | {"li", "dt", "dd", "blockquote", "section", "article", "div", "table", "ul", "ol", "dl", "header",
                "footer", "figure", "hgroup"}


def paragraphs(el):
    name = tag(el)
    if name in ("figure", "nav", "img", "hr", "") or roles(el) & {"endnotes", "footnotes"}:
        return []
    if name in LEAF or not any(tag(inner) in HOLDS for inner in el.iter() if inner is not el):
        text = flat(el)
        return [stop(text[:1].upper() + text[1:]) if name[0] == "h" and text else text]
    return [text for child in el for text in paragraphs(child)]


def plain(el):
    notes = [part for part in el.iter() if "noteref" in roles(part)]
    text = "".join(el.itertext())
    for note in notes:
        text = text.replace("".join(note.itertext()), "")
    return re.sub(r"\s+", " ", re.sub("[\u2060\ufeff\u200a]", "", text)).strip()


def heading(section):
    """(label, number, title, title to be read) of the heading a page starts with, and its element."""
    first = next((el for el in section.iter() if tag(el) in ("hgroup", "h1", "h2", "h3", "h4", "h5", "h6")), None)
    if first is None:
        return "", 0, "", "", None
    label, number, title = "", 0, []
    for el in first.iter():
        kinds = roles(el)
        if "se:label" in kinds:
            label = f"{label} {flat(el)}".strip()
        elif kinds & {"z3998:ordinal", "ordinal"} or (el is first and "z3998:roman" in kinds):
            text = plain(el)
            number = int(text) if text.isdigit() else roman(text) if re.fullmatch("[IVXLCDM]+", text) else 0
            if not number:
                # "Book the First".
                label = f"{label} {text}".strip()
        elif kinds & {"title", "subtitle", "se:short-story"}:
            title.append(el)
    if not label and not number and not title:
        title = list(first) if tag(first) == "hgroup" else [first]
        if re.fullmatch("[IVXLC]+", plain(first)):
            number, title = roman(plain(first)), []
    shown, read = (": ".join(t for t in map(put, title) if t) for put in (plain, flat))
    return label, number, shown, read, first


def without(section, gone):
    for parent in section.iter():
        if gone in list(parent):
            parent.remove(gone)
            return


def stop(text):
    return text if text[-1:] in ".!?\u2026" else text + "."


def aloud(label, number, title):
    said = [f"{label or 'Chapter'} {words(number)}." if number else label and stop(label), title and stop(title)]
    return " ".join(s for s in said if s)


def written(label, number, title):
    if number and title:
        return f"{number}. {title}" if (label or "Chapter") == "Chapter" else f"{label} {number}. {title}"
    return f"{label or 'Chapter'} {number}" if number else title or label


def above(toc):
    """The pages each page is inside of, outermost first: a part's chapters are inside the part."""
    inside = {}

    def walk(ol, over):
        for li in ol:
            link = next((el for el in li if tag(el) == "a"), None)
            page = link.get("href").split("/")[-1].split("#")[0] if link is not None else None
            if page and page not in over:
                inside.setdefault(page, over)
            for inner in li:
                if tag(inner) == "ol":
                    walk(inner, [*over, page] if page and page not in over else over)

    nav = next(el for el in ET.parse(toc).getroot().iter() if tag(el) == "nav" and "toc" in roles(el))
    walk(next(el for el in nav if tag(el) == "ol"), [])
    return inside


def parted(lines, whole):
    """`lines` in pieces of about the same length, none much over LONGEST words."""
    count = sum(len(line.split()) for line in lines)
    pieces = 1 if whole else -(-count // LONGEST)
    out, sofar = [[] for _ in range(pieces)], 0
    for line in lines:
        out[min(pieces - 1, sofar * pieces // max(count, 1))].append(line)
        sofar += len(line.split())
    return [piece for piece in out if piece]


def book(source, name):
    epub = source / "src/epub"
    package = ET.parse(epub / "content.opf").getroot()
    title = next(el.text for el in package.iter(DC + "title") if el.get("id") == "title")
    author = " and ".join(el.text for el in package.iter(DC + "creator"))
    pages = {item.get("id"): item.get("href") for item in package.iter(OPF + "item")}
    inside = above(epub / "toc.xhtml")
    chapters, texts, parts, said = [], [], {}, []
    numbers = {}
    for ref in package.iter(OPF + "itemref"):
        page = pages[ref.get("idref")].split("/")[-1]
        root = ET.parse(epub / "text" / page).getroot()
        body = next(el for el in root if tag(el) == "body")
        section = next(iter(body), None)
        if section is None or (roles(section) | {page.split(".")[0]}) & SKIP:
            continue
        label, number, shown, read, first = heading(section)
        if first is not None:
            without(section, first)
        else:
            shown = next(el.text for el in root.iter() if tag(el) == "title")
        lines = [line for line in paragraphs(section) if re.search(r"\w", line)]
        parts[page] = (label, number, shown)
        if sum(len(line.split()) for line in lines) < 60 and page in {p for over in inside.values() for p in over}:
            # A part's own page: said before its first chapter.
            said.append(" ".join([aloud(label, number, read), *lines]))
            continue
        if not lines:
            continue
        over = [parts[p] for p in inside.get(page, []) if p in parts]
        shown = written(label, number, shown) or f"Chapter {len(chapters) + 1}"
        head = " ".join([*said, aloud(label, number, read)]).strip()
        said = []
        pieces = parted(([head] if head else []) + lines, name in WHOLE)
        for i, piece in enumerate(pieces, 1):
            part = f"{shown}, part {i}" if len(pieces) > 1 else shown
            numbers.setdefault(number, []).append(len(chapters))
            chapters.append([part, [written(*o) for o in over if any(o)], sum(len(p.split()) for p in piece)])
            texts.append("\n\n".join(piece))
    # The part is named only where the numbers start again in each.
    again = any(len({tuple(chapters[i][1]) for i in at}) > 1 for number, at in numbers.items() if number)
    episodes = []
    for i, (shown, over, count) in enumerate(chapters, 1):
        over = [o for n, o in enumerate(over) if o not in over[:n]]
        short = [re.split(r"\. ", o)[0] if re.match(r"[A-Z]\w+ \d+\. ", o) else o for o in over]
        shown = " \u00b7 ".join([*short, shown]) if again else shown
        episodes.append({"id": f"{i:03}", "title": shown, "media": f"read:{name}/{i:03}",
                         "secs": round(count / PACE * 60)})
    return title, author, episodes, texts


def main(source, to):
    source, to = Path(source), Path(to)
    to.mkdir(parents=True, exist_ok=True)
    shelf = []
    for line in LIST.read_text(encoding="utf8").splitlines():
        if not line or line.startswith("#"):
            continue
        name, repository, _ = line.split()
        title, author, episodes, texts = book(source / repository, name)
        assert episodes and not any("\f" in text for text in texts), name
        folder = to / name
        folder.mkdir(exist_ok=True)
        (folder / "text.txt").write_text("\f".join(texts) + "\n", encoding="utf8")
        entry = {"id": name, "kind": "book", "title": title, "author": author, "art": f"books/{name}/cover.jpg"}
        (folder / "chapters.json").write_text(
            json.dumps({"shows": [{**entry, "episodes": episodes}]}, ensure_ascii=False) + "\n", encoding="utf8")
        cover = folder / "cover.jpg"
        if not cover.exists():
            subprocess.run(["sips", "-Z", "480", "-s", "format", "jpeg", "-s", "formatOptions", "55",
                            source / repository / "images/cover.jpg", "--out", cover], check=True, capture_output=True)
        shelf.append({**entry, "secs": sum(e["secs"] for e in episodes)})
    shelf.sort(key=lambda s: re.sub("^(the|a|an) ", "", s["title"].lower()))
    rows = ",\n".join(json.dumps(s, ensure_ascii=False) for s in shelf)
    (to / "books.json").write_text('{"shows": [\n' + rows + "\n]}\n", encoding="utf8")
    print(f"{len(shelf)} books, {sum(s['secs'] for s in shelf) / 3600:.0f} hours")


if __name__ == "__main__":
    main(*sys.argv[1:])
