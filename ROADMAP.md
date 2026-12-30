# Roadmap

What is still to build, and what is known to be broken. Nothing else lives
here: how things work is in [CLAUDE.md](CLAUDE.md), and what shipped is in
[RELEASE-NOTES.md](RELEASE-NOTES.md). Take an item off when it ships.

**Release:** 2.4.0 Flying Frog, at couchfrog.com.
**Next:** 2.5.0 Moor Frog, from `main`.

## Since 2.0 opened

- **The calendar app's name and address**, when the owners have them, and
  an `/apps` page for it.
- **HSTS preload.** couchfrog.com opened to everyone on 2026-12-11 and
  already sends `Strict-Transport-Security` for two years with
  `includeSubDomains`. After a few weeks of HTTPS only, add `preload` to
  that header in `deploy/caddy/Caddyfile` (both places), re-run
  `install.sh` on production, and submit couchfrog.com at
  hstspreload.org. Every name under it must stay HTTPS for good: leaving
  the list takes months.
- **Two database copies to delete.** Before wrong book titles were taken
  out on 2026-12-22, each server's database was copied to
  `/home/ubuntu/frog-*before-books-cleanup-20261222.db`. Delete both once
  the release that keeps comics and manga out of Books is live.

## To build

- **The phone's title page from the drawing** (Figma, "CouchFrog -
  buttons and phone rework", approved 2026-12-20). Built: the five tabs
  and You, Home's compact list, search docked over the tabs, Library as
  rows with its switch, a title's actions in a bar once its own buttons
  scroll away, shelves face out. Not built: the drawing's title page that
  fills the screen with no tab bar; the page keeps its hero and tabs.
- **A hero from your own library.** Events make themselves from what is in
  cinemas and coming to them. Still to build: a countdown for a film or
  season from the account's library or watchlist, or the next part of
  something seen, that comes out within 45 days. Needs the release days
  per account (`release::FOLLOWED`, `airing::film_opens`) read into
  `/api/home`.
- **An event made by hand.** Since events make themselves an administrator
  can only take one away or put it back. Give Administration a way to add
  one for a title the rules do not pick (a season, a small film).
- **Volumes Hardcover lists oddly.** Its series do not say their language,
  so a translated printing can list beside the English ones (Katz und Maus,
  a French Planetes). Rurouni Kenshin finds only its VIZBIG set, and Death
  Note fifteen.
- **A manga's edition in a backup.** Its volumes ticked by hand travel; which
  edition someone follows does not.
- **Light novels in Stats** count with manga, not with books.
- **Search by a romaji name.** "oyasumi punpun" still brings one volume into
  Books, a Naruto light novel answers "uzumaki", and "maus" finds Bruce Mau
  among People.
- **Comics, a half of their own on the Bookshelf.** Stats has one; the
  Bookshelf keeps comics among the books.
- **Shelves:** a Seen button for a show not started yet (the shelf's
  answer names no first episode that is out), a description and a Share
  button for a shelf (there is no such data).
- **What the drawings show and the server cannot answer yet** (Figma of
  2026-12-20, each left out of its page rather than faked):
  - People: a third line on each card (taste match, what they are watching
    or reading, how many films). `PersonSummary` carries none of it.
  - Notifications: Watched on a new-episode line (tick it from the list),
    Follow back on a new-follower line, and a switch for film releases
    apart from episodes (Frog has one releases setting).
  - A studio's titles newest first: they are paged in TMDB's order, so a
    sort needs the server.
  - Remind me, on a watch order's part that is not out yet and on an event.
  - Compare: "You agree most on", by genre.
  - Import: a short line per source ("Viewing activity"); the cards cut the
    long instruction to one line.
- **Where a page still differs from its drawing** (Figma of 2026-12-20):
  - Settings → Appearance: under the themes the drawing has one "Look"
    group; the page keeps Glow, Transparency, Mascot, Cards and Title
    pages apart, and Account's rows keep their icon tiles.
  - The sign-in sheet over a page is the full sign-in screen (mascot,
    Keep me signed in, Forgot password); the drawing is a compact form.
  - New shelf has no "Kind of shelf" line over its three choices.
  - Welcome on a phone keeps the tab bar, which the drawing leaves out;
    leaving by a tab counts as welcomed.
  - "Seen it" marks at once with Undo (2.3.0); the drawing asks when.
    The owners decide which stands.
