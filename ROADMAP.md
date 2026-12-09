# Roadmap

What is still to build, and what is known to be broken. Nothing else lives
here: how things work is in [CLAUDE.md](CLAUDE.md), and what shipped is in
[RELEASE-NOTES.md](RELEASE-NOTES.md). Take an item off when it ships.

**Release:** 1.11.1 Marsh Frog. **Next:** 1.12.0 Tree Frog: a calmer title page, Related from AniList, adult titles kept out. **Live at** a DuckDNS hostname on Oracle Cloud Always
Free, updating itself from each release (`docs/DEPLOY-ORACLE.md`).

## On the server

Owner steps; nothing in a release does them.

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

## CouchFrog 2.0

The plan is [docs/COUCHFROG-2.0.md](docs/COUCHFROG-2.0.md): one branch and
pull request per part, nothing released or moved to the new domain until
all of it is done. The rename itself is on `feat/couchfrog-brand`.

Owner decisions waiting:

- **Pick the wordmark face** on `/dev/brand` (Bricolage Grotesque, Fredoka,
  Outfit or Sora; one or two colours), set `"wordmark"` and
  `"wordmarkTone"` in `brand.json`, run `npm run icons`, then delete
  `frontend/src/routes/dev/brand` and the candidates' `@import`s in
  `app.css` that lost.
- Short films are hidden unless 200 or more people voted on them
  (`backend/quality.json`). Say if search should have a "Show shorts"
  filter instead.
- **Cast without a portrait**: today's borrowed poster, or the backdrop crop
  with initials (`Monogram.svelte`), side by side on `/dev/brand`. The
  title page still uses the poster until one is picked.
- A show whose new season is airing reads its first year in Trending
  (Signal, 2016): show the season's year, or "New season", in the search
  rework.
- The calendar app's name and address.
- **Pick the shelf** on `/dev/shelves`: Today, Floating ledge, Bookcase
  niche or Spine-forward. Make it `ShelfRow`'s default `look` (and drop
  `.bookcase`'s rails if it is the ledge or the niche), then delete
  `frontend/src/routes/dev/shelves`.

Still to do from the rename:

- **Rename the apps on TMDB and AniList** to CouchFrog (owner step: their
  developer settings), and the AniList redirect address once the domain
  moves.
- **The image and container names** (`ghcr.io/frog-movie-tv/frog`, the
  `frog` service) move with the domain cutover, together with
  `install.sh` on the server: renaming the image alone would leave the
  server pulling a name nothing publishes to.

Done on `feat/couchfrog-quality`: the quality gate on every list, its
administrator override, the backfill, manga volumes out of Books, one card
per title, cast in billing order with Show all. Anime already show once
across AniList and TMDB through `anime_map`, `tmdb_twin` and `merge_twins`.

Done on `feat/couchfrog-speed`: `Server-Timing` with every provider's
calls, your library filtered in the browser (a chip 27–45 ms to the screen,
from a 42–103 ms round trip), search cached a day (41 ms cached), books
answered as pending after 1.5 s, studio checks capped at 700 ms. Left as
they were, measured: images are already TMDB's w342, lazy and boxed, and
cached reads are fast enough that an in-memory cache would only spend the
1 GB server's memory.

Done on `feat/couchfrog-public`: the front page (hero, four features,
search with a kind filter, five live rows, footer), titles, people,
studios, search, Airing and profiles open to visitors with a limit per
address, and every action behind a sign-in sheet that then finishes it;
open sign-up with Turnstile, reserved names, throwaway domains, a
confirmation link and a limit per address; follows in place of everyone
seeing everyone; Privacy and Terms; each page's head, the sitemap and
robots.txt written by the server; administrators find accounts by name or
email and clear a profile.

Owner steps before launch, from that part:

- **Mail and Turnstile.** Set `SMTP_URL` and `MAIL_FROM` (any free SMTP
  service), `TURNSTILE_SITE_KEY` and `TURNSTILE_SECRET`, `APP_URL`, and
  `FROG_CONTACT` for the Privacy and Terms pages
  (`deploy/instance.env.example`). Without mail, a new account counts as
  confirmed at once.
- **Read Privacy and Terms** as the people responsible for them. They say
  what Frog does today, in plain words; a lawyer's eye is worth having
  before a public launch in the EU.
- **Drop the `invite` table** in a release after 2.0: it is unused, and
  dropping it in the same release would break a rollback.

