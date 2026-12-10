# Roadmap

What is still to build, and what is known to be broken. Nothing else lives
here: how things work is in [CLAUDE.md](CLAUDE.md), and what shipped is in
[RELEASE-NOTES.md](RELEASE-NOTES.md). Take an item off when it ships.

**Release:** 1.11.1 Marsh Frog, live at couchfrog.com and closed until 2.0.
**Next:** CouchFrog 2.0, from `main`.

## Before 2.0 opens

- **Turnstile.** Set `TURNSTILE_SITE_KEY` and `TURNSTILE_SECRET` on
  production; sign-up works without them, unprotected.
- **The calendar app's name and address**, when the owners have them, and
  an `/apps` page for it.

## To build

- **Books:** a "Based on…" picker on a film's page (the server already takes
  the pair), and a page for a book's author.
- **Drop retired tables and columns** in the release after 2.0: `invite`,
  `episode_state.rating`, `airing_state.shows`.

## Known issues

- **chrono and chrono-tz are marked unmaintained** (RUSTSEC-2026-0543,
  RUSTSEC-2026-0555). No fixed release exists; moving off them is its own
  piece of work, wherever dates and zones are read.
- **The database file does not shrink.** SQLite reuses freed pages; a
  `VACUUM` with the instance stopped gives the space back.
- **One AniList test is flaky.** `a_tmdb_outage_is_retried_not_left_for_the_person`
  races other tests over account 1's sync flag; it passes on a rerun.
