// Reads books aloud on this device: takes a chapter's text and makes its sound, with Phonon
// running in a worker, on the graphics chip where the browser lets it and otherwise on one
// processor thread. page.js asks for it as `window.dogearReader` and plays what it makes.
//
// The voice is 65 MB, more than one file may be on the site, so it comes in parts
// (scripts/get-voice.ts); joined, it is kept in the browser's Cache.

import { PhononTTS } from "phonon-tts";

declare const __VOICE_PARTS__: string[];

const CACHE = "dogear-voice-1";
const VOICES = ["spencer", "hugh", "miles", "maeve", "marlowe", "delia"];
const RATE = 24000;
/** Short paragraphs are read together: a word or two alone comes out badly. */
const PASSAGE = 400;
/** Wanted from later than this, a chapter isn't made from its beginning. */
const FAR = 60;
/** And then from this much earlier, because where that is in the text is an estimate. */
const BACK = 10;

/** One chapter being read. `sound` grows, and `changed` is called each time it does. */
export interface Reading {
  /** Where it is wanted from, and how long the chapter is thought to be, in seconds. */
  at: number;
  of: number;
  /** Where `sound` begins. `secs` counts from the chapter's beginning all the same. */
  lead: number;
  started: boolean;
  sound: Blob[];
  cursor?: number;
  cues: { index: number; start: number; end: number }[];
  secs: number;
  done: boolean;
  failed: boolean;
  changed: () => void;
}

const at = (path: string) => new URL(path, document.baseURI).href;

async function get(url: string): Promise<Response> {
  const answer = await fetch(url);
  if (!answer.ok) throw new Error(`${answer.status}`);
  return answer;
}

let held: { book: string; chapters: Promise<string[]>; loaded?: string[] } | null = null;

/** The text of a chapter, numbered from "001". A book's text is one file; the last one is held. */
async function chapter(book: string, id: string): Promise<string> {
  if (held?.book !== book) {
    const text = get(at(`books/${book}/text.txt`)).then((answer) => answer.text());
    held = { book, chapters: text.then((all) => all.split("\f")) };
  }
  const holding = held;
  const chapters = await holding.chapters.catch((why) => {
    // So that the next try asks again.
    if (held === holding) held = null;
    throw why;
  });
  holding.loaded = chapters;
  const text = chapters[Number(id) - 1];
  if (!text) throw new Error(`${book} has no chapter ${id}`);
  return text;
}

/** The voice's model, from the Cache or downloaded. */
async function model(progress: (percent: number) => void): Promise<Blob> {
  const key = at("voice/model.gguf");
  const cache = await caches.open(CACHE).catch(() => null);
  const kept = await cache?.match(key).catch(() => undefined);
  if (kept) return kept.blob();
  let had = 0;
  const parts: Blob[] = [];
  const total = 64_512_352;
  for (const name of __VOICE_PARTS__) {
    const answer = await get(at(`voice/${name}`));
    const reader = answer.body?.getReader();
    const pieces: Uint8Array<ArrayBuffer>[] = [];
    while (reader) {
      const { done, value } = await reader.read();
      if (done) break;
      pieces.push(value);
      had += value.length;
      progress(Math.min(99, Math.floor((had / total) * 100)));
    }
    parts.push(new Blob(pieces));
  }
  const whole = new Blob(parts);
  if (whole.size !== total) throw new Error("the voice came incomplete");
  // Without room to keep it, it is downloaded again next time.
  await cache?.put(key, new Response(whole)).catch(() => {});
  return whole;
}

let engine: Promise<PhononTTS> | null = null;
let slow = false;

async function start(file: Blob): Promise<PhononTTS> {
  const weights = URL.createObjectURL(file);
  try {
    return await PhononTTS.load({
      lang: "en",
      // `auto` tries the graphics chip first; once that has failed, the processor.
      device: slow ? "cpu" : "auto",
      // The model is kept above, and the rest is small.
      cache: false,
      voices: [],
      model: {
        weights: { q8: weights },
        tokenizer: at("voice/tokenizer.json"),
        config: at("voice/config.json"),
        voices: Object.fromEntries(VOICES.map((v) => [v, at(`voice/${v}.safetensors`)])),
      },
    });
  } finally {
    URL.revokeObjectURL(weights);
  }
}

function stop(): void {
  engine?.then((tts) => tts.dispose()).catch(() => {});
  engine = null;
}

