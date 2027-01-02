// Read only the EPUB package, spine, navigation and cover. Never render book HTML.
import { unzipSync, strFromU8 } from "fflate";

type Chapter = { title: string; text: string };
export type Book = {
  title: string;
  author: string;
  chapters: Chapter[];
  cover: string;
};

function xml(bytes: Uint8Array) {
  if (!bytes) throw Error("Missing a file inside this book");
  // XHTML in older EPUBs often uses named HTML entities without an inline DTD.
  const entity = document.createElement("textarea");
  const source = strFromU8(bytes).replace(
    /&(?!(?:amp|quot|lt|gt|apos);)[a-zA-Z0-9]+;/g,
    (name) => {
      entity.innerHTML = name;
      return entity.value;
    },
  );
  const doc = new DOMParser().parseFromString(source, "application/xml");
  if (doc.querySelector("parsererror"))
    throw Error("Couldn’t read this book’s markup");
  return doc;
}
const all = (doc: Document | Element, name: string) =>
  Array.from(doc.querySelectorAll("*")).filter(
    (e) => e.localName.split(":").pop() === name,
  );
const clean = (s: string) =>
  s
    .replace(/\u00ad/g, "")
    .replace(/\s+/g, " ")
    .trim();
const label = (doc: Document | Element, name: string) =>
  clean(all(doc, name)[0]?.textContent ?? "");
const resolve = (base: string, href: string) =>
  decodeURIComponent(
    new URL(href, "https://epub.invalid/" + base).pathname.slice(1),
  );

function paragraphs(body: Element) {
  const lines: string[] = [];
  const add = (text: string) => {
    const s = clean(text);
    if (s) lines.push(s);
  };
  for (const br of all(body, "br")) br.replaceWith(" ");
  function walk(node: Node) {
    if (node.nodeType === Node.TEXT_NODE) return add(node.textContent ?? "");
    if (
      !(node instanceof Element) ||
      /^(script|style|nav|svg)$/i.test(node.localName)
    )
      return;
    if (/^(p|li|h[1-6]|dt|dd|tr|pre)$/i.test(node.localName))
      return add(node.textContent ?? "");
    node.childNodes.forEach(walk);
  }
  walk(body);
  return lines;
}

function splitChapter(title: string, lines: string[]): Chapter[] {
  const words = lines.map((l) => l.split(" ").length);
  const total = words.reduce((a, b) => a + b, 0);
  const count = Math.ceil(total / 6000);
  const parts = Array.from({ length: count }, () => [] as string[]);
  let done = 0;
  lines.forEach((line, i) => {
    parts[Math.floor((done * count) / total)].push(line);
    done += words[i];
  });
  const filled = parts.filter((p) => p.length);
  return filled.map((p, i) => ({
    title: filled.length > 1 ? title + ", part " + (i + 1) : title,
    text: p.join("\n\n"),
  }));
}

export async function prepare(file: File): Promise<Book> {
  if (!/\.epub$/i.test(file.name)) throw Error("Choose an EPUB file");
  if (file.size > 32 * 1024 * 1024) throw Error("Choose an EPUB under 32 MB");
  let budget = 64 * 1024 * 1024;
  const zip = unzipSync(new Uint8Array(await file.arrayBuffer()), {
    filter: (entry) => {
      budget -= entry.originalSize;
      if (budget < 0) throw Error("Book too large to open");
      return /\.(x?html?|xml|opf|ncx|jpe?g)$/i.test(entry.name);
    },
  });
  if (zip["META-INF/encryption.xml"])
    throw Error("Encrypted books aren’t supported");
  const container = xml(zip["META-INF/container.xml"]);
  const path = all(container, "rootfile")[0]?.getAttribute("full-path");
  if (!path) throw Error("Missing book information");
  const doc = xml(zip[path]);
  const title = label(doc, "title") || file.name.replace(/\.epub$/i, "");
  const author = label(doc, "creator")
    .replace(/^([^,]+), ([^,]+)$/, "$2 $1")
    .replace(/\b([A-Z]\.) \1(?= |$)/g, "$1");
  const items = all(doc, "item");
  const asset = (id: string | null) => {
    const href = items.find((i) => i.id === id)?.getAttribute("href");
    return href ? resolve(path, href) : "";
  };
  const spine = all(doc, "spine")[0];
  const toc = asset(spine?.getAttribute("toc"));
  const titles = new Map<string, string>();
  if (zip[toc])
    for (const point of all(xml(zip[toc]), "navPoint")) {
      const src = all(point, "content")[0]?.getAttribute("src");
      if (!src) continue;
      const key = resolve(toc, src);
      if (!titles.has(key)) titles.set(key, label(point, "text"));
    }
  const chapters: Chapter[] = [];
  for (const ref of all(doc, "itemref")) {
    const key = asset(ref.getAttribute("idref"));
    if (
      /(^|[/_-])toc\d*\./i.test(key) ||
      titles.get(key) === "Table of Contents"
    )
      continue;
    const body = all(xml(zip[key]), "body")[0];
    if (!body) continue;
    const lines = paragraphs(body);
    if (lines.length)
      chapters.push(
        ...splitChapter(titles.get(key) || lines[0].slice(0, 90), lines),
      );
  }
  if (!chapters.length) throw Error("No readable chapters found");
  const coverId =
    all(doc, "meta")
      .find((m) => m.getAttribute("name") === "cover")
      ?.getAttribute("content") ||
    items.find((i) => i.getAttribute("properties")?.includes("cover-image"))
      ?.id;
  const image = coverId && zip[asset(coverId)];
  if (!image || image[0] !== 255 || image[1] !== 216)
    throw Error("A JPEG cover is required");
  if (image.length > 787500) throw Error("Cover image too large");
  let raw = "";
  for (let i = 0; i < image.length; i += 16384)
    raw += String.fromCharCode(...image.subarray(i, i + 16384));
  const book = { title, author, chapters, cover: btoa(raw) };
  if (new Blob([JSON.stringify(book)]).size > 1850000)
    throw Error("Book exceeds the 1.85 MB import limit");
  return book;
}
