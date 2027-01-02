# <img src="web/public/icon-192.png" width="44" alt="" /> Dog Ear

A podcast and audiobook player that opens on what you are listening to. No recommendations, no
charts, nothing to buy: your shows, your place in each, and a play button.

**[Open Dog Ear](https://dogear.stream/)** · [Download for Mac](https://github.com/larsbrubaker/Dogear/releases/latest)

Use Dog Ear on your phone, in a browser or as a native Mac app. Rust Apps Launcher
0.2.6 or later offers **Install** on macOS.

## Continue on another device

On the Mac, choose **Library → Connect to Great Friends Games**. Approve the connection
in the browser. On your phone, sign in at [dogear.stream](https://dogear.stream/) with
the same account. Choose **Continue** to resume. Pause before switching devices so the
latest position has time to sync.

The Mac app bundles 181 classics. It uses the same six Phonon voices as the website.
Sign in to download the model (65 MB) and your chosen speaker when you first listen. Both are cached for offline listening. Reading silently needs neither.
Your narrator choice syncs per book. Text size,
reading mode and appearance stay on that device. The shared bookmark includes a passage
position when available, so it can follow a different narrator. Audio files you add
stay on the device where you added them. Changes made offline wait for a connection.
Signing out on the Mac leaves the website signed in.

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

Audible and Libby books are copy-protected, so no other player can play them.

## Reading and listening

Open a built-in classic and choose **Read** to start without loading a voice. Tap the center of the page to slide the controls away and fill the screen with text. Tap the center again to bring them back. Swipe left or tap the right edge to go forward. Swipe right or tap the left edge to go back.
**Prev** and **Next** also turn pages. Use **A−** and **A+** to resize the text. The line below
the page shows the chapter, page within the chapter and progress through the whole book.

**Read along** follows the narration and highlights only the current line. **Read to me** shows
the cover and the full player. Switching between these two keeps the audio running or paused.
Choosing **Read** pauses the voice. Going from **Read** to either listening mode starts at the
saved place. Dog Ear remembers the mode and text location on this device. Passage boundaries
are timed as the voice reads. Positions inside a passage and in older recordings without timings
are estimates. LibriVox and imported audio stay in the player because they have no matching text.

Tap the cover beside the text to enlarge it. Tap again to return. When chapter lengths
are available, the strip of page edges shows the whole book. Chapter marks divide it by
duration and a red ribbon marks your place. Drag to preview, release to jump, or slide
well above or below the strip to cancel. The curved arrow at the top returns to your
previous spot during this session.

**Library** searches titles, authors and playlist names locally. Filter by type and tap a
section heading to fold it. Searching reveals matches even in folded sections. The microphone
on the on-screen keyboard transcribes on this device. The first tap asks for microphone access
and downloads the Whistle model, which is cached for reuse.

**Library → Appearance** follows the system by default. Choose **Light** or **Dark** to
override it on this device.

## Books read to you

Dog Ear reads classic books aloud, on your own device, in any of six voices: search for one by title
or author, or look through them on **Add**.
[Phonon](https://huggingface.co/gradium/phonon-31m-en) makes the sound in the browser, on the
graphics chip where it can. The browser downloads the model after sign-in, then makes the chapter you are on and
the next two, and keeps those until you are past them. Each voice has a recorded sample to hear
first, and another can be chosen at any point. Nothing you hear is sent anywhere. The texts are from [Standard Ebooks](https://standardebooks.org).

On Great Friends Games it also has the music from the games there. Make playlists of it: any songs,
in your order, and it stops at the end.

## Where your data is

On macOS the library and imported audio live in `~/Library/Application Support/Dog Ear/`.
The Mac keeps its Dog Ear sign-in in Keychain. In the browser, the library is in `localStorage` and added files are in IndexedDB. Searches go to
Apple's podcast directory and the Internet Archive; sound comes straight from each show's own host.
Clearing the browser's data clears your library.

On [Great Friends Games](https://greatfriendsgames.com/dogear) you can sign in, and your shows, your
place in each, your queue and your playlists are kept in your account too, the same on every device. Audio files stay on the device you added them to.

### Private books

On the website, sign in and choose **Add → Upload EPUB books**. Select one or
more unencrypted EPUBs with JPEG covers, review the list and confirm the upload.
Choose **View library** to read them. The website accepts up to 1.85 MB of
prepared data per book.

The Mac command-line importer converts compatible, unencrypted EPUB 2 novels to
reader text, chapter headings and a JPEG cover. Sign in through Library first.
Prepare files in a private working directory outside the source tree. From there,
run the following with the paths to your checkout and installed app.

```sh
umask 077
python3 /path/to/Dogear/scripts/import_epub.py /path/to/book.epub
"/path/to/Dog Ear.app/Contents/MacOS/dogear" --import-books book.dogear
```

Importing uploads the prepared book to your connected Great Friends Games account.
Open Library on another signed-in device to read it. Keep the original EPUB for
its layout, illustrations and backup. The importer supports up to 50 private books
per account and 1.5 MB per prepared book. A SHA-256 checksum of the normalized
book data lets identical uploads share storage. Each account has separate access
and progress. Removing the last reference deletes the stored book.

Treat a private feed's address as a password. Dog Ear never logs it. Signed in, it is kept in your
account with the rest of your library.

## Build it

Dog Ear needs [agg-gui](https://github.com/larsbrubaker/agg-gui),
[agg-rust](https://github.com/larsbrubaker/agg-rust), [whistle-rust](https://github.com/larsbrubaker/whistle-rust) and
[tess2-rust](https://github.com/larsbrubaker/tess2-rust) checked out beside it, as
[rust-apps](https://github.com/larsbrubaker/rust-apps) does.

```sh
cargo test
wasm-pack build dogear-web --target web --out-dir ../web/public/pkg --no-typescript
cd web && bun install && bun run dev    # http://localhost:5173, and your network address for a phone
```

For the universal Mac app, use Xcode command line tools and the sibling checkouts
above. Use Rust 1.101.0. The native crate has a separate lockfile so the web build stays independent.
The first native release used agg-gui `7f1b1248`, agg-rust `1786c44c` and tess2-rust
`0101e734` in a standalone checkout.

```sh
(cd web && bun install --frozen-lockfile && bun run books)
cd dogear-native
export MACOSX_DEPLOYMENT_TARGET=12.0
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo test --locked
cargo build --release --locked --target aarch64-apple-darwin --target x86_64-apple-darwin
./package.sh
```

MIT licensed. The voices are Gradium's Phonon, under Apache 2.0; `web/scripts/get-voice.ts` downloads
them when the page is built, and `web/scripts/get-books.ts` the books, which `scripts/make_books.py`
makes from Standard Ebooks' repositories. The text face is [Inter](https://rsms.me/inter/), under the SIL Open Font License.
