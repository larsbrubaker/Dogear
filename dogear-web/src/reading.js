// The sound of books read aloud on this device: which chapters to make, and keeping them.
//
// `window.dogearReader` (web/src/reader.ts) makes one chapter at a time. The one being listened to
// comes first and plays while it is made; then the next ones are made ahead, because a phone may
// make none while its screen is locked. Chapters are kept in this browser until you are past them.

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

export async function kept(media) {
  return loose.get(media)
    ?? await files('readonly', (store) => store.get(PREFIX + media)).catch(() => null)
    ?? null;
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

function job(media) {
  let it = jobs.get(media);
  if (!it) {
    it = { sound: [], secs: 0, done: false, failed: false, percent: null, changed() {}, stop: new AbortController() };
    jobs.set(media, it);
  }
  return it;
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
      if (!await has(media)) { next = media; break; }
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
      navigator.storage?.persist?.().catch(() => {});
      // First, for the room.
      await drop((media) => !line.includes(media));
      await files('readwrite', (store) => store.put(whole, PREFIX + next)).catch(() => loose.set(next, whole));
    } else if (it.failed) {
      // Not again until it is asked for.
      line = line.filter((media) => media !== next);
    }
    if (jobs.get(next) === it) jobs.delete(next);
  }
  working = false;
}

// Make `media`, then `next`. Returns the job that is making `media`.
export function make(media, next) {
  line = [media, ...next];
  for (const other of [...jobs.keys()]) if (other !== media) abandon(other);
  const it = job(media);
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
