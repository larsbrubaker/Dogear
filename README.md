# <img src="web/public/icon-192.png" width="44" alt="" /> Dog Ear

A podcast and audiobook player that opens on what you are listening to. No recommendations, no
charts, nothing to buy: your shows, your place in each, and a play button.

[![Dog Ear](readme_hero.png)](https://larsbrubaker.github.io/Dogear/)

**[Open Dog Ear](https://larsbrubaker.github.io/Dogear/)** · in a car, open
[Dog Ear in the car view](https://larsbrubaker.github.io/Dogear/?car) and bookmark it.

This is an early prototype. It runs in a browser on a phone or computer.

## What it does

- **Continue** is the first screen: everything you have started, latest first, each with its time
  left. A book appears once, at the chapter you have reached.
  In the middle of a book, an album or a playlist, the tab opens that first. Loading the page
  again opens it where you were.
- **Add** searches podcasts and free LibriVox audiobooks, takes a feed or audio address, and takes
  your own files. Several files chosen together become one book, in numbered order.
- **Playing** remembers your place through closing the page, steps back a few seconds after a
  break, keeps a speed for each show, and has a sleep timer.
- **Up next** is your own queue. When it is empty a book goes on to its next chapter and a podcast
  stops.
- **Car view** has a large player and the last few things you were listening to, and no typing.

Audible and Libby books are copy-protected, so no other player can play them.

## Books read to you

Dog Ear reads classic books aloud, on your own device, in any of six voices: search for one by title
or author, or look through them on **Add**.
[Phonon](https://huggingface.co/gradium/phonon-31m-en) makes the sound in the browser, on the
graphics chip where it can. It gets the voices once (65 MB), then makes the chapter you are on and
the next two, and keeps those until you are past them. Each voice has a recorded sample to hear
first, and another can be chosen at any point. Nothing you hear is sent anywhere. The texts are from [Standard Ebooks](https://standardebooks.org).

On Great Friends Games it also has the music from the games there. Make playlists of it: any songs,
in your order, and it stops at the end.

## Where your data is

In your browser. The library is in `localStorage` and added files are in IndexedDB. Searches go to
Apple's podcast directory and the Internet Archive; sound comes straight from each show's own host.
Clearing the browser's data clears your library.

On [Great Friends Games](https://greatfriendsgames.com/dogear) you can sign in, and your shows, your
place in each, your queue and your playlists are kept in your account too, the same on every device. Your own files
stay in the browser you added them to.

Treat a private feed's address as a password. Dog Ear never logs it. Signed in, it is kept in your
account with the rest of your library.

## Build it

Dog Ear needs [agg-gui](https://github.com/larsbrubaker/agg-gui),
[agg-rust](https://github.com/larsbrubaker/agg-rust) and
[tess2-rust](https://github.com/larsbrubaker/tess2-rust) checked out beside it, as
[rust-apps](https://github.com/larsbrubaker/rust-apps) does.

```sh
cargo test
wasm-pack build dogear-web --target web --out-dir ../web/public/pkg --no-typescript
cd web && bun install && bun run dev    # http://localhost:5173, and your network address for a phone
```

MIT licensed. The voices are Gradium's Phonon, under Apache 2.0; `web/scripts/get-voice.ts` downloads
them when the page is built, and `web/scripts/get-books.ts` the books, which `scripts/make_books.py`
makes from Standard Ebooks' repositories. The text face is [Inter](https://rsms.me/inter/), under the SIL Open Font License.
