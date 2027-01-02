// The page's half of Dog Ear: the sound, the files you add, and reading addresses.
//
// One plain <audio> element plays everything. It is not routed through Web Audio, because
// phones silence that when the screen locks. Its events go straight to the app, not through the
// frame loop, which stops while the page is hidden: that is how a book goes on to its next
// chapter with the phone in a pocket.
//
// Nothing here logs an address: a private feed's address is its password.

import { cursorAt, secondsAt, reaches, keepReadingsIn, kept, make, makeAhead } from './reading.js';

const audio = new Audio();
audio.preload = 'auto';
audio.preservesPitch = true;

let app = null;
// The track being loaded or played. An older load that finishes late checks it and gives up.
let turn = 0;
// Whether the element holds the current track at its starting place. Until then its times are
// the last track's, or zero, and must not be taken for yours.
let ready = false;
// Where the loading track is to begin; a seek while it loads moves it.
let startAt = 0;
let wanted = false;

// ---- files kept in this browser (IndexedDB) ----

let opened = null;
function files(mode, work) {
  opened ??= new Promise((ok, fail) => {
    const open = indexedDB.open('dogear', 1);
    open.onupgradeneeded = () => open.result.createObjectStore('files');
    open.onsuccess = () => ok(open.result);
    open.onerror = () => { opened = null; fail(open.error); };
  });
  return opened.then((db) => new Promise((ok, fail) => {
    const change = db.transaction('files', mode);
    const request = work(change.objectStore('files'));
    change.oncomplete = () => ok(request.result);
    change.onabort = change.onerror = () => fail(change.error);
  }));
}

keepReadingsIn(files);

// Browsers go by a file's type, and give .m4b none or one they won't play.
const TYPES = {
  mp3: 'audio/mpeg', m4a: 'audio/mp4', m4b: 'audio/mp4', aac: 'audio/aac', ogg: 'audio/ogg',
  oga: 'audio/ogg', opus: 'audio/ogg', wav: 'audio/wav', flac: 'audio/flac',
};
const ending = (name) => name.split('.').pop().toLowerCase();

let objectUrl = null;

export function dg_pick_files() {
  const input = document.createElement('input');
  input.type = 'file';
  input.multiple = true;
  input.accept = 'audio/*,' + Object.keys(TYPES).map((e) => '.' + e).join(',');
  input.addEventListener('change', async () => {
    const kept = [];
    try {
      // Ask the browser not to clear these when it runs short of space.
      navigator.storage?.persist?.().catch(() => {});
      for (const file of input.files) {
        const type = TYPES[ending(file.name)] ?? file.type;
        if (!type.startsWith('audio/')) continue;
        const key = crypto.randomUUID();
        await files('readwrite', (store) => store.put(new Blob([file], { type }), key));
        kept.push(key, file.name);
      }
      app.files(kept);
    } catch {
      for (let i = 0; i < kept.length; i += 2) dg_delete_file(kept[i]);
      app.files([]);
    }
  });
  input.click();
}

export function dg_delete_file(key) {
  files('readwrite', (store) => store.delete(key)).catch(() => {});
}

// ---- playing ----

function start() {
  audio.play().catch((why) => {
    // A newer track took its place, or was paused before it began: neither is a failure.
    if (why.name === 'AbortError') return;
    // The browser wants a tap first; the button shows Play again.
    if (why.name === 'NotAllowedError') app.paused();
    else if (wanted) { wanted = false; app.failed(); }
  });
}

// The chapter being played while it is still being made, and how much of it the element holds. It
// is played up to there, always the end of a passage, and then loaded again with what has been
// added.
let growing = null;
let held = 0;
// The element holds something else, or not enough, and what is wanted is on its way.
let coming = false;
// Seconds that must be ready before it starts or goes on.
const AHEAD = 20;
// Where in the chapter the sound the element holds begins: not 0 for one made from further in.
let base = 0;
// The chapter being played: itself, those after it, and how long it is thought to be.
let reading = null;
// Where it goes on in the text is an estimate, so it goes back this much rather than miss a word.
const BACK = 10;

function load(url) {
  const mine = turn;
  coming = false;
  audio.src = url;
  // As the element has it, in full.
  const { src } = audio;
  audio.addEventListener('loadedmetadata', () => {
    if (mine !== turn || audio.src !== src) return;
    if (startAt > base) audio.currentTime = Math.min(startAt - base, audio.duration);
    ready = true;
  }, { once: true });
  if (wanted) start();
}