Done on `feat/couchfrog-search`: an Anime tab (AniList's anime by
English, romaji or native name, and TMDB's animated Japanese titles, each
once, out of Films and Shows), the placeholder and the front page's filter
naming anime, Ctrl K's Recent (titles opened and searches, per account on
the device, forgotten on sign-out) and "Search everything", poster buttons
on hover only with the hold menu on touch, and an empty tab that points to
the tab that found something, Anime first from Films or Shows.

Done on `feat/couchfrog-labels`: one monochrome Phosphor icon per status
(`STATUS_ICON`) on library tabs, cards, the edit bar, the title page's
status picker and who else has it; colour only as a line and a tinted
count on the chosen tab; muted status colours on the dark themes. The
title page already said Start reading for manga and books.

Done on `feat/couchfrog-shelves`: `/dev/shelves` draws your own shelves
four ways (`ShelfRow`'s `look`); on every shelf a dashed "+" spine in place
of the lit end bar, one spine height per kind of title, spine names on a
band of their own, a hover name that floats above the books, snap
scrolling on phones and no movement under reduced motion. Shelves and a
hand-picked shelf's titles already drag into order.

Done on `feat/couchfrog-themes`: Dark and Light gone (moved to Glass and
Glass Light), Pond, Ember and Aurora (whose light drifts, still under
reduced motion), Poster light in Settings → Appearance, previews drawn
in each theme's own tokens, and a contrast test over every theme, which
nudged Glass's blue.

Done on `feat/couchfrog-privacy`: who sees a profile (everyone, signed-in
members, people you follow, only you) and Library, Ratings and Stats kept
to yourself, in Settings → Account → Privacy, through one rule
(`profiles::SEES`). Checked and already in place: profiles never indexed,
argon2 passwords, sign-in and sign-up limits, one-hour reset links,
two-factor, devices and sign out everywhere, export, deletion, privacy and
terms pages, HSTS, CSP with `frame-ancestors 'none'`, `SameSite=Lax`
cookies, no cross-origin answers, a non-root container, nightly backups
off the server. Git history holds no `.env` and no key, and the built app
carries none.

Done on `chore/couchfrog-audit`: every feature the plan names checked
wherever it appears, in `docs/AUDIT-2.0.md`; two unused files removed.
Nothing else was unused: every route has a caller, every variable is read,
every dependency is used.

Done on `feat/couchfrog-launch`: `/readyz` beside `/healthz` for the status
page, and a private calendar feed per account (Settings → Connections).
TMDB's logo, from their own page and unaltered, in the footer and on
About → Credits. Already in place and checked: imports from AniList, MyAnimeList,
Letterboxd and Trakt and the exports, onboarding with a theme, What's new
and the version in the footer, TMDB's notice and credits for AniList and
TVmaze, and Playwright tests for the front page, search, a title page,
adding and the privacy switch.

Left from privacy and security:

- **A title kept private.** A flag on the library entry, left out of
  Activity, Your people, someone's library and profile rows, "On NAME",
  together and taste.
- **What makes activity,** by status (watching, planning, completed,
  dropped, paused, rewatching) and for ratings and new shelves.
- **Block, mute and report.** Block also unfollows both ways and hides
  each from the other everywhere `SEES` is read.
- **Cloudflare in front** of the server, and HSTS preload once the domain
  is settled: a step on the server, with Phase 11's DNS.

Left from the search rework:

- **Format and country filters.** TMDB's search answers carry no country
  for films and AniList's format is not kept on a result, so both need the
  search to read more per title; genre, year, score, library status and
  sort are in the panel and the address already.

The rest, in order:

- **Launch, the owners' part.** Point couchfrog.com at the server through
  Cloudflare with `www` and the DuckDNS name sending 301s to it, an origin
  certificate, AniList's callback moved, SPF, DKIM and DMARC once mail
  goes out; then `APP_URL`, `API_URL` and `STATUS_URL` in the instance's
  env. Not done here: it is DNS and server work.
- **`/v1` for api.couchfrog.com.** Versioned routes with token sign-in, an
  OpenAPI description and CORS for its origin, so moving the API is a
  matter of `API_URL`. Waits on the coworker's design.
- **Error monitoring and uptime checks.** A self-hosted GlitchTip or a free
  tier, and the status page polling `/readyz`.
- **An `/apps` page** for the calendar app, hidden until it exists, once it
  has a name.
- **Lighthouse ≥ 90** on the landing and title pages, measured on the
  production build behind Caddy.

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