function passages(text: string): string[] {
  const out: string[] = [];
  for (const paragraph of text.trim().split(/\n\n+/)) {
    const last = out.at(-1);
    if (last !== undefined && last.length < PASSAGE) out[out.length - 1] = `${last}\n\n${paragraph}`;
    else out.push(paragraph);
  }
  return out;
}

/** The passage to begin with, near where it is wanted; says where that is in `into`. */
function begin(all: string[], into: Reading): number {
  into.started = true;
  if (into.cursor !== undefined) {
    const first = Math.min(all.length - 1, Math.floor(into.cursor));
    // The first generated sample has an exact passage anchor, even after a voice change.
    const before = all.slice(0, first).join("").length;
    into.lead = into.secs = before / all.join("").length * into.of;
    return first;
  }
  if (into.at <= FAR || into.of <= into.at) return 0;
  const letters = all.reduce((sum, passage) => sum + passage.length, 0);
  const wanted = ((into.at - BACK) / into.of) * letters;
  let before = 0;
  let first = 0;
  while (first < all.length - 1 && before + all[first].length <= wanted) before += all[first++].length;
  into.lead = into.secs = (before / letters) * into.of;
  return first;
}

function samples(pcm: Float32Array): Int16Array<ArrayBuffer> {
  const out = new Int16Array(pcm.length);
  for (let i = 0; i < pcm.length; i++) out[i] = Math.max(-1, Math.min(1, pcm[i])) * 32767;
  return out;
}

/** The sound so far as a file the browser plays. */
export function wav(sound: Blob[]): Blob {
  const size = sound.reduce((sum, part) => sum + part.size, 0);
  const head = new DataView(new ArrayBuffer(44));
  const words = (where: number, text: string) => [...text].forEach((c, i) => head.setUint8(where + i, c.charCodeAt(0)));
  words(0, "RIFF");
  head.setUint32(4, 36 + size, true);
  words(8, "WAVEfmt ");
  head.setUint32(16, 16, true);
  head.setUint16(20, 1, true);
  head.setUint16(22, 1, true);
  head.setUint32(24, RATE, true);
  head.setUint32(28, RATE * 2, true);
  head.setUint16(32, 2, true);
  head.setUint16(34, 16, true);
  words(36, "data");
  head.setUint32(40, size, true);
  return new Blob([head.buffer, ...sound], { type: "audio/wav" });
}

/**
 * Read `media` (`<voice>/<book>/<chapter>`) into `into`. One at a time: page.js waits for each.
 * Resolves when it is done, failed, or `signal` stops it.
 */
async function read(media: string, into: Reading, signal: AbortSignal, progress: (percent: number) => void): Promise<void> {
  const [voice, ...place] = media.split("/");
  try {
    const all = passages(await chapter(place[0], place[1]));
    // Where it got to, so that a second try goes on from there.
    let next = 0;
    for (let tries = 0; next < all.length && !signal.aborted; ) {
      if (!engine) {
        // Not reaching it says nothing about the graphics chip, so it isn't tried again here.
        const file = await model(progress);
        if (signal.aborted) return;
        const starting = start(file);
        engine = starting;
        starting.catch(() => {
          if (engine === starting) engine = null;
        });
      }
      try {
        const tts = await engine;
        if (!into.started) next = begin(all, into);
        for (; next < all.length && !signal.aborted; next++) {
          const pieces: Int16Array<ArrayBuffer>[] = [];
          for await (const pcm of tts.stream(all[next], { voice, signal })) pieces.push(samples(pcm));
          // A passage is kept whole or not at all, so every end is a pause.
          if (signal.aborted) return;
          const part = new Blob(pieces);
          into.sound.push(part);
          const start = into.secs;
          into.secs += part.size / 2 / RATE;
          into.cues.push({ index: next, start, end: into.secs });
          into.changed();
        }
      } catch (why) {
        if (signal.aborted) return;
        stop();
        // The graphics chip can be taken away, or not be up to it.
        slow = ++tries === 1;
        if (!slow) throw why;
      }
    }
    into.done = !signal.aborted;
  } catch (why) {
    console.warn("Dog Ear couldn't read aloud", why);
    into.failed = !signal.aborted;
  }
  into.changed();
}

async function text(book: string, id: string): Promise<string[]> {
  return passages(await chapter(book, id));
}

// Scrubbing can use the book already in memory. Never fetch or synthesize a preview.
function preview(book: string, id: string): string[] {
  const part = held?.book === book ? held.loaded?.[Number(id) - 1] : undefined;
  return part ? passages(part) : [];
}

export const reader = { read, wav, text, preview };
