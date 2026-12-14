# Roadmap

What is still to build, and what is known to be broken. Nothing else lives
here: how things work is in [CLAUDE.md](CLAUDE.md), and what shipped is in
[RELEASE-NOTES.md](RELEASE-NOTES.md). Take an item off when it ships.

**Release:** 2.0.0 Tree Frog, at couchfrog.com.
**Next:** Rain Frog, from `main`.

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

## To build

- **Books:** a "Based on…" picker on a film's page (the server already takes
  the pair), and a page for a book's author.
- **Drop retired tables and columns** in the release after 2.0: `invite`,
  `episode_state.rating`, `airing_state.shows`, `event_title`.
- **Read a preview on a book's page.** Google's embedded viewer opens a
  book by ISBN without a key, but it loads a script from google.com at run
  time, which the no-runtime-CDN rule and the CSP both refuse today. The
  owners decide whether a click-to-load viewer is worth that exception;
  until then the page links to Google Books.
- **Search:** forgive a typo ("intersteller"): TMDB and Open Library match
  whole words only, so it needs a second ask with the nearest known name.
  Give the Anime, Manga and Books tabs a next page (AniList's `page`, Open
  Library's `offset`); they stop at the first today. Link a book's card to
  its film in the list itself, not only on the two pages.
- **A series' name lists its books.** "mistborn" finds Mistborn and not The
  Well of Ascension, whose name does not hold the word. Open Library's
  search has no series field; Wikidata's "part of the series" (P179) on
  the first book is the likely source.
- **Books Open Library files under another name** are not found by the
  name on the cover: Septology is "Other Name" there, The Discomfort of
  Evening is "Discomfort of the Evening". An English edition's title is
  already read; these need the work's other titles or a second ask.
- **A tie-in with the book's own name** still stands under it: "the lord of
  the rings" lists two movie guides called The Lord of the Rings, "the
  hunger games" a film companion of that name, "the kite runner" its
  screenplay and a study guide, and "atomic habits" a copy by Phil Graham.
  The name says nothing; the publisher or the subjects might, and neither
  is on the search item yet.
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
- **A title's page draws its largest picture last.** Its logo or backdrop
  is asked for only once the app has the title, so the largest paint on a
  phone profile is 5.5 s where the front page's is 3.3. The server knows
  the title's backdrop when it writes the page's head (`seo::head_for`):
  name it there as an image preload, and write the title's name into the
  page the way the front page's heading is (`seo::front_heading`). Home
  is the same for its hero, but only an account sees Home.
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
  phone and a desktop, in all five themes, for spacing, type sizes, button
  styles and empty, loading and error states.

- **Watch orders, by hand.** `watch_order_override` fixes a wrong entry
  (leave out, role, story place) but has no screen yet: add one to
  Administration. Where to watch reads `FROG_REGION` for everyone; let an
  account choose its country. Arcs inside a long show (One Piece's) are not
  modelled: they would need a table of their own. Decide whether Agent
  Carter and Cloak & Dagger stay in the MCU's order; Wikidata places them
  there and the scoped leave-out list does not name them.

- **Install on a real phone.** The install guide was checked with a stand-in
  offer in a desktop browser only; try it on Android Chrome and on an
  iPhone. If Chrome ever offers before the app has started listening, catch
  `beforeinstallprompt` in `app.html` instead (its script hash is in
  `vite.config.ts`).
- **Acrylic menus and sheets.** Panes and bars have the grain; menus, sheets
  and dialogs (`--bg-float`) stay solid. Blurring them needs the blur on a
  layer behind each one, since a blur on the menu itself holds any Select
  opened inside it to its box.
- **Someone else's library** shows no "new" or "next" on its posters:
  `SharedItem` has neither field.

## Known issues

- **chrono and chrono-tz are marked unmaintained** (RUSTSEC-2026-0543,
  RUSTSEC-2026-0555). No fixed release exists; moving off them is its own
  piece of work, wherever dates and zones are read.
- **The database file does not shrink.** SQLite reuses freed pages; a
  `VACUUM` with the instance stopped gives the space back.
- **One AniList test is flaky.** `a_tmdb_outage_is_retried_not_left_for_the_person`
  races other tests over account 1's sync flag; it passes on a rerun.
