// Puts the voice that reads aloud in public/voice/: Phonon 31M and six of its speakers, by
// Gradium, under Apache 2.0. Each file is pinned to a commit on Hugging Face and checked. The page
// gets them from its own site, so nobody else learns who listens.
//
// The model is split, because the site's host serves no file over 25 MiB.

import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const PART = 24 * 1024 * 1024;
const TO = join(import.meta.dir, "../public/voice");
const MODEL = "https://huggingface.co/gradium/phonon-31m-en/resolve/92741c5b07d085ff840e26fea8ce43110b87852f";
const SPEAKERS = "https://huggingface.co/gradium/phonon-voices/resolve/48cc4f312168a83651a71485b58640f09ad4bc36/voices";
const FILES: [name: string, from: string, sha256: string][] = [
  ["model.gguf", `${MODEL}/model.q8.gguf`,
    "a7d9aad2cd6dc66473f24a08bc6d2939030ef4d751ef82349361fbef3272dbae"],
  ["tokenizer.json", `${MODEL}/tokenizer.json`,
    "691a00068fa7b989f2f3e5ae5daa2d1a5bb319f2d5360deafcfb19a8bb6e7936"],
  ["config.json", `${MODEL}/config.json`,
    "b5d0f88353638370d94035b7d73d7d6577c0554d78f8d7ecfd40490aae39ae85"],
  ["spencer.safetensors", `${SPEAKERS}/JOW0vchyswkQUMDS.safetensors`,
    "cc9ac1107b0ffce282374a19beb7bfa95847724e6b7afbac991b4ae4277d5e6d"],
  ["hugh.safetensors", `${SPEAKERS}/YyKcxPG7iIgS3jsK.safetensors`,
    "3169d74b47a54d1eb15e4c243f56393abe9fe90c7e1c308ecf96ee67618b152a"],
  ["miles.safetensors", `${SPEAKERS}/d9XCyhjo4JhkHF1d.safetensors`,
    "eab20e4f159b48cfbc01b1885804e24f681f80e7a64f909182763a4e3361bee8"],
  ["maeve.safetensors", `${SPEAKERS}/6PWnV0Nq4wu7RVBT.safetensors`,
    "56494ee67d533ad227ff0dfd0b1c13ff5aa91f1ad6e596e66c2986ba3005e844"],
  ["marlowe.safetensors", `${SPEAKERS}/Bla6SbVMczYnOhfK.safetensors`,
    "f739e8c4c76ee7f92e7c94a82002748c8cd22e99582ac49f7b9b94cd63786e18"],
  ["delia.safetensors", `${SPEAKERS}/nGzMHMPAWGaJFHOo.safetensors`,
    "a0c3dcb91b2247eca56536be9ae8e8becc1c807b1136c5fe101552d6a155b24a"],
];

const PACKAGE = join(import.meta.dir, "../node_modules/phonon-tts");
mkdirSync(TO, { recursive: true });
for (const name of ["LICENSE-APACHE", "THIRD_PARTY_LICENSES.md"]) {
  writeFileSync(join(TO, name), readFileSync(join(PACKAGE, name)));
}

/** The bytes there are of `name`, whole or in parts. */
function have(name: string): number {
  const size = (path: string) => (existsSync(path) ? statSync(path).size : 0);
  let sum = size(join(TO, name));
  for (let i = 0; existsSync(join(TO, `${name}.${i}`)); i++) sum += size(join(TO, `${name}.${i}`));
  return sum;
}

await Promise.all(
  FILES.map(async ([name, from, sha256]) => {
    // Written last, once the file itself is there and right.
    const mark = join(TO, `${name}.sha256`);
    if (existsSync(mark) && readFileSync(mark, "utf8") === `${sha256} ${have(name)}`) return;
    const answer = await fetch(from);
    if (!answer.ok) throw new Error(`${from}: ${answer.status}`);
    const bytes = new Uint8Array(await answer.arrayBuffer());
    const got = createHash("sha256").update(bytes).digest("hex");
    if (got !== sha256) throw new Error(`${from} is not the file expected: ${got}`);
    if (bytes.length <= PART) writeFileSync(join(TO, name), bytes);
    else
      for (let i = 0; i * PART < bytes.length; i++) {
        writeFileSync(join(TO, `${name}.${i}`), bytes.subarray(i * PART, (i + 1) * PART));
      }
    writeFileSync(mark, `${sha256} ${bytes.length}`);
    console.log(`voice/${name}: ${(bytes.length / 1e6).toFixed(1)} MB`);
  }),
);