function loadBlob(blob, lead = 0) {
  base = lead;
  if (objectUrl) URL.revokeObjectURL(objectUrl);
  load(objectUrl = URL.createObjectURL(blob));
}

// Load what has been made, once there is enough past the place wanted.
function loadMade() {
  const it = growing;
  if (ready || !it) return;
  if (it.failed) {
    growing = null;
    wanted = false;
    app.failed();
  } else if (it.sound.length === 0) {
    app.readying(it.percent ?? -1);
  } else {
    if (reading.cursor !== undefined) {
      const exact = secondsAt(it.cues, reading.cursor);
      if (exact === undefined && !it.done) return;
      startAt = exact ?? it.lead;
      reading.cursor = undefined;
    } else if (it.lead > 0 && !it.begun) startAt = Math.max(it.lead, startAt - BACK);
    it.begun = true;
    if (!it.done && it.secs < startAt + AHEAD) return;
    held = it.secs;
    loadBlob(window.dogearReader.wav(it.sound), it.lead);
  }
}

// Wait for the sound at `to`, which the element doesn't hold.
function waitFor(to) {
  startAt = to;
  ready = false;
  coming = true;
  audio.pause();
  if (wanted) app.waiting();
  loadMade();
}

// Make the chapter from about `to`, which neither the element nor what is being made has.
function makeFrom(to) {
  const mine = turn;
  startAt = to;
  ready = false;
  coming = true;
  audio.pause();
  if (wanted) app.waiting();
  growing = make(reading.chapter, reading.rest, to, reading.secs, reading.cursor);
  growing.changed = () => { if (mine === turn) loadMade(); };
  loadMade();
}

export function dg_preview(book, id) {
  return window.dogearReader.preview(book, id);
}

export async function dg_text(book, id, ticket) {
  const text = await window.dogearReader.text(book, id).catch(() => []);
  app.chapter_text(ticket, text);
}

