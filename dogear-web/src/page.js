// The page's half of Dogear: the sound, the files you add, and reading addresses.
//
// One plain <audio> element plays everything. It is not routed through Web Audio, because
// phones silence that when the screen locks. Its events go straight to the app, not through the
// frame loop, which stops while the page is hidden: that is how a book goes on to its next
// chapter with the phone in a pocket.
//
// Nothing here logs an address: a private feed's address is its password.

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

export async function dg_play(media, from, speed, title, show, art) {
  const mine = ++turn;
  ready = false;
  startAt = from;
  wanted = true;
  if ('mediaSession' in navigator) {
    const artwork = art ? [{ src: art, sizes: '400x400' }] : [];
    navigator.mediaSession.metadata = new MediaMetadata({ title, artist: show, album: 'Dogear', artwork });
  }
  let url = media;
  if (media.startsWith('file:')) {
    const blob = await files('readonly', (store) => store.get(media.slice(5))).catch(() => null);
    if (mine !== turn) return;
    if (!blob) { app.failed(); return; }
    if (objectUrl) URL.revokeObjectURL(objectUrl);
    url = objectUrl = URL.createObjectURL(blob);
  } else {
    // A secure page may not play from an insecure address; nearly every host answers both.
    url = media.replace(/^http:\/\//, 'https://');
  }
  audio.src = url;
  audio.defaultPlaybackRate = speed;
  audio.playbackRate = speed;
  audio.addEventListener('loadedmetadata', () => {
    if (mine !== turn) return;
    if (startAt > 0) audio.currentTime = startAt;
    ready = true;
  }, { once: true });
  if (wanted) start();
}

export function dg_resume() { wanted = true; start(); }
export function dg_pause() {
  wanted = false;
  if (audio.paused) app.paused();
  else audio.pause();
}
export function dg_seek(to) { if (ready) audio.currentTime = to; else startAt = to; }
export function dg_speed(speed) { audio.defaultPlaybackRate = speed; audio.playbackRate = speed; }
export function dg_stop() {
  turn += 1;
  ready = false;
  wanted = false;
  audio.pause();
  audio.removeAttribute('src');
  audio.load();
}

function tellPlace() {
  if (!('mediaSession' in navigator) || !(audio.duration > 0) || !isFinite(audio.duration)) return;
  try {
    navigator.mediaSession.setPositionState({
      duration: audio.duration,
      position: Math.min(audio.currentTime, audio.duration),
      playbackRate: audio.playbackRate,
    });
  } catch {}
}

function listen() {
  audio.addEventListener('timeupdate', () => {
    if (ready && !audio.ended) app.time(audio.currentTime, audio.duration);
  });
  audio.addEventListener('playing', () => { if (ready) { app.playing(); tellPlace(); } });
  audio.addEventListener('waiting', () => { if (ready) app.waiting(); });
  audio.addEventListener('seeked', tellPlace);
  audio.addEventListener('ratechange', tellPlace);
  // The end of a track pauses too, and is told as its end.
  audio.addEventListener('pause', () => { if (ready && !audio.ended) app.paused(); });
  audio.addEventListener('ended', () => { if (ready) { ready = false; app.ended(); } });
  audio.addEventListener('error', () => {
    if (!audio.getAttribute('src')) return;
    ready = false;
    if (wanted) { wanted = false; app.failed(); }
  });

  // A phone lets a page play sound only once a tap has started some. The app hears of a tap a
  // moment after it happened, so the first one starts a moment of silence here and now.
  const unlock = () => {
    for (const kind of ['pointerup', 'touchend', 'keydown']) window.removeEventListener(kind, unlock, true);
    if (audio.getAttribute('src')) return;
    audio.src = 'data:audio/wav;base64,UklGRiQAAABXQVZFZm10IBAAAAABAAEAQB8AAEAfAAABAAgAZGF0YQAAAAA=';
    audio.play().catch(() => {});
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

export function dg_start(calls) {
  app = calls;
  listen();
}

// ---- reading ----

const PATIENCE_MS = 30000;

export function dg_fetch(ticket, url) {
  const stop = new AbortController();
  const timer = setTimeout(() => stop.abort(), PATIENCE_MS);
  fetch(url, { signal: stop.signal, credentials: 'omit', referrerPolicy: 'no-referrer' })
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

export function dg_art(url) {
  const image = new Image();
  image.crossOrigin = 'anonymous';
  image.referrerPolicy = 'no-referrer';
  image.onload = () => {
    try {
      const scale = Math.min(1, ART / Math.max(image.naturalWidth, image.naturalHeight));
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

export function dg_asked_for_car() {
  return new URLSearchParams(location.search).has('car');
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

export function dg_sign_in() {
  window.dispatchEvent(new CustomEvent('gfg:signin'));
}

export function dg_forget(key) {
  try { localStorage.removeItem(key); } catch {}
}