- **Badges open by kind**, the drawing lists them newest first. The default
  is `lib/badge-board.ts`'s and also decides what the address means;
  change it there if the owners want the flat list.
- **A title added from a phone's search rows leaves the list** it was
  added from, and is not in a fresh answer for the same words either.
  Seen on 2026-12-20 with "Jodorowsky's Dune"; it looks like the server's
  ranking once the title is in the catalogue. Not looked into.
- **Books Hardcover does not have** stay Open Library's (`older_books`
  asks again each week). Three on the development copy: a One Piece
  colouring book, The Bible of Cock and a Dr. Dre biography.
- **Books:** a "Based on…" picker on a film's page (the server already takes
  the pair), and a page for a book's author.
- **Read a preview on a book's page.** Google's embedded viewer opens a
  book by ISBN without a key, but it loads a script from google.com at run
  time, which the no-runtime-CDN rule and the CSP both refuse today. The
  owners decide whether a click-to-load viewer is worth that exception;
  until then the page links to Google Books.
- **Search:** forgive a typo in a film, show, anime or manga name
  ("intersteller"): TMDB and AniList match whole words only. Books are put
  right from the words Frog's book index knows (`index::spelled`); the
  others need a list of known names to do the same, such as the titles
  Frog keeps and Airing's shows. Give the Anime, Manga and Books tabs a next page (AniList's `page`, Open
  Library's `offset`); they stop at the first today. Link a book's card to
  its film in the list itself, not only on the two pages.
- **Records that are not books, on the Open Library path.** With
  Hardcover answering, they rarely show; when a search falls to Open
  Library, fan fiction and Literature Connections study editions can
  still list.
- **Books Open Library files under another name** are not found by the
  name on the cover: Septology is "Other Name" there, The Discomfort of
  Evening is "Discomfort of the Evening". An English edition's title is
  already read; these need the work's other titles or a second ask.
- **A namesake with nothing on its record** still stands under the book:
  Henry Rivers' The Kite Runner and Jennifer Lawrence's The Hunger Games
  carry no subject or publisher that says what they are. Their few logs
  against the book's thousands are all there is to go on, and a real book
  by someone else under the same name looks the same.
- **A series Wikidata does not know** stays unlisted under its name. Open
  Library's own series field covers the big ones, and Wikidata is asked
  about the books a search lists; a series neither names is found only by
  its books' own names.
