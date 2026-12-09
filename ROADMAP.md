# Roadmap

What is still to build, and what is known to be broken. Nothing else lives
here: how things work is in [CLAUDE.md](CLAUDE.md), and what shipped is in
[RELEASE-NOTES.md](RELEASE-NOTES.md). Take an item off when it ships.

**Release:** 1.11.1 Marsh Frog. **Next:** 1.12.0 Tree Frog: a calmer title page, Related from AniList, adult titles kept out. **Live at** a DuckDNS hostname on Oracle Cloud Always
Free, updating itself from each release (`docs/DEPLOY-ORACLE.md`).

## On the server

Owner steps; nothing in a release does them.

- **Put the status page and the API guide online.** Point
  `status.couchfrog.com` and `api.couchfrog.com` at the instance, add
  `STATUS_DOMAIN` and `API_DOMAIN` to `/opt/frog/caddy/.env`, and re-run
  `install.sh` (`docs/DEPLOY-ORACLE.md` step 11). The API guide's examples
  assume Frog itself answers on `couchfrog.com`.

- **Give the space back to pictures.** Once the release that packs TMDB's
  cached answers has run a day, stop the instance, `VACUUM`, and raise
  `FROG_IMAGE_CACHE_MB` from 128 to 384 (`docs/DEPLOY-ORACLE.md`). Today the
  picture cache turns over within a day and 14% of `/img` requests take over
  250 ms. A `VACUUM` before then gives back only about 48 MB.

- **Renew the Firefox signing keys.** Since 1.11.0, addons.mozilla.org
  refuses `web-ext sign` with "Upload failed: Forbidden", so v1.11.0 has no
  extension files and `releases/latest/download` finds none: Settings'
  extension links and Firefox's `update_url` miss until a release has them.
  Make a new JWT issuer and secret at addons.mozilla.org → Developer Hub →
  API keys, put them in the repository's `AMO_JWT_ISSUER` and
  `AMO_JWT_SECRET` secrets, then re-run the failed job of the latest
  release (`gh run rerun <id> --failed`).

## To build

- **Feel the bookcase's zoom on a real phone.** The zoom into a shelf and
  out again was checked in the browser pane, which slows animation, so its
  smoothness on a real Android phone and in Safari is still to see, as is
  dragging a shelf by touch.

- **Check the premiere in Safari's engine and on a real phone.**
  `node scripts/verify-premiere.mjs --webkit` needs
  `npx playwright install webkit` first. Chrome held 17.1 ms at the 95th
  percentile on desktop and on an emulated Pixel 7; a real Pixel 7's figure
  is still to measure.
- **An event without a catch-up list has never been drawn.** Its page
  (About, trailer, cast, "On everyone's watchlist") and its hero's Add to
  watchlist only show with a pack that has `"catch_up": false`; make one
  with `/event` and look at it before relying on it.

- **Try books against the live Open Library and Wikidata on the server.**
  The tests use stand-ins for both; watch the first days' logs for 429s and
  for Wikidata queries that time out, and see how many popular books find
  their films.
- **Link an adaptation by hand.** The server takes a pair a member names
  (`POST /api/t/{id}/adaptations`), but no page offers it yet: a "Based on…"
  picker on a film's page, searching books and manga.
- **A page for a book's author.** Authors are names only; Open Library has
  their works, so a page like a person's could list them.
- **Feel the tablet scroll on the OnePlus Pad Go 2 itself.** Measured only
  in Edge at its size and density with the CPU slowed six times: the bar's
  24px frosting left 14% of a loaded Library scroll late, 10px (now used on
  touch screens) 2%. A cold Library still stutters as each page of 60
  titles draws in; look at that on the real tablet before changing it.
- **See the Bookshelf's spines with a long shelf.** The demo has 11 books;
  check rows, the cover that turns on hover at either end of a shelf, and
  keyboard focus with a hundred.

- **Estimated days for undated history**, so the diary, streaks and badges
  see all of it. Needs a decision first: badges about a moment count only
  watches with a real date recorded as they happened, on purpose, so an
  estimate could only ever reach the diary and Stats, marked as estimated.
  Where it comes from (between the dated watches either side, or the
  entry's start and finish) is also to be chosen.
- **Tune the badge eligibility numbers on the owners' real libraries** (36
  hours, half the runtime, 10 titles a day): run `awards::eligible` over a
  restored production backup and count what each rule turns away. Needs
  the private age key, which only the owners hold.
- **Upgrade sqlx to 0.9.** Its bundled SQLite carries RUSTSEC-2026-0459,
  ignored in `backend/.cargo/audit.toml` until then (RUSTSEC-2023-0071 is
  `rsa` through `sqlx-mysql`, which is never built).
- **Drop the retired columns** `episode_state.rating` and
  `airing_state.shows` in the release after 1.9.1: nothing reads or writes
  them now, and a rollback to 1.9.1 must still find them.
  `anime_map.tvdb_*` stays: AniList placement asks TMDB's `/find` with it.
- **Origins for AniList-only titles.** World Tour and Subtitles On read
  TMDB's countries and language, so a title only AniList has counts for
  neither; AniList's `countryOfOrigin` could fill the country.

## Known issues

|                                             |                                                                                                                                                                                                                               |
| ------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Rebase merging doubles the changelog**    | "Rebase and merge" rewrites commit hashes, so release-please lists a change twice. Untick _Allow rebase merging_ in the repository settings.                                                                                  |
| **The backup repository grows without end** | About 18 MB a copy (710 MB on 2026-11-16), one nightly plus one per update: past GitHub's 1 GB in weeks. Keep a fixed number of copies, or send them somewhere that is not git. `docs/DEPLOY-ORACLE.md` step 7 has the reset. |
| **The database file does not shrink**       | SQLite reuses freed pages but never returns them. A `VACUUM` with the instance stopped gives the space back.                                                                                                                  |
| **Screenshots weigh 49 MB**                 | No lossless optimiser runs in the release step; the repository's history is 246 MB.                                                                                                                                           |
| **One AniList test is flaky**               | `a_tmdb_outage_is_retried_not_left_for_the_person` races other tests over account 1's sync flag; it passes on a rerun.                                                                                                        |
| **The Projects board does not exist**       | Needs `gh auth refresh -s project` from an owner before it can be made.                                                                                                                                                       |
