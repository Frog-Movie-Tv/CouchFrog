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

## Known issues

- **chrono and chrono-tz are marked unmaintained** (RUSTSEC-2026-0543,
  RUSTSEC-2026-0555). No fixed release exists; moving off them is its own
  piece of work, wherever dates and zones are read.
- **The database file does not shrink.** SQLite reuses freed pages; a
  `VACUUM` with the instance stopped gives the space back.
- **One AniList test is flaky.** `a_tmdb_outage_is_retried_not_left_for_the_person`
  races other tests over account 1's sync flag; it passes on a rerun.
