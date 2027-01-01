# Dog Ear

A podcast and audiobook player on agg-gui, in Rust and WebAssembly. README.md says what it does;
`docs/PLAN.md` says what is next and why.

## The point

It opens on what you are listening to. Nothing recommends, promotes or fills a gap: if there is
nothing to continue, say so. A podcast ending stops; only a queue or playlist the person made, or a
book's or album's own next part, plays by itself. Hold new features to that.

## Layout

- `dogear-core`: everything testable. `model` is the library and its rules (also the saved
  format), `feed` / `directory` read feeds and searches, `state` is what every tap and audio event
  does, `sync` merges the library with an account's, `platform` is the seam to the browser, `ui` is the screens.
- `dogear-web`: the browser. `src/page.js` has the audio element, IndexedDB files and fetching.
  `src/reading.js` decides which chapters to read aloud and keeps them. One wanted from far in is
  made from about there, so its sound has a `lead`: seconds before it that were never made.
- `web`: the page that loads it. `src/reader.ts` makes the sound of a chapter, `public/books` has the
  books' text, and `scripts/get-voice.ts` gets the voice. `public/samples` has each
  voice reading the same lines of Monte Cristo: recorded with the same engine, not made there.
- `shelf` lists what can be added without a search: the books read aloud, and the music of Great
  Friends Games, whose list and sound are in the site's repo (`site/assets/music`).

## Rules

- **All UI is agg-gui**, painted into the canvas. When agg-gui lacks something, add it there.
- **Playback must not depend on drawing.** The frame loop stops when the page is hidden, so
  chapter changes, saving and the sleep timer run from the audio element's events.
- **One plain `<audio>` element, never routed through Web Audio**: phones silence that when the
  screen locks.
- **Your place is never lost.** Save while playing, not only on close. A feed dropping an episode
  you started, a failed load or a late event must not move or clear it.
- **The account.** On greatfriendsgames.com the site's script joins the page and answers events on
  `window`: `gfg:dogear` (a request, JSON) and `gfg:signin` out, `gfg:ready` and `gfg:dogear-reply`
  in. The site's half of the rules is `gfg_site::dogear` in the site's repo; change both together.
  What to send is found by comparing, so a new thing to keep goes in `sync.rs`'s `marks`, never in
  the code that changes it. Nothing playing is ever interrupted by an answer.
- **An address can be a secret.** Private feeds carry a key in the address: never log one, show one
  in an error, or send one anywhere but its own host
  and the person's own account.
- Every tappable thing goes through `kit::tappable` with a name for screen readers. The car view
  has no typing and only large targets.
- Reproduce a bug in a failing test before fixing it. Files over 800 lines are due for splitting
  into real modules, not trimming.

- **Reading aloud happens on the listener's device**, never on a server, and what it needs comes from
  the page's own address. The voice reads numerals and "M." wrong, so `scripts/make_book.py` puts
  them into words. The in-app browser never starts its worker: try it in Chrome.

## Check

```sh
cargo fmt --check -p dogear-core -p dogear-web
cargo clippy --all-targets -- -D warnings
cargo clippy -p dogear-web --target wasm32-unknown-unknown -- -D warnings
cargo test                          # DOGEAR_SNAPSHOT_DIR=dir writes every screen as a PNG
cd web && bun run check
```

`Cargo.lock` written inside the rust-apps folder can pick up stray `[[patch.unused]]` entries that
break the Great Friends Games build. Write it from a clone with only the libraries beside it.

## The look of Dog Ear

The logo is a dark metal slab with a folded brass corner (`web/public/icon-*.png`), the mascot is a
dog folded from paper (`web/public/dog.png`), and pages cut to a sound wave are the third picture.
`docs/brand/brand.py` models all of them; render them again from it with Blender, for example
`Blender -b -P docs/brand/brand.py -- 4 icon`, and never with an image generator.