let pendingCursor;
export async function dg_play(media, from, secs, speed, title, show, art, next, cursor) {
  pendingCursor = cursor;
  const mine = ++turn;
  ready = false;
  startAt = from;
  wanted = true;
  if ('mediaSession' in navigator) {
    const artwork = art ? [{ src: art, sizes: '400x400' }] : [];
    navigator.mediaSession.metadata = new MediaMetadata({ title, artist: show, album: 'Dog Ear', artwork });
  }
  growing = null;
  reading = null;
  base = 0;
  coming = false;
  audio.defaultPlaybackRate = speed;
  audio.playbackRate = speed;
  let url = media;
  if (media.startsWith('read:')) {
    const chapter = media.slice(5);
    const rest = next.map((n) => n.slice(5));
    // The one before goes quiet now, not when this one is ready.
    coming = true;
    audio.pause();
    const whole = await kept(chapter);
    if (mine !== turn) return;
    reading = { chapter, rest, secs, cursor: pendingCursor, cues: whole?.cues };
    const exact = secondsAt(whole?.cues, reading.cursor);
    // `startAt` may have moved by now.
    if (whole && (reading.cursor !== undefined ? exact !== undefined : startAt >= whole.lead - BACK)) {
      startAt = exact ?? startAt;
      reading.cursor = undefined;
      makeAhead(chapter, rest);
      loadBlob(whole.sound, whole.lead);
    } else {
      makeFrom(startAt);
    }
    return;
  }
  if (media.startsWith('file:')) {
    const blob = await files('readonly', (store) => store.get(media.slice(5))).catch(() => null);
    if (mine !== turn) return;
    if (!blob) { app.failed(); return; }
    loadBlob(blob);
    return;
  } else {
    // A secure page may not play from an insecure address; nearly every host answers both.
    url = media.replace(/^http:\/\//, 'https://');
  }
  load(url);
}

export function dg_resume() {
  wanted = true;
  // Once it is there it starts by itself.
  if (coming) { app.waiting(); loadMade(); } else start();
}
export function dg_pause() {
  wanted = false;
  if (audio.paused) app.paused();
  else audio.pause();
}
export function dg_seek(to) {
  pendingCursor = undefined;
  if (reading) reading.cursor = undefined;
  if (reading && (growing ? !reaches(growing, to) : to < base)) makeFrom(to);
  else if (!ready) startAt = to;
  else if (growing && to >= held) waitFor(to);
  else audio.currentTime = to - base;
}
export function dg_speed(speed) { audio.defaultPlaybackRate = speed; audio.playbackRate = speed; }
export function dg_stop() {
  turn += 1;
  growing = null;
  reading = null;
  coming = false;
  ready = false;
  wanted = false;
  audio.pause();
  audio.removeAttribute('src');
  audio.load();
}

// ---- a voice's sample, heard beside whatever the other element holds ----

const sampler = new Audio();
let sampling = 0;

export function dg_sample(url) {
  const mine = ++sampling;
  const over = () => { if (mine === sampling) { sampling += 1; app.sample_ended(); } };
  sampler.onended = over;
  sampler.src = url;
  sampler.play().catch(over);
}
export function dg_stop_sample() {
  sampling += 1;
  sampler.pause();
}

function tellPlace() {
  if (!('mediaSession' in navigator) || !(audio.duration > 0) || !isFinite(audio.duration)) return;
  try {
    navigator.mediaSession.setPositionState({
      duration: base + audio.duration,
      position: base + Math.min(audio.currentTime, audio.duration),
      playbackRate: audio.playbackRate,
    });
  } catch {}
}

function listen() {
  audio.addEventListener('timeupdate', () => {
    if (!ready || audio.ended) return;
    // How long a chapter is isn't known until all of it is made.
    const secs = !growing ? base + audio.duration : growing.done ? growing.secs : NaN;
    const pos = base + audio.currentTime;
    app.time(pos, secs, reading ? cursorAt(growing?.cues ?? reading.cues, pos) : undefined);
  });
  audio.addEventListener('playing', () => { if (ready && wanted && !audio.paused) { app.playing(); tellPlace(); } });
  audio.addEventListener('waiting', () => { if (ready) app.waiting(); });
  audio.addEventListener('seeked', tellPlace);
  audio.addEventListener('ratechange', tellPlace);
  // The end of a track pauses too, and is told as its end.
  audio.addEventListener('pause', () => {
    if (!ready || audio.ended || !audio.paused) return;
    // A call or unplugged headphones pause it too, and it stays so until Play.
    wanted = false;
    app.paused();
  });
  audio.addEventListener('ended', () => {
    if (!ready) return;
    if (growing && !(growing.done && held === growing.secs)) { waitFor(held); return; }
    ready = false;
    app.ended();
  });
  audio.addEventListener('error', () => {
    if (!audio.getAttribute('src')) return;
    ready = false;
    if (wanted) { wanted = false; app.failed(); }
  });

  // A phone lets a page play sound only once a tap has started some. The app hears of a tap a
  // moment after it happened, so the first one starts a moment of silence here and now.
  const unlock = () => {
    for (const kind of ['pointerup', 'touchend', 'keydown']) window.removeEventListener(kind, unlock, true);
    for (const element of [audio, sampler]) {
      if (element.getAttribute('src')) continue;
      element.src = 'data:audio/wav;base64,UklGRiQAAABXQVZFZm10IBAAAAABAAEAQB8AAEAfAAABAAgAZGF0YQAAAAA=';
      element.play().catch(() => {});
    }
  };
  for (const kind of ['pointerup', 'touchend', 'keydown']) window.addEventListener(kind, unlock, true);

  // The lock screen, headphones and steering wheel. Their next and previous skip within the
  // episode: that is what they are wanted for while listening to someone talk.
  const on = (action, work) => {
    try { navigator.mediaSession?.setActionHandler(action, work); } catch {}
  };
  on('play', () => app.media('play'));
  on('pause', () => app.media('pause'));
  for (const back of ['seekbackward', 'previoustrack']) on(back, () => app.media('back'));
  for (const forward of ['seekforward', 'nexttrack']) on(forward, () => app.media('forward'));
  on('seekto', (to) => app.seek(to.seekTime));

  document.addEventListener('visibilitychange', () => { if (document.hidden) app.hidden(); else app.shown(); });
  window.addEventListener('pagehide', () => app.hidden());
}

export function dg_theme(key, dark) {
  try { localStorage.setItem('dogear.theme', key); } catch {}
  document.documentElement.style.colorScheme = dark ? 'dark' : 'light';
  document.querySelector('meta[name="theme-color"]').content = dark ? '#101113' : '#faf9f5';
}

export function dg_start(calls) {
  window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => calls.system_theme_changed());
  app = calls;
  listen();
}