- **A book's year and author are Open Library's, right or wrong.** It Ends
  With Us reads 2012 and A Little Life 2008, and a translator is sometimes
  listed as the author. A second source for the first year (the earliest
  English edition, or Wikidata by the work's key) would settle most.
- **A well-read book with the words in the middle of its name** ranks under
  little-read ones that start with them: The Adventures of Sherlock Holmes
  is ninth for "sherlock holmes".
- **Check the phone score on the live site** with PageSpeed Insights after
  the next release: the front page and a title's page. Lighthouse on a
  development laptop sees the page uncompressed (the antivirus), over
  HTTP/1.1, and counts a fresh browser's first frames as the page
  blocking. See "What Lighthouse on this laptop cannot say" in CLAUDE.md.
- **Home draws its hero's picture last.** A title's page now arrives with
  its backdrop (`seo::title_backdrop`); the pictures of Home's carousel are
  still asked for only once the app has `/api/home`. The server could name
  the first few the same way for a signed-in page. A
  title with no backdrop (most books) also still draws its largest thing,
  the name or the logo, only after the scripts.
- **Home's opening, the owners' calls.** The rows and the bar wait for the
  opening's end and then fade in; letting them in as the covers land would
  show Home 1.15 s sooner, and looks different. It also plays on a reload
  and on Back, and waits 3.5 s for a slow answer before giving up.
- **Home's hero, small things.** Under about 530 px in a window with a mouse,
  Pause lies over Next on a title with two buttons. Opened in a background
  tab, the name is in its corner before the covers rise. A window wider than
  about 3,800 px and short runs out of covers at its edges. Without WebGL a
  title with no picture is a broken image. Coming back to Home decodes every
  poster again.
- **The first layout of a page takes 55 ms on a laptop** whatever is on
  it (177 or 1,003 boxes made no difference), four times that as a phone
  profile counts it. Not yet known why: the 113 kB of styles the page
  carries, the variable text face's first use, or `text-wrap: balance`.
- **Search draws its later cards in groups of eight** on a first load,
  which moves what is under them (a layout shift of 0.03 on a phone).
  Hold each group's room, as a row does.
- **Textbooks Open Library does not file as one** still show in a book
  search ("calculus" keeps six). It needs a second signal, such as the
  publisher being an academic house.
- **Shown nowhere yet, already in the answers:** a season's overview and
  poster, an episode's TMDB score, videos that are not trailers, TMDB's
  keywords, AniList's tags and rankings, a collection's overview.
- **One reading of each provider answer.** AniList's display name is worked
  out in three places (`media::name_of`, `client::media_name`, inline in
  `routes/browse.rs`), its picture path in two, TMDB's credits are read
  three times and `release_dates` twice.
- **The 2.0 look-through:** every page as a visitor and signed in, on a
  phone and a desktop, was screenshotted in Glass and Glass Light on
  2026-12-22 and fixed. Pond, Ember and Aurora, and loading and error
  states, are still to look through.

- **Watch orders, what the sources leave out.** Shrek's order lacks Puss
  in Boots: The Last Wish, which Wikidata files in no series or franchise
  with it. Naruto's films read as "this title" because the anime map links
  them to the show. The Witcher's books hold places such as 1.5 and 2.5 in
  their series, read in order but shown without the number. A season
  AniList splits is drawn as its parts, but its episode ratings grid keeps
  TMDB's numbering. Dune (1984)'s order now holds only its own tellings
  (the miniseries), and the Villeneuve films stand apart; the owners
  decide whether a remake should name its original's line under Related.
- **Watch orders, by hand.** `watch_order_override` fixes a wrong entry
  (leave out, role, story place) but has no screen yet: add one to
  Administration. Where to watch reads `FROG_REGION` for everyone; let an
  account choose its country. Arcs inside a long show (One Piece's) are not
  modelled: they would need a table of their own.

- **Install on a real phone.** The install guide was checked with a stand-in
  offer in a desktop browser only; try it on Android Chrome and on an
  iPhone. If Chrome ever offers before the app has started listening, catch
  `beforeinstallprompt` in `app.html` instead (its script hash is in
  `vite.config.ts`).
- **Someone else's library** shows no "new" or "next" on its posters:
  `SharedItem` has neither field.

### Security, left from the review of 2026-12-30

Three readers went through sign-in, who sees what, and the browser,
extension and server. What any account could misuse was fixed the same day
(CLAUDE.md, "What the security review of 2026-12-30 settled"). Still to do,
most serious first:

- **The extension logs for any page.** With its defaults a page that plays a
  three-minute video and names a film in its JSON-LD writes a watch into the
  account. Log without asking only on a domain the person has confirmed once.
- **Pictures are read without a ceiling.** `images::fetch_remote` and
  `Tmdb::fetch_image` read any size, and `image::load_from_memory` decodes
  without limits, four at once in 320 MB: cap the bytes and the pixels. Take
  a picture's type from its bytes (`images::sniff`), not from its host, and
  check the budget in `images::keep`, not only every half hour.
- **The page's header policy allows inline script.** The hashes are a meta
  tag that starts under the server-written head. Put them in Caddy's header
  and drop `'unsafe-inline'`; then a slip in `seo.rs` is no longer a hole.
- **Two-factor is switched on with a session alone** (`two_factor::start`),
  and nobody can clear it for someone locked out. Ask for the password, and
  give an administrator a way to clear it.
- **A password change keeps the extension's tokens and the calendar feed.**
  A reset ends the tokens since 2026-12-30; a change should offer to.
- **An address never confirmed is held for good** (`signup::email_taken`),
  and sign-up says which addresses have an account. Remove an unconfirmed
  account when its link runs out.
- **Anyone can hold an account at the sign-in wait** with eight wrong tries
  every ten minutes on its name. Count against the account once it is
  found, and let the right password through.
- **Signed-in accounts have no request limit**, so signing up steps round
  the one that guards the providers' quotas. One limit per account in `Auth`.
- **Password checks run on the async workers** (Argon2, 19 MiB each): move
  them to `spawn_blocking` behind a small semaphore.
- **Reports have no limit**: one open report per reporter and account.
- **Caddy** (reaches the server only by re-running `install.sh`): leave
  `code=` and the feed's code out of the log, send `X-Forwarded-Host {host}`
  upstream, and use a zone certificate for Authenticated Origin Pulls in
  place of Cloudflare's shared one.
- **`/api/` answers carry no `Cache-Control`**: privacy at the edge rests on
  a rule in Cloudflare's dashboard. Send `private` by default.
- **Releases**: pin the workflows' actions to commit hashes, give `ci.yml`
  `permissions: contents: read`, and have the server pull an image by digest.
- **Any member links or parts a film and its book** (`link_adaptation`,
  `unlink_adaptation`), for everyone.
- **Small ones**: a moderator can switch on an account an administrator
  switched off; a badge hidden from beside the name still shows its holder
  count to anyone; pins stay when a library is hidden; an avatar keeps its
  EXIF; block, mute and report answer differently for a private name; a
  doubly encoded `..` leaves AniList's folders (same host); the extension
  takes an `http://` address (needed on a home network) and its popup
  commands do not check who sent them; undo carries `logged_at` from the
  browser; the first-run setup can be won twice at once on an empty instance.

## Known issues

- **A title opened by its provider address stops Playwright's WebKit.**
  `/title/movie/841` as the first page crashes the page in WebKit on
  Windows, on the live 2.3.2 site as well (seen 2026-12-19); `/t/{id}` and
  a click from Search do not. Not yet tried on a real iPhone: open such a
  link there before reading anything into it.
- **A book that is not out yet is not found without Hardcover.** Open
  Library keeps such a book (This Immortal Heart, 2026) with no cover, no
  language and no readers, and a book search lists only works with a cover.
  With `HARDCOVER_TOKEN` set it is found. Listing a coverless work that is
  named exactly and new would need an exception in `sift`, `literature`
  and the book index.
- **chrono and chrono-tz are marked unmaintained** (RUSTSEC-2026-0543,
  RUSTSEC-2026-0555). No fixed release exists; moving off them is its own
  piece of work, wherever dates and zones are read.
- **The database file does not shrink.** SQLite reuses freed pages; a
  `VACUUM` with the instance stopped gives the space back.
- **Comic volumes, what is left (2026-12-23).**
  - Volumes 21 on of Invincible's Definitive Edition, which neither
    Hardcover nor Open Library has yet. They come by themselves once either
    lists them. The cover of 13 is in the app by hand; take it out
    (`images::INVINCIBLE_13`) once either has it.
  - A volume opened from a search before its comic's volumes were ever read,
    with Hardcover slow, opens as a title of its own; the worker joins it
    once it is kept (`volumes::comic_opened`).
- **Left from the review of the comics release (2026-12-22).** Fixed in
  the release itself: joining volumes kept as books, a comic's two series
  joined without its reads, a volume press taking chapters back, Metron's
  reader stalling or spending the day's calls. Still open, none of them
  losing data:
  - Comics search is empty without `METRON_API_KEY` even with Hardcover's
    key (`comics::search` returns before Hardcover is asked), while the
    Comics start page still lists Hardcover's. Decide which it should be.
  - A volume joined from a book is ticked on the day it was joined, not the
    day it was read, and a reader who follows another printing keeps the
    book (`volumes::gather_strays`).
  - Un-ticking a hand-ticked volume of a finished manga sets its chapters
    to 0 (`volumes::tick`); Undo puts them back, a second press does not.
  - Metron: a series' issues are asked twice when its page opens (issues
    and universe), a "slow down" answer is not counted by `Pace`, and the
    day's count starts over on a restart. Each server needs a key of its
    own, since each counts alone.
  - A Hardcover answer slower than 1.5 s is dropped and asked again
    (`comics.rs`, the series of a graphic novel); ask it in a task, as
    `hardcover::search` does.
  - Rules that may hide a prose book, not checked against live data: the
    subject "superheroes", the houses "marvel" and "dark horse books"
    (`literature.rs`), and any genre holding "comic", which "Comic
    Fantasy" does (`hardcover/forms.rs`).
  - A page count Hardcover changes later is written without rescaling how
    far a reader is (`catalog::update_title`).
  - No test yet for Metron's `call` and reader, for `PUT /api/t/{id}/volume`
    without a session, or for another account staying untouched by a tick.
- **Volumes Hardcover does not have (2026-12-28).** All 307 manga and light
  novels kept on the live site were gone through. Where a volume has no
  cover, or a manga lists fewer than AniList counts (_Rainbow_, _Vampire
  Dormitory_, _Detroit Metal City_, _Dragon Quest: The Mark of Erdrick_),
  Hardcover has no such book. A second source for volumes would have to be
  free and keyless; none is known yet.
- **After the search pages ship:** press Validate fix in Google's Search
  Console, and look at Bing's Webmaster Tools two weeks later.
