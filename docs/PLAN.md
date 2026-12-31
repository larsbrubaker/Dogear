# Dogear: the plan

Written 31 December 2026, with the first prototype.

## Why

YouTube Music is built around what else you could play. Dogear is built around what you are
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
3. **On Great Friends Games, with your account.** Served at `/play/dogear/`. The page's bridge
   carries the library to the signed-in person's rows in D1, as it does for 7 Minute Workout.
   Details below.
4. **Link the other copies.** GitHub Pages and a desktop app show a short code; you approve it on
   the site while signed in; that copy gets its own key, which you can take away. No password is
   ever typed into Dogear.
5. **Your files everywhere.** Uploaded privately to R2, only for invited people, with a size limit
   each. This is the one step with a running cost.
6. **A desktop app** in the Launcher. Needs its own streaming and speed change without the voice
   rising, which a browser gives for free.

## Step 3 in detail

- **What is kept:** shows followed (address, kind, title, speed), progress for each started
  episode, the queue, and settings except the car view, which belongs to the device. Episode lists
  are not kept; each device reads them itself.
- **Merging:** each progress entry carries the time it changed, and the newer wins, entry by entry.
  Following and removing a show need the same, so a removal must leave a dated mark, or another
  device would bring the show back. That mark is not in the saved format yet.
- **When:** on opening, on pause, on an episode's end, and every minute or so while playing. That
  is what lets the car pick up where the phone stopped.
- **Private feeds:** their addresses would be stored in the account. They must stay out of logs,
  and the person should be told before the first one is saved.
- **The feed helper:** a signed-in-only endpoint that reads one feed and returns it. It must refuse
  private network addresses, anything that isn't a feed, and large answers, or it becomes a proxy
  for strangers.
- **Whose changes:** a shared browser must not put one person's library into another's account. 7
  Minute Workout's account key solves this; use the same one.

## Left out on purpose

Recommendations, charts, ratings, comments, listening statistics, clips to share, and transcripts.