// ---- reading ----

const PATIENCE_MS = 30000;

export function dg_fetch(ticket, url) {
  const stop = new AbortController();
  const timer = setTimeout(() => stop.abort(), PATIENCE_MS);
  // Cookies go to the page's own site and no other.
  fetch(url, { signal: stop.signal, credentials: 'same-origin', referrerPolicy: 'no-referrer' })
    .then(async (answer) => {
      if (!answer.ok) throw new Error('refused');
      if (/^(audio|video)\//.test(answer.headers.get('content-type') ?? '')) {
        // A sound file: enough to know that, without downloading it.
        stop.abort();
        app.fetched(ticket, 'audio', '');
        return;
      }
      app.fetched(ticket, 'text', await answer.text());
    })
    .catch(() => app.fetched(ticket, 'failed', ''))
    .finally(() => clearTimeout(timer));
}

const ART = 400;
// The strip of pages is drawn as wide as the player.
const WIDE = 1440;

export function dg_art(url) {
  const image = new Image();
  image.crossOrigin = 'anonymous';
  image.referrerPolicy = 'no-referrer';
  image.onload = () => {
    try {
      const most = url.startsWith('brand/') ? WIDE : ART;
      const scale = Math.min(1, most / Math.max(image.naturalWidth, image.naturalHeight));
      const w = Math.max(1, Math.round(image.naturalWidth * scale));
      const h = Math.max(1, Math.round(image.naturalHeight * scale));
      const canvas = Object.assign(document.createElement('canvas'), { width: w, height: h });
      const ctx = canvas.getContext('2d', { willReadFrequently: true });
      ctx.imageSmoothingQuality = 'high';
      ctx.drawImage(image, 0, 0, w, h);
      app.art(url, new Uint8Array(ctx.getImageData(0, 0, w, h).data.buffer), w, h);
    } catch { app.art(url, new Uint8Array(), 0, 0); }
  };
  image.onerror = () => app.art(url, new Uint8Array(), 0, 0);
  image.src = url.replace(/^http:\/\//, 'https://');
}

// ---- the account, on a site that has them ----
//
// On greatfriendsgames.com the site adds a script to this page that carries the library to and
// from the signed-in person's account: this only sends and hears events on window. Anywhere else
// nobody answers.

let siteThere = false;

export function dg_watch_site() {
  window.addEventListener('gfg:ready', () => { siteThere = true; app.site_ready(); });
  window.addEventListener('gfg:dogear-reply', (e) => {
    siteThere = true;
    const { request, status, body } = e.detail ?? {};
    app.site_replied(String(request ?? ''), Number(status) || 0, String(body ?? ''));
  });
}

// Sent whether or not the site's script has been heard from: it may have said it was ready
// before this was here to listen, and its answer is then the first sign of it.
export function dg_send_sync(request) {
  window.dispatchEvent(new CustomEvent('gfg:dogear', { detail: request }));
  return siteThere;
}

export function dg_show_catalog_link() {
  return location.hostname === 'dogear.stream';
}

export function dg_open_url(url) {
  const target = new URL(url);
  if (target.protocol !== 'https:' && target.protocol !== 'http:') return;
  const link = document.createElement('a');
  link.href = target.href;
  link.rel = 'noopener noreferrer';
  link.target = '_blank';
  link.click();
}

export function dg_open_catalog() {
  location.assign('https://greatfriendsgames.com/');
}

export function dg_sign_in() {
  window.dispatchEvent(new CustomEvent('gfg:signin'));
}

// The bridge says so where the app has an address of its own (dogear.stream).
export function dg_can_sign_out() {
  return 'gfgSignOut' in document.documentElement.dataset;
}
export function dg_sign_out() {
  window.dispatchEvent(new CustomEvent('gfg:signout'));
}

// The open screen, for this tab only: a reload keeps it, a new visit starts on Continue.
const WAY_KEY = 'dogear.way';
export function dg_way() {
  try { return sessionStorage.getItem(WAY_KEY) ?? undefined; } catch { return undefined; }
}
export function dg_save_way(way) {
  try { sessionStorage.setItem(WAY_KEY, way); } catch {}
}

export function dg_forget(key) {
  try { localStorage.removeItem(key); } catch {}
}

export function dg_upload_books(account) {
  window.uploadBooks(account, () => app.uploaded_books());
}
