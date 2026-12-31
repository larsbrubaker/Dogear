// Puts the books that are read aloud in public/books/: one pack, made by scripts/make_books.py and
// released on GitHub, checked against its hash. The list of them, books.json, is in the repository.

import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const FROM = "https://github.com/larsbrubaker/Dogear/releases/download/books-1/books.tar.gz";
const SHA256 = "0a7fbc4149675588bf8130d14d6852eec97fa0404fd1cef344d785cbbad25593";
const TO = join(import.meta.dir, "../public/books");

const { shows } = JSON.parse(readFileSync(join(TO, "books.json"), "utf8")) as { shows: { id: string }[] };
const files = shows.flatMap(({ id }) => ["text.txt", "chapters.json", "cover.jpg"].map((name) => join(TO, id, name)));
// Written last, once the books are there. It isn't one of the page's files, so it is beside them.
const mark = join(import.meta.dir, "../node_modules/.books");
const done = () => existsSync(mark) && readFileSync(mark, "utf8") === SHA256 && files.every(existsSync);

if (!done()) {
  const answer = await fetch(FROM);
  if (!answer.ok) throw new Error(`${FROM}: ${answer.status}`);
  const bytes = new Uint8Array(await answer.arrayBuffer());
  const got = createHash("sha256").update(bytes).digest("hex");
  if (got !== SHA256) throw new Error(`${FROM} is not the file expected: ${got}`);
  mkdirSync(TO, { recursive: true });
  const pack = join(import.meta.dir, "../node_modules/.books.tar.gz");
  writeFileSync(pack, bytes);
  const { exitCode } = Bun.spawnSync(["tar", "-xzf", pack, "--exclude", "books.json", "-C", TO], { stderr: "inherit" });
  rmSync(pack);
  if (exitCode !== 0) throw new Error("the books couldn't be unpacked");
  const missing = files.filter((file) => !existsSync(file));
  if (missing.length) throw new Error(`not in the pack: ${missing.slice(0, 5).join(", ")}`);
  writeFileSync(mark, SHA256);
  console.log(`books: ${shows.length}, ${(bytes.length / 1e6).toFixed(1)} MB`);
}
