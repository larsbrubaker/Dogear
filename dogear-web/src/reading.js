// The sound of books read aloud on this device: which chapters to make, and keeping them.
//
// `window.dogearReader` (web/src/reader.ts) makes one chapter at a time. The one being listened to
// comes first and plays while it is made; then the next ones are made ahead, because a phone may
// make none while its screen is locked. Chapters are kept in this browser until you are past them.
//
// One begun far in, because another voice was chosen or you moved on, is made from about there, so
// you don't wait for all before it. Its sound then starts `lead` seconds in, by estimate, and it is
// made again if you go back past that.

// Chapters wanted, the one being played first, each `<voice>/<book>/<chapter>`.
let line = [];
// Those being made or about to be.
const jobs = new Map();
// Made, but the browser had no room to keep them.
const loose = new Map();
let working = false;
let again = false;
let files = null;

const PREFIX = 'read:';

export function keepReadingsIn(store) { files = store; }

// The chapter if it is here: `{ sound, lead, cues }`, or null.
export async function kept(media) {
  const it = loose.get(media)
    ?? await files('readonly', (store) => store.get(PREFIX + media)).catch(() => null)
    ?? null;
  return it instanceof Blob ? { sound: it, lead: 0 } : it;
}

async function has(media) {
  return loose.has(media)
    || await files('readonly', (store) => store.getKey(PREFIX + media)).catch(() => undefined) !== undefined;
}

// Delete the kept chapters that `gone` says yes to.
async function drop(gone) {
  for (const media of loose.keys()) if (gone(media)) loose.delete(media);
  const keys = await files('readonly', (store) => store.getAllKeys()).catch(() => []);
  for (const key of keys) {
    if (typeof key === 'string' && key.startsWith(PREFIX) && gone(key.slice(PREFIX.length))) {
      await files('readwrite', (store) => store.delete(key)).catch(() => {});
    }
  }
}

// `at` is where it is wanted from, of `of` seconds in all.
function job(media, at = 0, of = 0) {
  let it = jobs.get(media);
  if (!it) {
    it = { at, of, lead: 0, asked: false, started: false, sound: [], cues: [], secs: 0, done: false, failed: false, percent: null, changed() {}, stop: new AbortController() };
    jobs.set(media, it);
  }
  return it;
}

// How far past what is made it is still quicker to go on than to begin again.
const NEAR = 120;
// Whether this job will soon have made the sound at `to`. One not begun is told to begin there.
export function reaches(it, to) {
  if (!it.started) { it.at = to; it.cursor = undefined; return true; }
  return to >= it.lead && to <= it.secs + NEAR;
}

function abandon(media) {
  jobs.get(media)?.stop.abort();
  jobs.delete(media);
}

async function work() {
  if (working) { again = true; return; }
  working = true;
  for (;;) {
    again = false;
    let next = null;
    for (const media of line) {
      if (jobs.get(media)?.asked || !await has(media)) { next = media; break; }
    }
    // The line may have changed while it was being looked through.
    if (again) continue;
    if (next === null) {
      await drop((media) => !line.includes(media));
      if (again) continue;
      break;
    }
    const it = job(next);
    if (window.dogearReader) {
      await window.dogearReader.read(next, it, it.stop.signal, (percent) => { it.percent = percent; it.changed(); });
    } else {
      it.failed = true;
      it.changed();
    }
    if (it.done) {
      const whole = window.dogearReader.wav(it.sound);
      const made = { sound: whole, lead: it.lead, cues: it.cues };
      loose.delete(next);
      navigator.storage?.persist?.().catch(() => {});
      // First, for the room.
      await drop((media) => !line.includes(media));
      await files('readwrite', (store) => store.put(made, PREFIX + next)).catch(() => loose.set(next, made));
    } else if (it.failed) {
      // Not again until it is asked for.
      line = line.filter((media) => media !== next);
    }
    if (jobs.get(next) === it) jobs.delete(next);
  }
  working = false;
}

// Make `media`, from about `at` of its `of` seconds, then `next`, though some of it may be here.
// Returns the job that is making `media`.
export function make(media, next, at, of, cursor) {
  line = [media, ...next];
  for (const other of [...jobs.keys()]) if (other !== media) abandon(other);
  const current = jobs.get(media);
  if (current && (cursor !== undefined
    ? current.started && (!current.cues.length || cursor < current.cues[0].index || cursor >= current.cues.at(-1).index + 1)
    : !reaches(current, at))) abandon(media);
  const it = job(media, at, of);
  if (!it.started) it.cursor = cursor;
  it.asked = true;
  work();
  return it;
}

// `media` is here already: make only what follows it.
export function makeAhead(media, next) {
  line = [media, ...next];
  for (const other of [...jobs.keys()]) if (!line.includes(other)) abandon(other);
  work();
}

export function dg_forget_reading(book) {
  const ofBook = (media) => media.split('/')[1] === book;
  line = line.filter((media) => !ofBook(media));
  for (const media of [...jobs.keys()]) if (ofBook(media)) abandon(media);
  drop(ofBook);
}

// A cursor is a passage number plus the fraction heard within it. The chapter clock
// includes lead, even when the beginning of a chapter hasn't been synthesized.
export function cursorAt(cues, seconds) {
  if (!cues?.length || seconds < cues[0].start) return undefined;
  let lo = 0, hi = cues.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (cues[mid].end <= seconds) lo = mid + 1;
    else hi = mid;
  }
  const cue = cues[lo];
  if (cue && cue.end > cue.start) return cue.index + (seconds - cue.start) / (cue.end - cue.start);
}

export function secondsAt(cues, cursor) {
  if (!cues?.length || !Number.isFinite(cursor)) return undefined;
  const cue = cues[Math.floor(cursor) - cues[0].index];
  if (cue) return cue.start + (cursor - cue.index) * (cue.end - cue.start);
}
