"""Prepare reflowable EPUB 2 novels for Dog Ear's private Mac importer."""
import base64
import html
import json
from pathlib import Path
import posixpath
import re
import subprocess
import sys
import tempfile
from urllib.parse import unquote
import xml.etree.ElementTree as ET
import zipfile

from make_books import parted


def prepare(path):
    with zipfile.ZipFile(path) as archive:
        if sum(i.file_size for i in archive.infolist()) > 64 * 1024 * 1024:
            raise ValueError("Book too large")
        if "META-INF/encryption.xml" in archive.namelist():
            raise ValueError("Encrypted resources are unsupported")
        package = ET.fromstring(archive.read("META-INF/container.xml")).find(".//{*}rootfile").get("full-path")
        root = ET.fromstring(archive.read(package))
        manifest = {i.get("id"): unquote(i.get("href")) for i in root.findall(".//{*}item")}

        def read(name):
            return archive.read(posixpath.normpath(posixpath.join(posixpath.dirname(package), name)))

        title = root.findtext(".//{*}title")
        author = root.findtext(".//{*}creator")
        spine = root.find(".//{*}spine")
        toc = manifest[spine.get("toc")]
        names = {}
        for point in ET.fromstring(read(toc)).iterfind(".//{*}navPoint"):
            file = point.find("{*}content").get("src").split("#")[0]
            name = posixpath.normpath(posixpath.join(posixpath.dirname(toc), unquote(file)))
            names.setdefault(name, point.findtext("{*}navLabel/{*}text"))
        cover = root.find(".//{*}meta[@name='cover']").get("content")
        with tempfile.TemporaryDirectory() as tmp:
            image = Path(tmp) / "cover.jpg"
            image.write_bytes(read(manifest[cover]))
            subprocess.run(["sips", "-Z", "640", "-s", "format", "jpeg", "-s", "formatOptions", "80",
                            str(image), "--out", str(image)], check=True, capture_output=True)
            jpeg = base64.b64encode(image.read_bytes()).decode()
        chapters = []
        for item in spine.findall("{*}itemref"):
            file = manifest[item.get("idref")]
            source = read(file).decode("utf-8-sig")
            source = re.sub(r"&(?!amp;|lt;|gt;|apos;|quot;)[a-zA-Z]+;",
                            lambda m: html.unescape(m.group()), source)
            body = ET.fromstring(source).find(".//{*}body")
            lines = []

            def walk(node):
                tag = node.tag.split("}")[-1]
                if tag in {"style", "script", "svg", "nav"}:
                    return
                if tag in {"p", "li", "h1", "h2", "h3", "h4", "h5", "h6", "dt", "dd", "tr", "pre"} or not len(node):
                    for br in node.iterfind(".//{*}br"):
                        br.tail = " " + (br.tail or "")
                    line = " ".join("".join(node.itertext()).replace("\u00ad", "").split())
                    if line:
                        lines.append(line)
                else:
                    if node.text and node.text.strip():
                        lines.append(" ".join(node.text.split()))
                    for child in node:
                        walk(child)
                        if child.tail and child.tail.strip():
                            lines.append(" ".join(child.tail.split()))
            walk(body)
            if not lines or "toc" in file.lower() or names.get(file) == "Table of Contents":
                continue
            label = names.get(file) or lines[0][:90]
            pieces = parted(lines, False)
            for i, piece in enumerate(pieces, 1):
                name = label if len(pieces) == 1 else f"{label}, part {i}"
                chapters.append({"title": name, "text": "\n\n".join(piece)})
        return dict(title=title, author=author, cover=jpeg, chapters=chapters)


if __name__ == "__main__":
    for path in sys.argv[1:]:
        book = prepare(path)
        dest = Path(Path(path).stem + ".dogear")
        data = json.dumps(book, ensure_ascii=False, separators=(",", ":")).encode()
        with dest.open("xb") as out:
            out.write(data)
        print(dest, len(data), len(book["chapters"]), sum(len(c["text"].split()) for c in book["chapters"]))
