# Dog Ear: the plan

Written 31 December 2026, with the first prototype.

## Why

YouTube Music is built around what else you could play. Dog Ear is built around what you are
playing. The first screen is the list of things you have started; the shows you follow come next;
finding something new is a separate tab you visit when you want to.

What it takes from the players people like, from general knowledge of them rather than a fresh
hands-on review:

| From | Taken | Left |
|---|---|---|
| Overcast (iPhone) | Resume a little earlier after a break. Next and previous on headphones skip within the episode | Recommendations |
| Castro (iPhone) | A queue you build yourself is the only thing that plays next | An inbox to sort every day |
| Pocket Casts (both) | A speed for each show, the same place on every device | Discover, charts |
| AntennaPod (Android) | No account needed, your feeds are yours | Long settings pages |
| Audiobook apps | A book is one thing, at the chapter you reached | The shop |

## Decided with Lars

- The name, and that the app opens on the shelf of what is in progress.
- In the Tesla, the car plays the sound. A phone remote was offered and not chosen.
- Books come from your own files, LibriVox and pasted links, not from Audible or Libby, which are
  copy-protected.

## What the prototype settled

- **Most podcasts need no server.** Apple's directory lists a show's 200 latest episodes to any web
  page, even when the show's own feed refuses (NPR's does). It is also small: The Daily's feed is
  20 MB. Sound plays straight from the show's host.
- **What does need a server:** pasted feeds whose host refuses web pages, and episodes older than
  the latest 200 of such a show.
- **Book search works from the browser** through the Internet Archive.

## Steps

1. **The prototype** (built): library, search, links, files, player, queue, car view, in a browser.
2. **Try it in the car and on phones.** Three things only real devices can answer:
   - Does the sound keep going when the Tesla shifts into Drive? Its manual says browser audio
     continues when the browser is minimized; accounts of driving disagree. If it stops, the
     fallback is the phone playing over Bluetooth with the car as its remote.
   - Do the steering wheel's buttons reach the page?
   - Does an iPhone go on to a book's next chapter with the screen locked, installed on the Home
     Screen? WebKit has open reports of trouble here.
3. **On Great Friends Games, with your account** (built). Served at `/play/dogear/`. The page's
   bridge carries the library to the signed-in person's rows in D1. Details below.
4. **Link the other copies.** GitHub Pages and a desktop app show a short code; you approve it on
   the site while signed in; that copy gets its own key, which you can take away. No password is
   ever typed into Dog Ear.
5. **Your files everywhere.** Uploaded privately to R2, only for invited people, with a size limit
   each. This is the one step with a running cost.
6. **A desktop app** in the Launcher. Needs its own streaming and speed change without the voice
   rising, which a browser gives for free.

## Step 3 in detail

- **What is kept:** shows followed (address, kind, title, speed), the place in each started episode,
  and the queue. The car view belongs to the device. Episode lists are not kept, but an episode you
  are in the middle of travels with its place, so it can be resumed before its show has been read.
- **Merging:** the newest change of each entry wins, entry by entry, and something removed leaves a
  dated mark so that another device doesn't bring it back. `dogear-core/src/sync.rs` has the rules.
- **When:** on opening, on every change and pause, and each minute while playing.
- **A shared browser:** each account has its own copy there, and changes carry the account they were
  made under, so one person's listening can't land in another's.
- **Private feeds:** their addresses are stored in the account. The Add screen says so first, and
  the site keeps requests out of its logs.
- **Not built: the feed helper**, a signed-in-only endpoint that reads one feed whose host refuses
  web pages. It must refuse private network addresses, anything that isn't a feed, and large
  answers, or it becomes a proxy for strangers.

## Left out on purpose

Recommendations, charts, ratings, comments, listening statistics, clips to share, and transcripts.
