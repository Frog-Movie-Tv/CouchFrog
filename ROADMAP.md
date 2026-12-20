# Roadmap

What is still to build, and what is known to be broken. Nothing else lives
here: how things work is in [CLAUDE.md](CLAUDE.md), and what shipped is in
[RELEASE-NOTES.md](RELEASE-NOTES.md). Take an item off when it ships.

**Release:** 2.2.0 Leopard Frog, at couchfrog.com.
**Next:** Mossy Frog, from `main`.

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

- **The look, drawn and waiting on the owners** (Figma, "CouchFrog -
  buttons and phone rework", 2026-12-19; nothing of it is built). Five
  button styles to choose from (A glass pill as today, B soft block, C
  white key, D chunky, E hairline caps). A phone app of its own: a tab bar
  of five, Home with the hero and Up next under it, a title's actions in a
  bar at the bottom, search docked over the tabs, Library as rows with a
  Watch, Read and Shelves switch. Shelves on a phone and a computer as
  covers face out on a ledge, in place of spines. Build what the owners
  pick, one page at a time.
- **A hero that fills itself.** Today an administrator makes each event.
  Drawn: a countdown for a film or season from the account's library or
  watchlist, or the next part of something seen, that comes out within 45
  days; "Out now" for 7 days after; what is trending when nothing is near;
  an event made by hand still first. It moves on by itself and can be
  swiped. Needs the release days per account (`release::FOLLOWED`,
  `airing::film_opens`) read into `/api/home`.
- **Before and next on a title's page.** Drawn as a strip under the name:
  what comes before (and whether it is seen), this one, what is next with
  its day. The watch order already knows all three
  (`WatchOrderCard.svelte`); the strip is a shorter drawing of it, and
  needs a not-yet-released next part's day.
- **Manga by the volume, with each volume's cover** (Vagabond, Berserk and
  its Deluxe Edition). Looked up on 2026-12-19: Hardcover keeps them as
  series (Vagabond 36 volumes, Berserk Deluxe Edition 14, Berserk 43), with
  covers and a free key, and no list of chapters per volume. Two things
  stop it today: `hardcover::series_books` drops every `compilation`, and
  `literature.rs` and `quality.rs` keep manga out of Books. A manga's page
  would list its volumes from Hardcover's series, matched to AniList by
  name. MangaDex has volume covers and which chapters are in a volume, for
  the original volumes only, and its terms ask for credit, its covers
  through our own cache, and no ads or paid service. No source says which
  chapters a Deluxe or VIZBIG volume holds.
- **Comics** (Invincible, Marvel's). Looked up on 2026-12-19: Marvel's own
  API is gone, ComicVine is for non-commercial use and needs a key, Metron
  an account. Hardcover has comics as collected editions (Invincible
  Compendium, Batman, The Walking Dead, Saga; Marvel only in part), all
  marked `compilation`, which a book search leaves out today. The free
  route is Hardcover's collected editions as a kind of their own beside
  Books and Manga; single issues would need the Grand Comics Database,
  whose cover rights are unclear.
- **Bookshelf titles still Open Library's.** A book kept before Hardcover
  came stays Open Library's, with its cover and facts. Moving each to its
  Hardcover book (by ISBN) touches people's own rows, so it wants a dry
  run and the owners' yes first.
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
  its backdrop (`seo::title_backdrop`); Home's featured picture is still
  asked for only once the app has `/api/home`. The server could name the
  first featured title's backdrop the same way for a signed-in page. A
  title with no backdrop (most books) also still draws its largest thing,
  the name or the logo, only after the scripts.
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
- **Someone else's library** shows no "new" or "next" on its posters:
  `SharedItem` has neither field.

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
