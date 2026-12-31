# Frog — notes for Claude

Frog is a film, TV, anime, manga and book tracker that anyone can sign up for.
One Rust binary serves the API and the built SvelteKit app; one SQLite file
holds everything.

It runs as a public site on Oracle Cloud's free Ampere machine (2 cores,
12 GB, arm64), behind Caddy and Cloudflare, and updates itself by pulling the
newest release image. Staging runs on a small free instance (1 GB), behind Cloudflare Access, following `:main`.
`docs/DEPLOY-ORACLE.md` is the whole story. It still runs on a laptop for
development, which is what `scripts/dev.ps1` is for.

**Start every session by reading [ROADMAP.md](ROADMAP.md)** — it lists what is
still to build and what is known to be broken, nothing else. Take an item off
when it ships. How things work lives here, under **How things work**.

## Hard rules

- **Zero cost.** No paid APIs, no AI/LLM features, no services that need a card,
  no runtime CDNs (fonts and icons are bundled). TMDB's free key, and the free
  MDBList, Hardcover and Metron keys (all optional), are the only credentials. AniList,
  TVmaze, Open Library, Wikidata and Wikipedia are read without one. If something would cost money, say so and
  leave it out.
- **TMDB is the source of truth for what exists.** Which shows and episodes
  exist, their names, pictures, numbers and popularity come from TMDB. When an
  episode TMDB lists airs, its day and its moment, comes from AniList for
  anime and TVmaze for the rest (`airtime.rs`), matched to TMDB's episode;
  TMDB's day stays only for an episode neither has. Nothing else from them
  reaches the Airing page or an episode.
- **AniList is read only.** Frog never writes to it. `Api::graphql` refuses
  anything that is not a query; keep it that way.
- **Open to read, private to keep.** Anyone may read what exists (titles,
  people, studios, search, Airing, public profiles) without an account, and
  anyone may sign up with an email address. What someone keeps (library,
  diary, notes, shelves, settings) is theirs alone and needs a session; a
  visitor's click on any of it signs them in and then finishes the click.
- **Every personal row names its owner.** Library, ratings, episodes, diary,
  shelves, settings, sessions, two-factor and notifications all carry a
  `user_id` (so do the extension's tokens and logs); only titles, episodes,
  credits, the TMDB and image caches and the push keys are shared. A query that reads or writes personal data without
  naming whose it is fails `backend/tests/scoping.rs`, and that is a real
  guard, not a style rule — it is what stops one account seeing another's.
- **Never print or commit `TMDB_API_KEY`, `MDBLIST_API_KEY`,
  `HARDCOVER_TOKEN` or `METRON_API_KEY`.** They live in `.env`, which is
  gitignored. MDBList's key travels in the request's address, so errors from
  those requests are logged without it (`ratings::quiet`); Hardcover's and
  Metron's go in a header.
- **Product voice everywhere the user reads** — UI copy, changelog, README.
  Short, confident, neutral, like Apple TV or Letterboxd. Never explain the
  implementation or the roadmap in the UI. Never write "alpha", "finally",
  "phase", or describe how something used to be broken.

## Layout

```
backend/            Rust: axum 0.8, sqlx 0.9 (SQLite), tokio
  src/routes/       HTTP only, one module per area: parse, name the account, call, shape
  src/catalog.rs    Frog's titles and their TMDB/AniList/IMDb ids (title_external), episodes
  src/store/        one account's library: entries, progress, up next (mod), who may be
                    shown (people), an entry whole (records), moving data between titles (merge)
  src/clock.rs      the one way a moment is written: YYYY-MM-DDTHH:MM:SSZ
  src/genres.rs     one genre list for films and shows
  src/digest.rs     Your week, the Monday note
  src/images.rs     the picture cache and its budget
  src/bulk.rs       one action on many titles; marking aired episodes
  src/release.rs    when an episode is out; what a show's status should be
  src/region.rs     the country a title's page answers someone for
  src/transfer/     imports (matching.rs, apply.rs) and exports (export.rs)
  src/anilist/      AniList: client, idmap, place, reconcile, library, local,
                    media, records, sync, theirs — docs/ANILIST.md has the map
  src/ratings.rs    scores from other sites, on the title itself
  src/tokens.rs     personal tokens and TokenAuth, the extension's only way in
  src/feed.rs       the private calendar feed: its code, and the iCalendar it reads
  src/extension.rs  the extension: resolve a page, log, undo, the popup's list
  src/openlibrary/  Open Library: English books, search, ISBNs, subjects → genres;
                    index.rs is the books Frog has seen, which a search answers from first
                    and puts a misspelt name right from; series.rs is what series they are in
  src/wikidata.rs   what a film was based on, and what was made from a book or manga
  src/adaptations.rs  those pairs, kept and checked monthly; a member's word wins
  src/accolades.rs  the awards a film, a show or a person won, from Wikidata
  src/watch_order/  a title's franchise in order: gather, decide (pure), relations, records, build
  src/bookshelf.rs  whether an account's Bookshelf shows
  src/keepers.rs    who here keeps a title, and a show's episode scores by season
  src/sift.rs       what a search leaves out: blank, upload, home video, adult
  src/literature.rs what a book search lists: literature, one card per work
  src/hardcover.rs  Hardcover's client: a book search, a book, a series' books;
                    hardcover/forms.rs keeps its comics and manga out of Books;
                    hardcover/places.rs picks the book for each volume
  src/metron/       comics: Metron's client, a search by series, a series'
                    issues and its universe (mod), their shapes (shape.rs) and
                    every series read ahead (index.rs)
  src/comics.rs     the Comics tab: Metron's series, and Hardcover's graphic novels it lacks
  src/older_books.rs  books kept from Open Library, moved to Hardcover by ISBN
  src/turns.rs      one question to a provider at a time, for each thing asked
  src/volumes.rs    a manga's volumes by set, ticking them, the edition someone follows;
                    volumes/holds.rs is which volumes a deluxe or an omnibus holds
  src/wikipedia/    which chapters each volume of a manga holds, from its chapter lists
  src/quality.rs    what is worth listing anywhere, each source by its own rules
                    (docs/RULES.md); thresholds in backend/quality.json
  src/spelling.rs   a misspelt film, show, anime or manga put right by known names
  src/tvmaze.rs     TVmaze client: a show's episodes and their airstamps
  src/airtime.rs    the moment a TMDB episode airs, from AniList or TVmaze
  src/airing.rs     the Airing page: every show on TMDB this week, by popularity
  src/timing.rs     Server-Timing: each request's time and its providers' calls
  src/events/       countdowns: the rules (mod), make, records, badge, the worker (sync), views
  src/announce.rs   notifications: what is due for whom, and what it says
  src/tmdb/         TMDB client, cache, and the JSON → view mapping
  src/auth.rs       sessions, roles, the Auth, AdminAuth, Viewer and Glance extractors
  src/signup.rs     open sign-up: reserved names, throwaway addresses, Turnstile, confirming
  src/mail.rs       the one SMTP sender, for confirmation links
  src/follows.rs    who follows whom: whose watching you see
  src/privacy.rs    private titles, what makes activity, block, mute, report
  src/admin_log.rs  what administrators and moderators did, kept 180 days
  src/site_notice.rs  the announcement over every page
  src/sign_up_blocks.rs  email domains and network addresses refused at sign-up
  src/seo.rs        each page's head, robots.txt and the sitemap
  src/indexnow.rs   IndexNow: the key file, pings for new and changed pages, the seed
  src/prerender.rs  a public page's content as plain HTML, before its scripts
  src/jobs/         background worker (sessions, caches, shows, AniList, ops)
  src/uptime.rs     the status page's checks of each provider and Oracle Cloud
  migrations/       timestamped .sql files, embedded at compile time
  tests/            api, anilist, catalog, images, transfer, scoping, migrations;
                    common/ has the fixtures (title_seed, title_id)
extension/          the browser extension: WXT + Svelte 5, Manifest V3, Chromium and Firefox
  src/entrypoints/  content (every frame), background (the decisions), popup, options
  src/lib/          signals, rules, playback, queue: pure, tested with node --test
  e2e/              fixture pages, a stand-in Frog, Playwright against the built extension
frontend/           SvelteKit 3 + Svelte 5 runes, adapter-static SPA, Vite 8
  src/lib/components/   Icon, Select, Rating, Poster, Rail, Empty, …
  src/lib/components/settings/   one component per Settings group
  src/lib/import/       client-side readers: common, parsers, anime, netflix
  tests/            node --test unit tests (parsers, Netflix, review, release notes)
  scripts/          icons, changelog → JSON, screenshots, audit, e2e server
  e2e/smoke.spec.ts Playwright, desktop + Pixel 7
scripts/dev.ps1, dev.sh   one command: build, seed two demo accounts, run
scripts/seed-demo.mjs     the two demo accounts, for seeing isolation by eye
deploy/             compose, Caddyfile, install/update/backup/restore scripts
deploy/sites/       the status page and the API guide, served by Caddy itself
ARCHITECTURE.md     layers, modules, data model — read before moving code
docs/ANILIST.md     the AniList sync, module by module
docs/IMPORTS.md     imports and exports, and the rules they must keep
docs/RULES.md       every listing rule, source by source; change it with a rule
docs/CATALOG-IDENTITY.md  Frog's own title ids, provider ids, merges, addresses
docs/INSTALL.md     install, updating, backups
docs/DEVELOPMENT.md   how the two of us work on it: branches, releases, migrations
docs/DEPLOY-ORACLE.md the live deployment, and the research behind it
docs/EXTENSION.md   the browser extension: install, tokens, detection, site rules
RELEASE-NOTES.md        source of truth for release notes (parsed into the app)
brand.json              the product's name, tagline, colours and wordmark face; read by
                        the frontend, the extension, backend/build.rs and `npm run icons`
```

## Where new code goes

[ARCHITECTURE.md](ARCHITECTURE.md) has the layers. In short:

- **Titles are Frog's.** Personal rows, links and API paths use `title.id`
  (`/t/{id}`, `/api/t/{id}/…`). A TMDB or AniList id is looked up with
  `catalog::find` / `catalog::ensure`, never stored on a personal row, never
  used as a title's identity. Frontend links come from `lib/titles.ts`.
- **Routes are HTTP only.** Check input, take the account from `Auth`, call a
  domain module or `store`, shape the JSON. A decision (who wins, what a
  row means, what a status should be) does not belong in a route.
- **Domain modules decide; persistence modules read and write.** Keep the
  decision as a pure function on plain values where you can (see
  `anilist/reconcile.rs`, `transfer/matching.rs::choose`) and test it
  without a database.
- **A domain that owns tables owns their SQL** (`anilist/records.rs` for
  `anilist_*`, `shelves.rs` for shelves). Library, title and episode reads
  that more than one area needs go in `store/`. **No SQL in a route**: a
  new area gets a module of its own beside the others (`stats.rs`,
  `timeline.rs`, `profiles.rs`, …).
- **Providers are reached through their client** (`tmdb`, `anilist::client`,
  `anilist::media`). Never call TMDB or AniList from a route or from `store`
  with a hand-built request.
- **Lower layers never import upper ones.** `store` and domain modules never
  use `crate::routes`; `anilist`'s modules depend one way (see
  docs/ANILIST.md).
- **Before adding a helper, look for the one that exists.** Status words,
  merging (`transfer::merged_status`), release rules (`release.rs`), CSV
  (`lib/import/common.ts`) and exports (`transfer/export.rs`) each have one home.
- **Split a file when it does two unrelated jobs, not because it is long.**
  `anilist/place.rs` and `import/netflix.ts` are long and cohesive. No
  catch-all `utils` modules, and no trait or layer that has one
  implementation and no test that needs it.
- **Change the docs with the code.** A new module, table or data flow goes
  in ARCHITECTURE.md or the subsystem guide in the same pull request.
- These are defaults, not gates: if the existing structure is wrong for a
  new feature, change it and say why in the pull request.

## Commands

In Git Bash, put cargo on PATH first: `export PATH="$HOME/.cargo/bin:$PATH"`.

| What                                  | Command                                                                                                       |
| ------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| Run it (port 8080, two demo accounts) | `.\scripts\dev.ps1` (`-Fresh` to start over)                                                                  |
| Run it without Docker, no seed        | `.\scripts\run-local.ps1` (development only)                                                                  |
| Backend checks                        | `cd backend && cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test`         |
| Frontend types                        | `cd frontend && npm run check`                                                                                |
| Frontend unit tests                   | `cd frontend && npm test` — parsers, Netflix, the import review, the release notes' layout; no network        |
| Frontend build                        | `cd frontend && npm run build` (also writes `static/changelog.json`, which is not tracked)                    |
| End-to-end                            | `cd frontend && npx playwright test` — needs `npm run build` and a built backend first                        |
| Page audit                            | `cd frontend && npm run audit` — every page, both viewports, console errors, service worker                   |
| Screenshots                           | `cd frontend && npm run screenshots` — needs the TMDB key, ~8 min, 1.5× (`-- --scale=2 --out=dir` to compare) |
| Icons                                 | `cd frontend && npm run icons` — regenerates every icon from `scripts/mascots.mjs`                            |
| Extension                             | `cd extension && npm run check && npm test && npm run build && npx playwright test`                           |

Ports: the owner's instance uses 8080. E2E uses 8098/8099, the extension's
e2e 8071 (a stand-in Frog) and 8072 (fixture pages), audit 8095,
screenshots 8096, pwa-check 8094, and the verify scripts 8081, 8083–8093 and 8097 —
each with its own throwaway database.

## Gotchas that have already cost time

- **SvelteKit 3 differs from SvelteKit 2.** `$lib` is gone — use `#lib/…`
  (mapped in `package.json` `imports` and `tsconfig.json` `paths`).
  `$app/environment` is `$app/env`. `$service-worker` is gone — use
  `$app/manifest` and `$app/env`. There is no `svelte.config.js`; config goes in
  `sveltekit({…})` in `vite.config.ts`.
- **A shallow navigation does not move `page.url`.** The address goes to
  `page.shallow.url`, there and on Back, so a page that keeps its state in the
  address reads it through `lib/address.ts`. Test Back from a clicked link:
  a `page.goto` reloads the app and never meets this. Write a page's own
  filters with `keepInAddress`, never `goto(…, { shallow: true })`: that goto
  is a navigation, and a title clicked while it settles was overwritten by
  it, so Back left the title on screen under the list's address.
- **TypeScript is pinned to ^6** because svelte-check rejects 7.
- **axum 0.8 path params are `{name}`**, not `:name`.
- **Clippy runs with `-D warnings` in CI.** `type_complexity` fires on big
  `query_as` tuples — add a `type FooRow = (…);` alias with a comment naming the
  columns.
- **sqlx 0.9 takes only `&'static str` as SQL.** SQL put together at run
  time goes in `sqlx::AssertSqlSafe(…)`, and only once every piece of it is
  Frog's own (column lists, `SEES`, `?` marks) with every value bound.
- **SQLite aggregates.** `SUM()` over INTEGER columns returns INTEGER, so
  `CAST(… AS REAL)` before decoding as `f64`. `MAX()`/`MIN()` always return one
  row that may hold NULL — decode with `fetch_one` into `(Option<T>,)`, never
  `fetch_optional` into `(T,)`.
- **Bash heredocs break on apostrophes in this environment.** For anything
  with a `'` in it, use the Write/Edit tools, or write a Python patch script to
  the scratchpad and run that.
- **SQLite cannot rebuild a referenced table inside a migration.** sqlx runs
  every migration in a transaction, where `PRAGMA foreign_keys = OFF` does
  nothing, so dropping and recreating a table others point at cascades into
  them. `db::rebuild_title` shows how it is done instead. Seed scripts that
  write titles straight into SQL must also write their `title_external` row.
- **Stop the running server before `cargo build --release`** — Windows locks
  `frog.exe` and the build fails with "Access is denied".
- **The Claude browser pane cannot register service workers.** It fails even
  for a one-line worker. Use `npm run audit`, which drives real Chromium.
- **Offline mode needs HTTPS.** A browser refuses to register the worker over
  plain HTTP, so it works on the deployed site and on localhost, but not over
  a bare IP. About shows the status.
- **The deployed Content-Security-Policy has broken the site three times.**
  It is sent by Caddy, so a dev build never sees it. `npm run audit` and the
  Playwright suite read it from `deploy/caddy/Caddyfile`
  (`frontend/scripts/caddy-csp.mjs`), serve every page with it and fail on
  anything it blocks. Anything the browser fetches from another origin, and
  any inline script, still has to be named there. A request that only happens
  on a click is checked only if the audit's `ACTIONS` presses that button.

## Conventions

- Comments explain _why_, not what. Match the density of the file you are in.
- **No en or em dash anywhere someone reads** (the owner's rule, 2026-12-30).
  Write a hyphen in the site's own words ("S1 E1-E3", an empty value is "-").
  What providers and people write passes `text::plain_dashes` on its way
  out: every JSON answer under `/api` (`routes::plain_dashes`; a file to
  keep, sent with `Content-Disposition`, is left alone), a page's head and
  prerendered content, the calendar feed, every push (`push::broadcast`) and every email
  (`mail::send`). What Frog keeps is never changed: names are still parsed
  with their dashes (`volumes.rs`, `franchise.rs`). `/v1` answers as kept.
- Ratings are stored 0–100. Score formats are display only.
- Errors: database and internal faults show a generic message and log the
  detail; anything the user can act on keeps its own message.
- A status is drawn with its `STATUS_ICON` in its `--status-*` colour
  (`[data-status] > .icon` in `app.css`; `tone` on a `Select` option), the
  words beside it in the text's colour. Never a coloured dot.
- Icons come from `Icon.svelte` (Phosphor paths, inlined, regular and filled).
  Never use a unicode glyph as an icon; add the Phosphor icon's two paths to
  `ICONS` instead, with its Phosphor name over it.
- A theme is only tokens. Shape and layout live in components and the shared
  primitives in `app.css` (`.segmented`, `.list-pane`, `.card`, …), never in
  rules keyed on `data-theme`. A menu, sheet or dialog fills with `--bg-float`.
- Dropdowns use `Select.svelte`, not native `<select>`. Inside a panel
  (anything with `role="dialog"`: the filters, a sheet) its list opens in
  place under the field, about six rows, with each choice's `count`, and
  the panel scrolls (the owner's pick, 2026-12-19). Anywhere else it is a
  menu over the page, the chosen row ticked (`dropFrom` in
  `lib/onscreen.ts`): beside its field on a phone too, never a sheet from
  the foot, up to 440 px tall, above the field when there is more room
  there, and never past the screen or the phone's tab bar. A sort's
  direction is the menu's last two rows (`order`, `orderLabels`), not an
  arrow button. What the other controls open (Rating, DatePicker,
  ColourPicker, AddToShelf) and Select's menu move to the end of the page
  and draw on `--layer-popup` (320, over every sheet and dialog, which stop
  at 301). Their layer carries `data-popup`, and anything that closes on a
  click elsewhere asks `inPopup` first (`lib/onscreen.ts`).
- A status is a solid label (`.status-tag` in `app.css`): filled with its
  `--status` colour, words in `--status-ink` (`--status-on`, or the ink
  `accent.ts` picks for a colour someone chose). Only Search's cards wear
  it (`Poster`'s `labelled`), on the cover's lower left: everywhere else
  the page already says what is yours (the owners' call, 2026-12-21).
- A pop-up (a menu, a list, a score, a day, a colour, a shelf list, the
  account menu, a filter) is squared and compact: `--pop-radius` (10),
  `--pop-pad`, rows of 34 px rounded `--pop-row-radius`, `--pop-shadow`,
  on `--bg-float`. A status in a menu stands on a tile of its colour, the
  chosen row ticked at its end. Chosen on 2026-12-21 from three drawn
  directions; a new pop-up takes the same tokens.
- The accent follows Settings → Appearance's glow (`lib/glow.ts`'s
  `glowColour`), made readable on the theme by `lib/accent.ts`'s
  `accentFrom`, which keeps the hue and moves only the lightness.
- Buttons are `.btn` with `primary`, `ghost`, `small`, `danger` (red words) or
  `danger-fill` (the last step of something that cannot be undone), all in
  `app.css`: one filled button where there is a main action, the rest thin
  rings, rounded squares (`--radius-btn`), as are chips. A component never gives `.btn.small` a size of its own.
- A status or verb on something that may be read goes through its kind:
  `statusLabel(status, kind)`, never `statusLabel(status)` where the title is
  known, and "read" beside "watched" (`isReading`).
- Destructive actions use `toasts.undoable(…)`, not a confirm dialog.
- Empty states use `Empty` with `art`, a short title and one clear action.
- Every route sets `<svelte:head><title>{pageTitle('Name')}</title></svelte:head>`
  (`#lib/brand`). Never write the product's name in code or copy: it is
  `NAME` in the frontend and the extension, `brand::NAME` (or
  `env!("BRAND_NAME")` inside `concat!`) in Rust.
- New API routes go behind the `Auth` extractor — or `AdminAuth`, which
  refuses anyone below administrator — and get added to the auth-wall test in
  `e2e/smoke.spec.ts`.
- Rails use fixed card widths; never `1fr` (one card would stretch to full width).

## SEO rules (apply to every new or changed page)

The server writes each page's head (`backend/src/seo.rs`: `head_for`,
`PAGE_HEADS`, `FOLLOW_ONLY`, `PAGES`, `sitemap`, `robots`); the app's own
`<svelte:head>` only changes it after the scripts run, which a crawler may
never see. `cargo test seo` holds these rules.

- Every public page must have, in the server-rendered HTML (not only set
  client-side):
  - its own `<title>`, format "{Page name} · CouchFrog" (title pages:
    "{Title} ({Year}) · CouchFrog", omit the year cleanly if unknown)
  - its own `<meta name="description">`, max ~155 chars, cut at a word
    boundary, HTML stripped, never the shared default tagline
  - `<link rel="canonical">` to the clean URL without query params
- Title pages (films, shows, anime, manga, books): build the description
  from the synopsis; if there's no synopsis, use a generated fallback like
  "Track {Title} on CouchFrog: episodes, air dates and what your friends
  think." Never output an empty description or "()".
- Pages with no content of their own (search results, filtered/sorted list
  views, pagination beyond page 1 if it's thin) get
  `<meta name="robots" content="noindex, follow">`.
- Private pages (login, signup, settings, user dashboards, anything behind
  auth) get noindex and stay out of the sitemap.
- Never use robots.txt to hide a page you want noindexed: Google has to
  crawl it to see the noindex.
- Every new public route must be added to the sitemap; every noindexed
  route must stay out of it.
- Root `<html>` tag keeps `lang="en"`.
- A person or a studio is indexed only with a title Frog lists; one with none
  is `noindex, follow` (`seo::credited`).
- A provider's address (`/title/movie/603`) answers 301 to `/t/{id}` once
  Frog keeps the title, and is `noindex` before that. Links to one carry
  `rel="nofollow"` (`titleRel` in `lib/titles.ts`, `prerender::section`), and
  a crawler asking the API for one it does not keep gets a 404
  (`seo::crawler`): following them, crawlers were adding titles nobody asked
  for. Use `titleRel` on any new link that may lead there.
- The sitemap's `lastmod` is the day a title's words or pictures changed
  (`title.page_changed_at`), left out when unknown, never the day it was
  last read. The worker writes the sitemap every six hours
  (`seo::prepare_sitemap`), so a crawler never waits for it.
- Sign in and Sign up are plain links; the page to come back to is added on
  the click (`comeBack` in `+layout.svelte`), or every page has a sign-in
  address of its own.
- When adding a new route, state in your summary whether it's indexed or
  noindexed and why.
- New or changed public pages must trigger an IndexNow ping via the existing
  helper; noindexed and private routes never do.
- robots.txt must never block `/api/` routes or `/img/` assets that public
  pages need to render. Only block private API routes explicitly.
- Public pages must server-render their main content and links; never rely
  on client-side rendering for indexable content.
- Any element that navigates to another page must be a real `<a href>`,
  never only a JS click handler.
- Title pages include JSON-LD structured data.

IndexNow (`indexnow.rs`) runs only with `INDEXNOW_KEY` and a live https
`APP_URL` (never localhost, an IP or a staging host), and never on a copy
bound to 127.0.0.1, which may carry the live site's `.env`. The helper is
`indexnow::title_changed` for a title (called when one is first stored or
its name, synopsis, date or pictures change) and `indexnow::page_changed`
for an open page; both only note the address, and the worker sends what
gathered every five minutes in one request. `frog indexnow-seed` sends
the whole sitemap once. The private API robots.txt closes is
`seo::PRIVATE_API`; a new route that answers only an account about itself
goes there.

The content is `prerender.rs`: for a title, a person, a studio, a visitor's
front page and a visitor's Calendar the server writes the page's main content as plain HTML
(`<main id="prerender">`, before the app's own container), with a real
link for every title and person it names. It is clipped out of sight while
the scripts load and removed by `+layout.svelte` as the app starts, so
nobody sees it twice; a browser without scripts shows it instead of the
waiting mark (`<noscript>` in `app.html`). A new public page with content
of its own gets a branch in `prerender::body_for`. The JSON-LD is
`seo::head_for` and `add_facts`: no `aggregateRating`, because members'
ratings are theirs to keep private.

In this code: a new open page goes in `OPEN` (and `lib/open-pages.ts`),
gets a line in `PAGE_HEADS` (name and description) and, when it has words
of its own, in `PAGES` for the sitemap; one with nothing of its own goes in
`FOLLOW_ONLY` instead. Any other page is noindex without a line anywhere.

## Working together

Two owners work on this in parallel, often both with Claude Code.
`docs/DEVELOPMENT.md` is the full version; the rules that matter here:

- **Never commit to `main`.** It is protected. Branch `feat/…`, `fix/…`,
  `docs/…`, `chore/…`, open a pull request, get CI green and the other owner's
  approval.
- **Conventional Commits**, because release-please reads them. `feat`, `fix`,
  `perf`, `refactor` and `docs` reach the changelog; `test`, `build`, `ci`,
  `chore` and `style` do not. Since 1.0 a `fix` bumps the patch and a `feat` the
  **minor**.
- **A change people can notice brings its release note.** A line under Upcoming
  in `RELEASE-NOTES.md`, in product voice, in the same pull request. CI fails
  without it; `Release-Notes: none` in a commit says it reaches nobody.
- **Never edit a version or `CHANGELOG.md`.** Both are generated.
  `RELEASE-NOTES.md` is the hand-written, product-voice file the app reads.
- **New migrations get timestamped names** (`202610261730_thing.sql`, digits
  only: sqlx reads everything before the first `_` as a number, so a `T` in
  it fails the build), and an applied migration is never edited — sqlx refuses to start on a changed
  checksum. Add another one.
- **Every query touching personal data names its owner.**
  `backend/tests/scoping.rs` fails the build otherwise. Genuinely shared
  statements go in its `ALLOWED` list with a reason.
- **Install the hooks once per clone:** `git config core.hooksPath .githooks`.
  pre-commit runs rustfmt, prettier and eslint (staged files) and blocks `.env`, databases and edited
  migrations; pre-push runs clippy, tests and svelte-check.
- **Rebuild `--release` before Playwright.** The e2e server prefers the release
  binary, so a stale one silently tests old code.

## Shipping

Releases are automatic. Merging to `main` builds the `:main` image (nothing
live runs it: the server is production only); release-please keeps a release
pull request open, and merging that one tags the release, which is what
production follows.

Every release gets an image, whatever its size: the build never looks at the
version. Notes are written with each change under Upcoming, and
`scripts/draft-release-notes.mjs` gives them their version in the release pull
request. The `/release` skill is now only for the part a person has to do: a big
release's codename and notes, and checking the screenshots. Commit or push only
when the owner asks.

## Working style the owner expects

- Requests arrive as large batches. Work through them in the order given,
  finish each piece properly, and at the end say plainly what is done and what
  is not. Move anything unfinished into ROADMAP.md, worded as work to do.
- Verify before claiming: run the tests and the audit, and say if something
  could not be checked (a real Android install, the Docker build).

## How things work

What each part of Frog does and why, learned while building it. Read the
part you are about to touch; change it when the code changes.

- **The brand is one file** (`brand.json`, `backend/src/brand.rs`,
  `frontend/src/lib/brand.ts`, `extension/src/lib/brand.ts`). The product
  is CouchFrog, made by Frog (the organisation, which keeps the repository,
  the image and the code's own names: the `frog` binary, `FROG_*`
  variables, `frog_session`, `frog-library` backups). A rename is the
  `name` line there plus `npm run icons`, which redraws every logo, icon,
  the share picture (`og.png`) and the extension's icons from it, and
  writes the name, description and share card into `app.html` between its
  brand markers. The logo's letters are outlines taken from the bundled
  font (`scripts/wordmark.mjs`, opentype.js placing glyph by glyph, since
  it trips over some fonts' substitutions), so no logo file needs a font.
  The wordmark face is `"wordmark"` there (Bricolage Grotesque, chosen by
  the owners over Fredoka, Outfit and Sora), declared in `app.css` in its
  one weight. Addresses are
  never in code: `APP_URL`, `API_URL`, `STATUS_URL` and `CALENDAR_URL`
  come from the environment (`brand::links`) and reach the app as
  `/api/health`'s `links`, each missing until set.
- **The mascot is one outline with light on it** (`scripts/mascots.mjs`):
  head and eye bumps as a single path, skin lit from above, a ring round
  each eye. The PNGs come from the same shapes through `make-icons.mjs`'s
  own rasteriser, which fills paths by scanline (a per-sample test was
  far too slow at 512 px) and knows linear and radial gradients.
  Pip, the animated frog on the lily pad (`Mascot.svelte`), wears the
  same head: the outline, light, muzzle, cheeks and eye rings scaled from
  the 64 grid (x × 2 + 36, y × 2 + 21), with gradients named per drawing
  (`$props.id()`), since a page can hold several Pips.

- **Air times and notifications** (`backend/src/airtime.rs`, `tvmaze.rs`,
  `announce.rs`). `airtime::resolve` gives each TMDB episode its day and,
  when known, its moment as UTC: AniList's `airingSchedule` for anime
  (Animation, origin JP), matched by the day in Japan (±1 for a late-night
  slot) through `anime_map`'s season and offset, by number only when one
  airing answers; TVmaze for the rest, and for anime episodes AniList cannot
  place. `match_tvmaze` pairs episodes the way imports pair names: name (same
  words in any order; "Episode 12" says nothing), then day, then number, the
  surest pairs first, each used once, a tie placing nothing. TVmaze numbers
  talk shows differently, so no signal decides alone (Watch What Happens Live
  runs one behind TMDB). TVmaze writes a stand-in 12:00 UTC when it has no
  time (`airtime` empty): the day stands, the time is TBA. The provider's day
  goes in `air_date` and the moment in `air_at`, in `episode` and
  `airing_episode`, with `air_source` 'anilist' or 'tvmaze'; while it is set,
  TMDB refreshes and the Airing list leave both alone, and when a provider
  loses the episode TMDB's day comes back at the next refresh.
  TVmaze lists next week's episodes only shortly before, and stops listing
  some long runners (Running Man, Chibi Maruko-chan) while keeping their
  slot, which left most of Airing at time TBA. An episode it has not listed
  yet takes `usual_slot`: the time the show's last two or three episodes on
  that weekday share, in its network's zone (`tvmaze::listing`, one call with
  the episodes), on TMDB's day, as `air_source` 'slot'. A slot does not own
  the day, so TMDB moving the episode clears it. Nothing when TVmaze already
  lists that day or later (it is saying none airs), or the episodes disagree.
  With too few recent episodes to say, a running show's weekly slot on
  TVmaze (`tvmaze::Schedule`, its days and time) answers for the weekdays it
  names: TVmaze stopped listing soaps and weeklies such as SOKO Wismar and
  Radio Star years ago but keeps their slot, and they read TBA before 2.0.
  A show TMDB's ids do not find on TVmaze is searched by name and first year,
  and taken only when exactly one show answers; a year either side counts
  only when no show has that year. Once a day the rest get a
  second chance from TVmaze's day schedules (`airtime::schedules_if_due`):
  `/schedule?country=…` for each country the untimed shows come from
  (`airing_show.countries`, TMDB's `origin_country`) and `/schedule/web`,
  for today and the six days before. A show is found there by TMDB's TheTVDB
  or IMDb id, else as the one show of that name, and kept only when one of
  its episodes that day pairs with TMDB's (`schedule_match`); its TVmaze id
  goes in `airtime_show` and the next pass times it as any other. Measured
  on 2026-11-16: of 310 untimed episodes on one day, 39 were in that day's
  schedules, so most of what stays TBA is shows TVmaze does not carry (local
  dailies, soaps, Chinese and Indian streaming). An episode TVmaze gives a
  day and an empty `airtime` takes the show's `schedule.time` in its
  channel's zone (`tvmaze::timed_by_show`), as `air_source` 'tvmaze'; a
  worldwide streamer has no zone and stays TBA. A kept TVmaze id is
  second-guessed only one way: when TMDB asks about an episode more than
  60 days after the TVmaze show ended (`airtime::outlived`), the link goes,
  its id is kept as `tvmaze_rejected` and never taken again, and the show is
  looked up afresh (by id, by name and year, else as the one running show of
  that name, else through the day schedules). That is what unsticks The
  Daily Show, once linked to TVmaze's Trevor Noah run.
  `cargo run --example airtime_check -- <tmdb id> <season> all` prints a
  season's pairing.
  `refresh_due` works every listed or tracked show out every six hours, so
  a release that changes how times are found reaches Airing only as each
  show comes round again, up to six hours after the update;
  `airtime_show` keeps how a show is found, for good (a TVmaze miss is asked
  again after three days). `released!()` uses `air_at` when there is one.
  Notifications are checked every minute: an episode at its `air_at`, an
  episode or film with a day alone at midnight in the account's zone
  (`app_setting` `time_zone`: Settings → Watching's zone when chosen, else
  the browser's, sent with every subscribe). The service worker fetches the
  notification's picture itself, signed in, and hands it over as a data URL,
  waiting at most `PICTURE_WAIT_MS` (4 s): a phone woken on a poor signal
  is stopped by its browser if the push handler runs on, and then shows
  nothing at all. The server forgets a device its push service calls gone,
  or one that failed 20 times running; the browser sends its subscription
  back each time Frog opens (`lib/push.ts`), but only for the account that
  switched it on there (`frog.push.account`), so whoever signs in next on
  that browser is never subscribed by it.
  `verify-push` points `TVMAZE_API_URL` nowhere, so its hand-set times stay.
  `cargo run --example airtime_check -- <tmdb id> <season> <episode>` shows
  what one episode resolves to.
- **Badges Frog gives on its own** (`backend/src/awards/`,
  `backend/badges/`). Two kinds. Totals (films, episodes, hours, library…)
  count everything however it came, imports and history included, and are
  given as they are reached. Moments (a triple bill, a streak, a premiere)
  count only eligible watches (`awards::eligible`): recorded after badges
  came (`watch_event.logged_at`, NULL before), one at a time (`logged_how`
  tick, extension, a later AniList sync, or together; never bulk, import or
  a first AniList sync), within 36 hours of when it was watched, with a real
  date, at a pace someone could watch (half the runtime since the last one,
  a burst failing whole; a later sync judged per show), and not on a day
  more than 10 titles were recorded, which is a library update. All of it
  is so that adding films watched years ago never earns Triple Bill. A
  moment is decided only for days that are over in the account's zone. The
  worker (`jobs::give_badges`, every minute) works an account out again
  from scratch when a cheap fingerprint of what badges count, or its day,
  changes (`app_setting` `badges_seen`). An award keeps its day, what it
  rests on (`evidence`) and `rule_version`; for 24 hours it is taken back
  if nothing earns it any more, with its notification once nothing that
  notification named is left, and after that it stays. One notification
  per run (`badges:{user}:{run}`), so the first run after a release that
  adds badges is one line however many arrive. Each catalogue badge is a
  `badge` row with `rule` set and empty pictures: they are drawn from
  `art.json` by `resvg` when asked for, small ones kept in memory, because
  every nightly backup is a whole copy in git. An administrator may rename
  or redraw one (`rule_kept`, uploaded pictures win) but not delete it. A
  hand-made badge that already has a catalogue name keeps it; that
  automatic badge waits, listed in Administration → Badges. A profile's
  Badges tab (`routes/people/[username]/badges`, sorted and filtered in
  `lib/badge-board.ts`) lists every badge held and every automatic one still
  to come, with how hard it is (`catalogue::Entry.difficulty`, 1 to 5 from
  a ladder's step or a single's ring) and how many accounts hold it;
  progress (`awards::progress`, worked out on request, not stored) shows
  to the holder only. `badge_award.shown` means beside the name and nothing
  else: a badge switched off there still shows on the Badges tab to anyone
  who may see the profile. World Tour and Subtitles On read the title's
  `countries_json` and `original_language`, TMDB's, or for an AniList-only
  title its `countryOfOrigin` and the language that country speaks
  (`media::language_of`), written on every read and filled for older
  titles by the worker (`backfill_origins_once`).
  Back From the Dead and Watchlist Zero read `status_change`, which
  triggers write for every entry change since 1.9.1, so neither looks
  further back; both need watches recorded as they happened near the
  change, so edit mode or an import earns neither. The watchlist is worked
  back from today's to before the first change. `status_change.title_id`
  has no foreign key on purpose: a trigger may not name `title`, which
  `db::rebuild_title` drops and makes again on a new database.
- **Badges made here can earn themselves** (`awards/custom.rs`,
  `badge.condition`). An administrator picks one of the ladders' counts
  (`custom::COUNTS`) and a number, kept as JSON (`{"count":"films","at":25}`);
  without one a badge is given by hand only. The run reads the same
  per-ladder steps `rules::climb` keeps (`Tally.reached`), so the day and the
  watch that reached the number are exact, and `give::settle_custom` adds
  awards and never takes one back. One taken back by hand is given again on
  the next run while the count still holds, which the give picker says. Pioneer and taste
  badges read only accounts `store::shown_to` gives with Recommendations
  on. Undo carries `logged_*` for a watch recorded in the last week
  (`eligible::carried`); older comes back `unknown`. Anime is AniList's
  word, or animated with a kana original name (`facts::is_anime`): Frog
  keeps no country. `npm run badges` redraws the art.
- **Notifications live in two places from one decision** (`inbox.rs`,
  `recommend.rs`, `routes/notifications.rs`). Whatever decides to tell an
  account (`announce::run`, a badge given, a server failure, a
  recommendation) writes a `notification` row with a `ref_key` and pushes in
  the same step (`inbox::tell`), so the page works without push and a push
  retried after a network failure never adds a second row. `announce::run`
  now goes through every enabled account, not only those with a browser
  subscribed, and `push_sent` means announced. Each kind can be switched off
  in Settings → Account → Notifications (`inbox::Wants`, `app_setting`
  `notify_kinds`); off covers push and the page, and Recommendations off
  also takes the account out of everyone's Recommend list. Any kind that is
  pushed can be emailed as well (`notify_email`, all off until chosen; the
  push's title, line, picture and address become the letter, `inbox::letter`;
  `cargo run --example mail_preview -- out.html` writes one to look at), only
  with a mail relay and a confirmed address. The email is `inbox::dressed`:
  a subject that says what happened (`subject_for`), the title's cover, and
  the follower's or companion's picture (only when the profile is visible to
  the reader) or the badge, all sent inside the email as inline pictures, so
  they show behind Cloudflare Access and in readers that block remote ones.
  A recommendation adds a short description. Updates are a line on the page
  only, never pushed or emailed, so Settings offers no email for them. A show anyone follows is
  announced whatever its status, Completed included: a finished show's new
  season used to wait for a status refresh, and a day-only episode missed
  its day. Shows with an episode due a day either side of today are read
  from TMDB every two hours, first, the rest every six, and ended or
  cancelled ones once a week so a revival is found
  (`jobs::refresh_airing_shows`, forty a half hour). The refresh asks TMDB
  itself (`catalog::refresh_show` expires the kept detail and the last two
  seasons, `live_seasons`): it used to read the twelve-hour copy a page view
  kept, so a new episode reached Frog up to a day late. TMDB often lists an
  episode, or gives it its day, only after it airs; `episode.dated_at` is
  when Frog learned the day, and such an episode is announced within 36
  hours of that if it came out in the last week (`announce::LISTED_LATE`),
  only for a show listed and followed an hour before, so adding or importing
  a show announces nothing it already had. One account failing in
  `announce::run` no longer stops the rest. A new follower is told once per
  pair for good (ref_key `follow:{follower}:{followed}`, `follows::tell_followed`),
  so following again never tells twice, and so are a request to follow, which
  no switch turns off, and its yes. An answered request takes its line with
  it (`follows::forget_asked`), so asking again after a no is told again. The bell's
  number (`lib/inbox.svelte.ts`) is read on load, on focus and every three
  minutes. A version change is noted once per account at startup
  (`inbox::note_update`).
- **Who a watch was with is told, never written for** (`together.rs`). It
  names other accounts only, on the owner's own watches (`watch_with`). A
  request that makes watches says who was there in its marking (`with`),
  checked before anything is written; the watches it made are those after
  `together::newest_watch` from before it. A show's "watching with"
  (`watching_with`) names them on every episode ticked after, the browser
  extension's included. The people named get one line per show per day
  (ref_key `together:{owner}:{title}:{day}`, grown as more episodes come),
  and only their own Add to my diary writes into their account: copies of
  the watches on the same days, once each, naming the owner back. A line's
  watches are found by owner, title and day rather than by row id, because
  an undo puts a watch back as a new row; `WatchRecord.with` carries the
  names through undo. Off in Settings (`Wants::together`) takes an account
  out of everyone's picker. Marking a film watched asks nothing since
  2.3.0, so a film's company is said afterwards: on its page
  (`together.ts`'s `watchedFilmWith`, the line under the buttons on the day
  it was watched and the "…" menu any day after, for its last dated watch)
  or on the Diary's entry. Both are `PUT /api/diary/with`.
- **Events** (`backend/src/events/`, `HomeCarousel.svelte`,
  `EventTools.svelte`). A countdown on Home to a film's release, made by
  nobody: every six hours `events::auto` reads TMDB's films in cinemas in
  `FROG_REGION` (`/movie/now_playing`, three pages) and those coming to them
  (`/discover/movie`, release types 2 and 3, the next 45 days), and
  `auto::pick` takes the five most popular in cinemas (TMDB popularity 25
  and up) and the three most anticipated still to come (10 and up: a film
  not out yet is rated far lower, 23 for the most anticipated in Belgium on
  2026-12-19). A film that gets no event (a re-release whose day here is
  years back) leaves its place to the next on its list (`auto::next_to_try`,
  at most two passed over per wanted event): at Christmas the five most
  popular films in cinemas were re-releases, and Home had one event.
  `make::automatic` writes each new one with its day (`make::opening`) and
  its badge; `cargo run --example events_check` prints what would be picked.
  An event's `popularity` is TMDB's, written on every read, and orders Home,
  the most anticipated first. An administrator only takes one away, on the
  Events page, where each event has its tools under it for administrators
  alone (on or off for everyone, pin a moment, remove): a removed event is a
  row marked `removed` with its moment (`removed_at`), so it is not made
  again while the film still shows. Undo restores it, and so does Put back
  in the page's Removed list. A watch from before that moment still earns
  its badge (`EventRow::counts_until`); a later one earns none. Every event
  looks like Doomsday's: the title's backdrop and logo, the countdown, its
  accent. Zero is midnight on the release day where each person is (01:00
  where a zone skips midnight), unless a moment is pinned. A film stays an
  event while TMDB lists it in cinemas (`in_cinemas_at`, three days' grace,
  at least 7 days and at most 90 from zero: `events::ends`); a season
  gets 7. Home shows events from 45 days before (`SHOWS_FROM_DAYS`) among
  the titles of its carousel (below), with the countdown under the name. At zero, or on the first Home open within three days of
  it, a small burst of confetti plays (`Confetti.svelte`), once per account
  (`event_seen`), never under reduced motion. Two days after the event is
  over the worker deletes it; its badge goes with it unless someone holds it
  (`records::drop_unheld_badge`), and a removed event keeps its badge until
  then, so Put back gives everything back and nobody's badge is ever taken.
  Hide from Home is per account and also quiets its notifications (a week to
  go, the day before, out: ref_key `event:{slug}:{milestone}:{user}`, each
  sent only in its first hours). The badge, Opening Night: {name}, is the
  title's poster in a gold ring, drawn with tiny-skia and kept in the
  `badge` row (rule `event.{slug}.opening`). It is a moment (`eligible`)
  from a watch of the film while it is in cinemas (`events::badge_until`),
  or of an episode of the season in the three days from zero, so a bulk mark
  never earns it.
- **A badge given is celebrated once** (`BadgeCard.svelte`,
  `inbox::fresh_badge`). `/api/notifications/unread` also answers the
  newest unread badge notification of the last 48 hours, and the layout
  shows it as an achievement at the foot of the screen for seven seconds,
  once per notification on that browser (`frog.badge.shown.{username}`);
  it stays unread in the bell. A write that can earn one (`api.ts`'s
  `EARNS`) asks again 75 seconds later (`inbox.soon`), after the worker's
  minute has run.

- **Airing** (`airing.rs`, `routes/airing.rs`, the Calendar's Airing view). Once a day the
  worker reads TMDB's `/discover/movie` for films released in `FROG_REGION`
  in the window (last week to four weeks ahead; 25 pages, in cinemas or
  digital), then `/discover/tv`, every page, then each show and its running
  seasons, with
  `Tmdb::fetch`, which is never cached: kept whole, 2,700 shows would fill the
  database. Only a few fields are kept. A day is asked for in the viewer's
  zone (`tz`); an episode with a moment falls on that moment's day there,
  else on TMDB's day. One entry per show or film a day, most popular first, 30 at a
  time; the page groups a day by part of the day in the viewer's zone. There
  is no manga on it: TMDB has none, and the page shows only TMDB's titles.
  The page never reaches another site. A show with no moment from a streamer whose
  own shows go live at midnight Pacific (`airing::usual_drop`: Netflix,
  Prime Video, Disney+, Hulu, Max, Paramount+, Peacock) is placed by that
  hour and reads "Usually 09:00": a habit, never shown as its time and never
  announced. Broadcasters and the Chinese and Indian streamers vary show to
  show and are left out.
  On a phone the search, the genre and the kinds wait behind a Filters
  button beside the week's line (`filtersOpen`, with a count of those set),
  so the days start two rows higher; whose shows and the week stay out.

- **Ratings** (`backend/src/ratings.rs`) sit in `title_rating` on Frog's own
  title, matched only by provider id. MDBList's free tier is 1,000 requests a
  day: the worker reads 20 titles per half hour, in batches of 10, and stops
  at 200 left so opening a title still works. A title is asked about again
  after 3, 14 or 45 days by age. An AniList-only title borrows TMDB's score and
  logo through `anime_map` without being linked to TMDB: the sync decides that.
  AniList's scores are read with `Api::public`, so an instance without an
  AniList app (staging) has them too; a TMDB show mapped to several entries
  is scored by its first real season, never season 0's specials. An anime
  nobody has mapped yet (Japanese and animated, no AniList id from the map or
  MDBList) borrows the score of the one AniList entry with its name, year and
  form (`ratings::choose`); two that fit place nothing.
- **What is listed** (`quality.rs`, `backend/quality.json`). One gate for
  every list: search, Trending, top rated, recommendations, More like this,
  Home's hero, people's credits and Airing. `judge` is pure; its numbers
  are all in the JSON (feature films 40 min and up unless 200 votes, 15
  votes, TMDB keyword ids for shorts, music videos, making-ofs and
  concerts, talk and news shows by type or genre, reality under 60 votes,
  web episodes under 5 min except anime). **Each source is held to its own
  rules and no other's** (the owner's rule, 2026-12-24; all of them are in
  `docs/RULES.md`). Whose they are goes by whose facts an item carries
  (`SearchItem::source`), never by whose id: an anime the anime lists link
  to TMDB has TMDB's id and AniList's facts, no votes and no overview, and
  judged as TMDB's 23 of the 24 in "Airing this season" were hidden.
  AniList's titles are asked for a cover and not to be adult (its own
  `isAdult`) or a music video, nothing about how many follow them; a light
  novel is listed in Books alone (see "Light novels are AniList's");
  a book still gives way only to a manga people follow
  (`quality::books_give_way_to`). Hardcover's books go by
  `literature::not_literature`, Open Library's by that and `poor_record`.
  Sources still share a page: a manga's volumes are Hardcover's. A title out in the last 60 days, or
  not out yet, is judged by popularity or a collection instead of votes,
  which is what keeps Dune: Part Three and Avengers: Doomsday listed. The
  TMDB detail asks for `keywords` for this. A kept title's verdict is
  written whenever its detail is (`catalog`'s three ensure paths), and the
  worker reads older ones again, 25 every two minutes
  (`backfill_quality_once`). A stored verdict beats what a list item
  says; an unjudged kept title stays listed. There is no override by hand:
  the rules decide (`quality_override` is retired, read by nothing). Lists go through `routes::search::listed` after
  `annotate_library`, so a title in the viewer's library is never taken
  away; credits and Home call `quality::listable` before stripping
  overviews, which the gate reads. A talk or news show, hidden everywhere,
  still answers its exact name in search, stored verdict or not. Airing keeps every row and marks
  `listable`, so a show anyone follows still shows for them. Books leave
  out what AniList's manga search answers for the same words, and keep one
  card per series of volumes. Signal (2016) in Trending on 2026-12-08 was
  real: its second season started airing that week.
- **A misspelt search is put right by whole names** (`spelling.rs`, tables
  `known_name` and `known_name_list`, the "known names" job). TMDB and
  AniList answer a name only as it is spelt, so the 5,000 best known films
  and shows and 1,500 anime and manga are read ahead (about an hour the
  first time, again every 30 days), and a search nothing answers is asked
  once more by the nearest one ("breking bad"); the answer says `spelled`
  and the page what it searched for. A name compares whole, never word by
  word: "trones" alone is near a dozen words. The names in memory are read
  again when a list finishes.
- **A visitor's front page shows, then tells** (`Landing.svelte`,
  `PosterWall.svelte`). The hero is a tilted wall of covers from the rows
  the page already has, drifting (still under reduced motion), above the
  words on a phone and beside them from 1000 px. Each card is a small scene
  drawn from real titles; the figures in "See your year in numbers" are an
  example. "Know when it airs" picks from the week's Airing only shows the
  front rows know, one a day, in the visitor's own zone: the day's list by
  itself gave soaps. The heading is still the server's `.front-title`: its
  size in `app.css` and `#splash.front`'s padding in `app.html` move with
  the hero's.
- **Search asks for films and shows apart** (`/search/movie`, `/search/tv`,
  twenty of each a page): TMDB's mixed search shares its twenty with people,
  so after the quality gate a page could hold no films. Before anything is
  typed, Search lists the week's trending films and shows with a ranked top
  ten (each figure stands on its poster's foot, `.poster-room`, so a long
  name moves nothing); Manga lists AniList's trending or best rated manga
  and Books Open Library's books of the week
  (`/api/discover/trending?kind=`, `openlibrary::trending`, read as whole
  search documents from the index or one keyed search, since the weekly list
  carries no readers and every book would read as unread). People,
  Characters and Studios are tabs only once something is typed. A list's
  next page loads as its end comes near (`LoadMore`), watched again after
  every page so a short page never leaves it waiting for a press. The week's
  books the index turned away (no cover, not English) are asked of Open
  Library once a day (`trending:docs:`), not on every open of the tab.
- **A name answers however it is spaced** (`text::closeness`): "#like me",
  "likeme" and "#LikeMe" are the same name, as are "spiderman" and
  "Spider-Man". A title named exactly is listed without TMDB's English
  overview, which a show from Flanders or Korea often lacks (#LikeMe was
  hidden for it). A tag typed with its words apart is also asked of TMDB
  as one word (`run_together`), since TMDB finds "likeme" only by that.
  Open Library is asked in plain words (`openlibrary::plain`): its search
  is Solr's, and a colon, bracket or quote in a name answered nothing.
- **Search's All is ranked in one place, and stands in parts** (`ranking.rs`,
  `lib/search-merge.ts`). TMDB, AniList and Open Library are still asked
  apart, so a slow one never holds the others, but each route marks its
  items with `ranking::score` (`SearchItem.rank`): the name first (the
  points `routes::search` already used), then how known it is on a log
  scale against what counts as known at its source (20,000 TMDB votes,
  300,000 AniList members, 5,000 Open Library logs), a year typed after
  the name, the kind, a picture. The page merges by that number. Films and
  shows draw the moment TMDB answers, as before; a later answer is placed
  by `settle`: the first twelve cards on screen never move, what is under
  them is ranked again, and after 2.5 s (someone may be scrolling) late
  cards only go to the end. One exception, on purpose: a title that was
  named exactly takes its ranked place even late, or a book searched by
  name would sit under twenty films. One endpoint that waits for all three
  was tried first and took 0.6 to 0.9 s to draw anything; this draws in
  0.12 to 0.16 s for words asked before and 0.4 to 0.5 s for new ones,
  which is TMDB's own time. From `results` the list takes films and shows
  only: a book or manga Frog already keeps comes back there too, and would
  be a second card beside its own source's.
  Since 2026-12-17 what is read stands apart from what is watched (the
  owner's call: a mark in a card's corner did not tell a book from a film).
  Films, shows and anime are the ranked grid, "Films and shows"; books and
  manga are each a row of twelve with See all, drawn as books (`Poster`'s
  `book`, `BookCover`'s `card`: the title page's book, thinner, still until
  the pointer or the keyboard comes, standing on the lower edge of a
  poster's 2:3 room so covers of different shapes share one shelf). The
  Books and Manga tabs draw the same cards in a grid. `partOrder` puts
  first the part that holds the best named title, so a book searched by
  its name opens the page and "dune" still opens with the film; after the
  2.5 s the parts on screen stand and a late one goes under them. With a
  row under it the grid opens with twelve cards (`TOP_BRIEF`), not thirty,
  decided in the same step so cards never leave under someone scrolling.
  The book's class as a card is `.listed`: `.card` is `app.css`'s panel,
  and it drew a border round every book.
- **Search filters** match a name here, over three of TMDB's pages, because
  TMDB can only filter when there is no name (`/discover`). A status filter
  without "Not in my library" goes through `shelves::evaluate` instead.
- **Where someone is** (`region.rs`). Where to watch and a title's age
  rating answer for one country: the one chosen in Settings → Watching
  (the prefs' `region`, mirrored to `app_setting` `region` on every save
  as the time zone is), else the country the request came from
  (Cloudflare's `CF-IPCountry`, which costs nothing and is never kept),
  else `FROG_REGION`. `/api/auth/status` says both (`region`,
  `region_auto`), and the card's country links to the setting. TMDB's
  detail carries every country's services, so no extra call. An
  AniList-only title's links are kept under the instance's region for
  everyone. Airing's films and events stay the instance's: the worker
  gathers them once for all.
- **Awards are Wikidata's, and only Wikidata's** (`accolades.rs`,
  `Awards.svelte`, `/t/{id}/awards`, `/person/{id}/awards`; a member's
  request, 2026-12-31). A film, a show and a person list what they won and
  were nominated for: "award received" and "nominated for" on the item
  found by its TMDB id, plus, for a title, what people's items say they won
  for it, which is where most of a film's awards are kept. Who won carries
  a TMDB id, so names link and nobody is guessed from the credits. The
  other way looked at (TVDB, which wants a key, with three datasets kept on
  GitHub and nominees worked out from the cast) was left: four sources to
  watch instead of one, no licence on the Emmy dataset, and its nominees
  matched by spelling. Three
  things learnt from Wikidata that day: one query with a UNION of both
  directions times out after 60 s where the two apart take 0.7 s each;
  many names are kept only as `mul` now, so labels are asked as `en,mul`;
  and one win is said several times with different years (the film's item,
  the winner's, the nomination), so `read` gathers them per award, per
  award and year for a show or a person. In code it is accolades because
  `awards` is Frog's badges; people read Awards. Asked apart from the page
  and kept a week (`tmdb_cache`), empty answers too. Not in the prerendered
  page, and nothing for a title TMDB does not list.
- **A cast picture is laid over its circle** (`.face img` in
  `routes/t/[id]`, `position: absolute`). As a grid item its
  `height: 100%` never met the circle's height, so the portrait stood
  whole from its top, `object-position` did nothing, and a face low in
  the picture lost its chin (issue 215).
- **What is followed** is one SQL fragment, `release::FOLLOWED`, shared by the
  calendar, Airing this week and notifications.

- **Visitors and open sign-up** (`auth::Viewer`, `signup.rs`, `follows.rs`,
  `seo.rs`, `routes/front.rs`, `lib/sign-in.svelte.ts`). A route that shows
  what exists takes `Viewer`, which is an account or nobody (`NOBODY`, id
  0, which owns no row); signed out it counts the address against 120
  requests a minute (`throttle`), and pictures count apart (`Glance`, 600),
  since a front page is a hundred posters. Anything personal keeps `Auth`.
  In the app, `lib/open-pages.ts` names the pages a visitor may open, and a
  write answered 401 opens the sign-in sheet (`SignInSheet`) and then sends
  the same request again, so Add, Rate or Follow is done once they are in;
  a read that needs an account first (your shelves) asks for the sheet
  itself. Sign-up takes a name, an email and a password, five an hour per
  address, with Cloudflare Turnstile when `TURNSTILE_SITE_KEY` and
  `TURNSTILE_SECRET` are set (it lets people through when Cloudflare cannot
  be reached). Reserved names (admin, api, couchfrog…) and throwaway
  domains are refused. Forgot password (`/api/auth/forgot`, `reset::mailed`)
  emails a link that lasts an hour to a confirmed address, by username or
  email, answering alike whether or not the account exists. Nobody is
  handed a link: an administrator can give a member's account an address
  (`routes::admin::set_email`, kept as confirmed on their word,
  `signup::vouched`, with the address it had told) and have a link sent to
  it (`send_reset`, a day long, four an hour per account), for someone
  locked out of an account that has no address or one they cannot read.
  The administrator learns only that it went. The rules of rank are the
  usual ones (`may_manage`): never an owner's account, an administrator's
  only as an owner, your own in Settings. Without a mail relay only the
  owner has `frog owner-reset-link` on the server. With `SMTP_URL` and `MAIL_FROM` a new account gets a
  link that lasts two days (`email_verification`, by its hash) and stays
  out of everyone's sight until it is opened (`profiles::visible`,
  `store::shown_to`, `recommend`); without them an account counts as
  confirmed at once. Accounts made any other way (setup, tests) are
  confirmed from the start. Following is one way: whose watching you see
  on Home and Activity's Following is whom you follow
  (`store::shown_to`), never yourself; Activity's Everyone is you and every
  open profile. People lists every confirmed account the viewer may see
  (`profiles::listed`), whom they follow first. A
  recommendation or "watched with" needs both ways. The migration that
  opened sign-up made everyone already here follow everyone else. Invite
  links are gone; `/join?code=…` lands on sign-up. Each page is served with a head of
  its own (`seo::head_for`: a title's name, picture and JSON-LD), written
  between the `<!-- brand -->` markers of `index.html`; with no `APP_URL`
  every response says noindex and robots.txt refuses everything.
- **What the security review of 2026-12-30 settled.** Each of these was a
  hole any account could use; keep them shut. What is still open is in
  ROADMAP.md.
  - **An undo is the browser's word.** `restore_entries` writes what it is
    sent into the signed-in account, so the route checks it first
    (`routes::library::undo_checked`): no more titles than any action, and
    `together::keep_nameable` drops anyone the account may not name. By
    number, any account could be named, and the library answered its name.
  - **A book's length is everyone's.** `catalog::set_chapters` moves every
    reader's place (`rescale`), so `routes::titles::may_recount` lets a
    member change chapters or pages only while nobody else is in the book.
  - **A session is not the password.** `auth::check_password` takes the
    state and counts wrong tries against the account, eight in ten minutes
    as at sign-in. A right password at sign-in clears the account's count
    and gives the address only that try back (`release`).
  - **An IPv6 caller is its /64** (`throttle::network`), in every limit
    that counts an address.
  - **The picture proxy keeps one key per picture and runs no script.** A
    path with `?` or `#` is refused (`images::cached_image`): each was the
    same picture under a new key. Anything that is not a plain raster
    picture (TMDB's SVG logos) is sent as a download with a sandbox policy
    (`routes::images::proxy`), which `<img>` ignores.
  - **A mailed link's host is never a header a caller can add**
    (`seo::origin` reads `Host`, not `X-Forwarded-Host`).
  - **A reset ends the extension's tokens** with the sessions
    (`reset::redeem`).
  - **The offline copy goes when the server says nobody is signed in**, or
    that it is someone else (`session.refresh`).
  - **The extension's toast takes real presses only** (`isTrusted`): its
    shadow root is open, so a page could click Log itself.
- **Titles are Frog's** (`backend/src/catalog.rs`,
  `docs/CATALOG-IDENTITY.md`). `title.id` is the identity; provider ids are
  rows in `title_external`. `/t/{id}` is a title's page and API; a
  provider's address opens it and moves there. Seed and verify scripts open
  titles by TMDB address first (`titleApi` in each), and SQL-written fixtures
  add their `title_external` row (`backend/tests/common`'s `title_seed`).
- **Backups leave the server, for thirty days.** Every nightly and pre-update backup is
  age-encrypted and pushed to the private `Frog-Movie-Tv/Frog-Backups` with
  the server's deploy key (`/opt/frog/backup-key`; the organisation allows
  deploy keys since 2026-10-30). The server holds only the public half of the
  age key; the owners keep the private half, and without it no backup opens.
  A real restore of the newest copy from that repository into a throwaway
  instance was done on 2026-10-30: 2 accounts, 193 library entries and 6,909
  watches, the same as production. The repository is one commit holding the
  last thirty days, force-pushed each run (`backup.sh`), so a deleted
  account leaves the backups with its last copy. `docs/DEPLOY-ORACLE.md`
  steps 7 and 10.

- **Health, and the status page** (`routes/meta.rs`, `uptime.rs`,
  `deploy/sites/`): `/healthz` is alive with its database; `/readyz` also
  asks TMDB with the instance's key (`/configuration`, three seconds at
  most, kept a minute), for an outside monitor; an instance with no TMDB
  key is ready on its database alone (`"tmdb": null`). Both answer 503 when
  not. The status page and the API guide are static pages Caddy serves on
  their own names, so the status page still answers when the app is down;
  it reads `/status.json`, which the `uptime` job fills, checking every
  provider Frog reads (`uptime::PROBES`: TMDB, AniList, TVmaze, Open
  Library, Wikidata, Wikipedia, Hardcover, MDBList, Metron and Cloudflare
  Turnstile) at an address that needs no key, where a 400 or 401 still
  counts as up. **Metron is asked for its `robots.txt`, never its API**: a
  keyless call there answers 401, and Metron's firewall (fail2ban, in its
  public repository) shuts an address out for 24 hours after three of those
  in five minutes. The check asked every five minutes, and a restart asked
  once more; production was shut out from 2026-12-24 12:19 UTC. When comics
  stop, look for "refused" in the log and try metron.cloud from the server
  before suspecting the code. The pages wear the
  app's Glass colours (`deploy/sites/common.css`), and `npm run icons`
  writes their logo, icon and the brand.json name (`data-brand` spans,
  `application-name`, which their scripts read). `STATUS_URL` and `API_URL`
  link to them from the footer and Settings → Connections.

- **Server jobs report to Frog through `ops.jsonl`** beside the database.
  `update.sh` and `backup.sh` append one line per outcome through
  `deploy/ops-log.sh` (kinds: backup, update, rollback, restore). `crate::ops`
  reads it for Administration's Server section. A watcher every 5 minutes
  pushes each new failure to administrators once; a failure that repeats the
  previous one of its kind (the timer retrying a broken release) stays quiet.
  Each administrator's mark is `app_setting` key `ops_seen`. The scripts
  reach the server only by re-running `install.sh` from a checkout, never
  with an image update, so each line also carries the scripts' fingerprint
  (`ops_scripts`), the image carries its own release's under `/app/deploy`,
  and Administration → Server says when they differ
  (`ops::scripts_current`). The two hash the same bytes; the Rust test pins
  what the shell prints.

- **Migrations are never edited once applied** — sqlx compares checksums and
  refuses to start, which takes a running instance down on its next deploy.
  Add another file. New ones get timestamped names, **digits only** before the
  first `_` (`202610271200_anilist.sql`): sqlx reads that part as a number and
  a `T` in it fails the build.
  **Migrations stay additive**: a failed update rolls back to the previous
  image, which skips migrations it does not know (`set_ignore_missing`) and
  has to run on the newer schema. A destructive change takes two releases;
  `docs/DEVELOPMENT.md` has the rule. One taken in a single release raises
  `db::SCHEMA_GENERATION` (2 since 1.5.0 dropped `title_airing`; 3 since
  2.4.0 turned a book's chapters into pages and added comics), so a failed
  update restores the snapshot instead. If the previous image still fails,
  `update.sh` puts back the plain snapshot it took just before the update.
  `db::heal_line_endings` forgives a checksum that differs only in line
  endings, which is what lets a database move between a Windows checkout and
  the server.
- **One long word cannot widen a page.** `body` sets `overflow-wrap: anywhere`,
  which every page inherits and which also lowers the least a flex or grid track
  shrinks to. The cost is that tight rows of Frog's own words can stack letter by
  letter, so those set `overflow-wrap: normal` (Settings → Home, What's new's
  version column). `verify-long-names` compares every page with the rule on and
  off, and text kept on one line with `nowrap` still needs `min-width: 0` on its
  column. The Playwright test `a very long name never widens a page on a phone`
  is the guard for anything new.
- **Verify scripts** live in `frontend/scripts/`, each starting its own server
  against a throwaway database: `verify-stats`, `verify-push`,
  `verify-shelves`, `verify-because`, `verify-anime`, `verify-leapfrog`
  (AniList is a stand-in server inside it), `verify-profile-stats` (no TMDB:
  it writes a small library straight into the database with `node:sqlite`),
  `verify-2fa`, `verify-diary`, `verify-import`, `verify-polish`,
  `verify-long-names` (real titles, ordinary and very long names, phones),
  `verify-pictures` (uploads in Chromium, as Safari with no WebP writer, and in WebKit; needs `npx playwright install webkit`),
  `verify-trailer` (the trailer behind a title, frame by frame against
  YouTube's own player; `--webkit` for Safari's engine), `verify-accounts` (sign-up,
  isolation, devices, switching off), `verify-pull` (pull to refresh with
  real touch input), plus `npm run pwa-check` and
  `npm run audit`. The ones that reach TMDB need a valid key; with a bad one
  every TMDB page answers 502.
- **Web Push in tests:** headless Chrome throws away displayed notifications,
  and Playwright's `--disable-background-networking` cuts it off from FCM.
  `verify-push.mjs` keeps background networking and records the worker's
  `showNotification` calls instead.
- **AniList** — placing, syncing, AniList-only titles, season ratings and
  the `anilist_check` example: [docs/ANILIST.md](docs/ANILIST.md).
- **Released and status** (`backend/src/release.rs`): an episode is out when
  its date has passed, or, undated, when a later one has aired — the
  `released!()` SQL fragment, used by progress, Home, bulk marking and the
  export. `desired_status` keeps paused and dropped, makes anything with
  nothing out planned, unwatched released episodes or caught up on a running
  show watching, and the rest completed. `reconcile` runs after every tick,
  every sync and every show refresh.
- **Imports and exports** — matching, conflict modes, Netflix, the backup
  formats: [docs/IMPORTS.md](docs/IMPORTS.md).
- **Library filters** live in the address, read through `lib/address.ts`,
  because a shallow navigation leaves `page.url` where it was. Your own
  library is read whole once per open (`wholes` in `LibraryBrowser`) and
  every filter, sort and count after that is `lib/library-filter.ts`'s
  `narrow`, in the browser, with no request: it mirrors the server's rules
  (a status counts every filter but itself, empty sort values last, ties by
  name without case) and matches `search_name`, which only the owner's
  items carry. Opening the page or a change elsewhere reads it again behind
  what is drawn. Someone else's library still pages from the server. On 172
  titles a chip went from a 42–103 ms round trip to 27–45 ms to the screen.
- **Where time goes** (`timing.rs`). Every provider call ends in
  `.timed("tmdb")` (or anilist, tvmaze, openlibrary, …) instead of
  `.send()`, and every response carries `Server-Timing`: `app` for the
  whole request and one entry per provider with its calls, so the browser's
  network panel shows what a slow page waited on. A call of a second or more
  is logged at info. Search answers are cached a day (`SEARCH_MINUTES`).
  Books answer from Frog's own index first (see "A book search answers
  from Frog's own index"); Open Library is given 1.5 s (`BOOKS_WAIT`) and
  the answer says `pending` while it finishes behind, when the page asks
  again at 1.2, 2.5, 5 and 8 s. A studio's has-titles check waits 700 ms (`STUDIO_WAIT`),
  after which a studio already kept or with a logo stays. Measured on a
  debug build: search 162 ms uncached (TMDB 109) and 41 ms cached, a slow
  Open Library search 2.6 s before and 1.5 s now, then 27 ms.
- **The app starts from who it remembers** (`lib/session.svelte.ts`,
  `app.html`). `/api/auth/status` is preloaded by the page itself, so the
  answer is there when the scripts are. An account this browser remembers
  as signed in draws at once from that and asks for its data straight
  away; the server's answer is written over it field by field
  (`Object.assign`), because a new object sent every page back for its
  data a second time. A session that ran out goes to sign-in when the
  answer comes. A visitor still waits for the answer, behind the mark in
  `#splash`, which the layout removes.
- **Two pages hold four.** Calendar looks ahead: Month, Agenda and Airing
  (`/calendar?view=airing`, drawn by `AiringView.svelte`). Activity looks
  back: Everyone and Diary (`/activity?view=diary`, `DiaryView.svelte`).
  The Diary shows a month at a time, or Full history; a search always reads
  all of it (`/api/diary?q=`, and `title_id=` for one title, which is what a
  film's Watch history asks). Watches with no date come last, one line per
  title (`/api/diary/undated`).
  `/airing`, `/diary` and `/calendar?view=diary` only send people there, so
  old links and bookmarks still work. Saved settings move as they load
  (`current()` in `lib/settings.svelte.ts`): the menu's place that held
  Airing or the Diary becomes Activity's, a tab or landing page goes where
  its page went, and hiding either hides nothing.
- **Home is one moving thing and quiet rows** (the owner's design,
  2026-12-29: no frames, counts or helper buttons; only the hero moves).
  The hero (`HomeCarousel.svelte`) is a slow strip of up to eight titles, one
  of each kind in turn (`home-slides.ts`: events, what you are watching, what
  airs this week, recommendations, trending): posters, with the backdrop of
  the one in the middle behind them, drawn on one WebGL canvas
  (`carousel-gl.ts`), straight and on one line, never bent (the owner's
  call), where `carousel.ts` puts them, pure and tested. Without WebGL2, or once the browser takes it away, the same cards
  are plain images (`flat`). The canvas is set up once per hero (`run`): one
  whose context was let go cannot start again. Only the title in the middle
  can be reached; the rest are `inert`. The strip stops for the pointer, the
  keyboard, Pause and reduced motion. A backdrop is asked for only as the
  strip comes to it (`asked`: the middle title's and its neighbours'), 780
  wide on a phone: eight of 1280 at once held back the posters the opening
  waits for. Where nothing hovers, Previous and Next are not drawn (a
  finger turns the strip) and Pause is, beside the buttons: something that
  moves by itself needs a way to stop it. A resize draws the canvas again in
  the same step (`measure`): a canvas given a size is wiped, and a frame
  later was a flicker. `HomeFeed` draws the rows with
  `HomeCard`: each row's name is the link to its page.
- **Opening the site on Home plays the opening** (`opening.svelte.ts`, about
  2.75 s; `data-opening` on `<html>`): the covers rise in an arch round the
  name, which then travels to the bar. Never on another page, never for a
  visitor, never under reduced motion, and it gives up after 3.5 s without
  Home's answer. The offline worker is registered three seconds after it
  (`+layout.svelte`): installing it downloads the whole app (some 245
  files after every release), which used to share the line with the page
  being opened.
- **Home's rows stand in the order someone puts them** (`HomeOrder.svelte`,
  in Settings → Home and behind Edit Home at Home's foot). `HOME_LAYOUT` is
  the order it comes in: Up next, Coming up, Collections, then the rest.
  From 761 px a row with few titles shares its line with the next and cards
  grow a little to fill what is left (`lib/home-rows.ts`, pure and tested).
  A row that scrolls keeps the page's width: sharing, it was cut off in the
  middle of the page, and with Activity before it one part came out below
  nothing, which broke the whole line. The one exception fills a hole: a
  line its cards cannot fill by growing (one cover between two full rows)
  takes the scrolling row after it, else before it, which shows as many
  whole cards as the line has left. Each column counts the gap after its
  last card as its own (`--between` in `HomeFeed`), so a cover is as wide
  in a row of one as in the row of five beside it. Lying pictures (Up
  next) and covers on one line are one height, or the room under the lower
  ones stood empty: a cover is `u` wide and a lying picture 2.4 of that
  (`columnsOf`), and since a cover alone is then narrower than its row's
  name, its column keeps room for the name (`--head`) and the card takes
  its width from the line, which is a container (`cardOf`, `--card`). A
  fan of covers has a height of its own and shares only with fans.
  Activity takes what the
  pictures beside it leave: three cards in one column beside pictures, four
  in a column of its own, six in two or three columns (container queries
  in `HomeFeed`). On a computer a row shows whole cards and
  stops at the page's edge (`Rail`'s `poster`); the rest is a scroll or an
  arrow away. Up next's cards carry a thin bar of how far through the show
  someone is (`HomeCard`'s `progress`). What is read (a book, a manga,
  a comic) is drawn as a book there too (`HomeCard`'s `book`, the card
  Search and a collection use), with no bar: its line says where someone is. A row's track keeps room over its cards
  (`Rail`'s `.track`, 14 px, 20 on Home): a turned book's corner stands taller than its
  room, and a track that scrolls cuts what leaves it. Home has no type of
  its own: its headings are the site's, and the hero's buttons are `.btn`.
  The top bar on Home is the bar of
  every page; only the opening clears its fill. Accounts
  from before the shelves had them put on top without asking; that exact
  order becomes `HOME_LAYOUT` once (`GIVEN`, `ORDERED` in `homeRowsSeen`).
- **Home ticks the next episode** (`HomeCard`'s tick, `menus::nextEntry`,
  the same action as the title page's), and the hero's Watched is the same.
  Library cards say what is new (`LibraryItem.new_episodes`,
  released in the last seven days and unwatched, `ItemFacts.fresh`) and
  what is next (`next_episode`, after the furthest watched); the New chip
  is `narrow`'s `fresh`, counted like a status.
- **A title's page reads two things apart** so it never waits on them:
  `/t/{id}/keepers` (how many here keep it, watch it, finished it, counting
  only accounts others may see and never a private entry) and
  `/t/{id}/episode-scores` (TMDB's score per episode, by season, with the
  viewer's watches; the grid stays folded past 300 episodes). Cast episode
  counts come from TMDB's aggregate credits, now always asked for a show
  and cached like the rest (`tmdb::count_episodes`).
- **A ladder is one badge on the Badges tab** (`badge-board.ts`'s `climbed`):
  its highest step held, with the next step's progress, or its first step
  before any. Each step is still its own award, so totals, the detail's
  ladder and Administration are unchanged. A run that gives a ladder's next
  step tells only its highest one, as "Your badge went up to …" when a lower
  one was held (`give::headline`, payload `up`), and the new step takes the
  lower one's place and its beside-the-name choice (`below_on_ladder`). An
  event badge not yet earned is left off the board and its total (`secret`):
  what an event will be is the event's to say.
- **Your week is only yours** (`digest.rs`): episodes, films, chapters, the
  time they took and the most watched title, nothing about other people or
  what airs.
- **Rewind** (`stats::rewind`, `YearInReview`, opened by Stats' "{year} in
  review") is one year, or one month of it (`?year=&month=`), from the first
  of the month or year where the account is, counted as Stats counts:
  titles still in the library, dated watches only. A whole year also
  answers its twelve months for the bars; the picture to save is drawn
  again for the year chosen.
- **Installing the app** (`lib/install.svelte.ts`, `install-way.ts`,
  `InstallGuide`). The layout catches `beforeinstallprompt` as the app starts
  and holds it; from the third visit the guide offers Install, or the
  steps for the browser it is in (`installWay`), on Home only
  (`comesItself`): elsewhere it sat over the Library's edit bar, and the
  Playwright edit-mode test is what caught it. Any browser on iOS (Share →
  Add to Home Screen), Safari on a Mac (File → Add to Dock), Android's
  browsers without a prompt (the menu's Install or Add to Home screen), and
  a Chromium computer with no prompt yet (the address bar's install icon,
  offered only from Settings, since such a computer usually cannot).
  Nothing shows when the app is already installed or the browser cannot
  install (Firefox on a computer). Dismissed is for good, on that browser;
  Settings → Connections (`InstallApp`) opens it whenever asked.
- **Every event can be hidden at once** (`app_setting` `events_hidden`,
  `/api/events-hidden`): Settings → Home or the menu on an event in Home's hero. Home then
  has no event and no event reminder is sent; the Events page still lists
  them, under a note that they are hidden, with a button to show them.
- **A shelf is called a collection** wherever someone reads it (the owner's
  call: a shelf sounded like the Bookshelf). Code, the API and addresses
  (`/shelves`) keep shelf.
- **Shelves have one place on Home**, the Collections row. A shelf used to be
  able to add a row of its own, which showed it twice; saved layouts lose those
  rows as they load (`introduceRows`).
- **Shelves are a bookcase** (`shelves::bookcase`, `lib/books.ts`,
  ARCHITECTURE.md). Time left is `shelves::lengths`: a show's released,
  unwatched episodes from the list, TMDB's count × runtime when none are
  listed, a film's runtime until a watch or Completed; a title not out yet
  has none. A spine's width follows the whole length on a log scale, 13 to
  42 px, so a series reads thicker than a film without One Piece taking the
  shelf. Its height is one per kind (`spineHeight`), so a shelf reads as a
  set; the name over a book floats in the room above the shelf, never over
  its neighbours. Every shelf stands on a floating ledge (`Ledge.svelte`),
  the Shelves page's and the Bookshelf's alike, with no case around it; an
  opened shelf keeps a plank deep enough for each title's card on a
  computer, and on a phone stands on the same ledge with the names under it.
  A held book on a phone's Shelves page lifts only as far as its scrolling
  row has room, with no label over it, which the row would cut off. Opening a shelf zooms in from the row clicked (`--zoom-x`/`--zoom-y`
  on `<html>`, `data-zoom` for the transition's length): its data comes from
  `lib/bookcase.ts`, read on hover, because a zoom into a spinner shows
  nothing. Only that shelf's books are named for the view transition; naming
  every poster on the page made each navigation slow. A shelf's sort and the
  bookcase's filter live in the address.
  A book's own page draws its cover as the book (`BookCover.svelte`): the
  whole cover at its own shape, read from the picture as it loads, since a
  2:3 crop zoomed most covers in, turned so its block of pages shows, as
  thick as its page count says, in a light of its cover's colour
  (`.book-light`) instead of a stretched copy of the cover. The owner chose
  this over the ledge version on 2026-12-16. The 3D needs `preserve-3d`, so
  nothing on the book may carry a `filter`, which flattens it. The book is
  only two faces, the pages first and the cover last in the markup, and
  never fades in: where a browser flattens it (Playwright's WebKit does)
  the cover is still what is drawn on top. A back cover, out of sight at
  these angles, was drawn over the front there. A manga's
  and a comic's page draw theirs as the book too, in the poster's place;
  films and shows keep their poster. A book's hero is a grid of its own
  (`.hero.book`): the book, then its name, buttons and description in one
  column, then its Information as a panel where the screen is 1100 wide
  or more, and under both, two across, on a tablet. A book has no Details
  section. On a phone the words leave their column (`display: contents`)
  so the name, author and score stand beside the book and the rest runs
  the screen's width; the fourth row beside the book is `1fr`, or the
  book's height was spread between the lines. The server names the cover
  in the page's head (`seo::first_pictures`, `Head.cover`) with the very
  `sizes` `BookCover` is given, so keep the two the same. A Hardcover
  book also lists its series in reading order under the hero, one book
  per place (`hardcover::series_books`: Hardcover files every edition,
  translation and audio drama under a series). Playwright's WebKit on
  Windows draws no 3D at all, so check the turned book in Chromium
  (`chromium.launch({ channel: 'msedge' })`) and layout and pictures in
  WebKit.
- **Shelves face out** (`routes/shelves`, `ShelfRow.svelte`,
  `ShelfCard.svelte`, `FaceOut.svelte`, `lib/books.ts`; the owner's pick
  over spines, Figma of 2026-12-20). The Shelves page is a row per shelf on
  a computer (its name, facts and a bar of how much is seen on the left, its
  covers standing face out on a ledge) and a card per shelf on a phone,
  (Home's Collections draws a fan of three covers). The next title to see wears a NEXT
  tag, seen ones are dimmed with a check, and what does not fit is a "+N"
  tile. `tallyOf`, `nextOnShelf` and `shelfNote` in `books.ts` work those
  out from the bookcase's answer; seen is the server's word
  (`shelves::bookcase` sends each book's `watched`, as `lengths` counts it),
  with a guess from status and time left only for an answer without it. One
  shelf (`routes/shelves/[id]`) is two columns on a computer: its name,
  three figures (titles, seen, time left), "Next on this shelf" with Seen,
  and its actions on the left; sort chips, a Covers | List switch and the
  covers, six to a ledge, on the right. A phone has the same in one column,
  three covers to a ledge. Seen is the title page's own action (`seenIt` for
  a film, `nextEntry` for a show in progress or something read), so its Undo
  is the same. A shelf holds anything (the owner's pick of 2026-12-28): films,
  shows, anime, manga, books and comics together, books and comics drawn as
  books, each with its name, kind and place under the ledge
  (`lib/shelf-words.ts`). Where kinds are mixed, chips narrow to one of them
  (`?kind=`, `partOf` in `books.ts`; the server says which titles are anime,
  `shelves::anime`) and the order is a `Select`. Add titles (`AddTitles`,
  `?add=1`) searches everything at once. Time to watch counts films and shows
  only; what is read is counted in titles. The List view (`ShelfList`) is the
  owner's own words: name, year and length, no cover, no ledge, nothing over
  it. `?view=list` and `?unseen=1` live in the address beside the sort.
- **A phone has five tabs** (`+layout.svelte`, `lib/settings.svelte.ts`):
  Home, Search, Library, Calendar and You. You is a menu over the page
  (`.you`, `role="menu"`): the profile, then Activity, Stats, People, Rate
  your library, Badges and Events, then Notifications, Settings, Import &
  export, What's new, Administration and About. A tab pressed while it is
  open closes it, and no tab reads as chosen meanwhile. A phone has no
  bell and no account menu: You carries a dot while a notification is
  unread, with the count on its Notifications row, and signing out is
  Settings → Data's. Shelves left the
  menu for the Library's switch, so the Library tab is the place for
  `/library`, `/bookshelf` and `/shelves`; a saved `navTabs` loses
  `/shelves`, and one still in the old default order takes the new one
  (`current()`). A computer's top bar is as it was, without Shelves.
- **Every page follows one drawing** (the Figma file approved 2026-12-20,
  which is the specification for a new page too). A computer's page is
  1280 wide: its name at 40 px, a line under it, chips (`.chips`, a
  `role="group"` of `.chip` buttons with `aria-pressed`) where a page
  narrows, and panels (white at 5%, a 7% stroke, radius 18 to 20) for the
  detail, often a list beside a narrower column of panels. A phone's inner
  page opens with `PhoneHead` (Back and the page's name; Back is the
  browser's own step when the page before was the app's, `lib/came.svelte.ts`),
  20 px sides, and the side column as chips or under the list. Two things
  are the owners' call over the drawing: the wordmark's "Frog" stays green
  (`--brand-frog`) with the mascot beside it in the bar, and the waiting
  mark is the mascot (`Spinner.svelte`, `.loading-mark` in `app.html`).
  A form's dialog (`ReportDialog`, `NewShelf`, `PeoplePicker`) has a close
  button in its corner, its choices as rows with a radio dot or a tick at
  the end, and under 600 px is a sheet from the foot with a grabber. The
  library's filter panel picks a kind with chips and yes-or-no filters
  with switches (`input.toggle-switch`). `AddToShelf` lists each shelf
  with a tick box and its count (`shelves::holding`). What a drawing shows
  and the server cannot answer is left out and listed in ROADMAP, never
  filled with made-up data.
- **A small pop-up opens beside what was pressed, on a phone too**
  (`lib/onscreen.ts`; the owner's rule, 2026-12-20). A menu, a list, a
  score, a day, a colour and a shelf list stand beside their button
  (`anchorTo`), between the top bar and the tab bar (`screenRoom`, which
  also takes the on-screen keyboard off the foot). A button that is not
  drawn has no place: a phone keeps a title's shelf button behind its "…"
  menu, and the list then opens beside the row pressed there, read once as
  it opens (`lastPress`); it used to open in the screen's corner. A question
  with no button of its own ("When did you watch this?") stands beside the
  last press as well (`besidePress`). A form or a large panel (New shelf,
  the filters, Recommend, sign in, a report) is a centred dialog on a
  computer and a sheet from the foot on a phone (`SHEET_QUERY`; `anchorTo`'s
  `sheet` leaves a panel to that CSS). A pop-up is measured by its
  laid-out size (`offsetWidth`), never `getBoundingClientRect`: it grows
  in as it opens, and measured mid-growth a shelf list read narrower and
  stood 8 px past a phone's edge.
- **A phone keeps two things docked over the tab bar** (`.search-dock` in
  `routes/search`, `.act-dock` in `routes/t/[id]`; both `z-index` 37, under
  the You menu's 39 and the tabs' 40). Search's field and its filters sit at
  the foot and ride up with the keyboard (`visualViewport`, `--keys`); above
  760 px the dock is no box at all (`display: contents`). A title's buttons
  (`TrackControls` a second time) come in once the hero's own row has
  scrolled away under the top bar (an `IntersectionObserver` on `.actions`).
  Either sets `--dock-lift` on `<html>`, which `Toasts` and `BadgeCard` add
  to their foot so a note never covers a dock. `Toasts` says how tall its
  stack stands (`--toasts-tall`), and `BadgeCard` stands over that: a
  celebration drawn on a toast kept its Undo from being pressed.
- **A phone lists; a computer shows cards** (`LibraryBrowser.svelte`,
  `TitleRow.svelte`, `ContinueCard.svelte`). Under 760 px your library in
  poster style is rows: a small cover, the name, a line of what is next ("S2
  · E4 next · 6 left", "Chapter 12 next", else year, kind and status;
  `rowLine`), its progress, and a tick that is Home's (`nextOf`,
  `menus::nextEntry`). The statuses are one scrolling row beside an icon for
  the filters, and Select titles moved into the "…" menu. Search's films,
  shows and anime are rows too (`TitleRow`, with + or the title's menu at
  the end), three to a part in All with "See all N" (`ROW_SHOWS`); books,
  manga and comics keep their covers.
- **Before and next** (`PartsStrip.svelte`, `watch-order.ts`'s `partsAround`
  and `partWhen`). Under a title's buttons: the part before it and whether
  it is seen, this one, and the next with its day while that is still to
  come ("31 Dec · 12 days", "Date to be announced"). It is a shorter drawing
  of the watch order the page already carries, so it costs no request:
  neighbours on the main line for a chain, the thread's nearest in a
  universe, and nothing for a title that stands alone or is an extra.
- **What made a large library slow** (found on 2026-12-28 on a copy of the
  live data, with an account of 10,990 titles and 38,072 watches). None of it
  was the machine: each was work repeated per row that could be done once.
  Activity counted a day's status changes again for each of them (5.7 s, a day
  of 12,000 from an import); an undated episode's "is it out" read its whole
  show (`idx_episode_dated`); a title's merged ids read the whole title table
  (`idx_title_merged`), which with one round of queries per title meant an
  export never finished (`transfer/export.rs` now reads each table once and
  groups by title); Stats looked up a poster for every name in every cast to
  show ten; a list of twenty search results read every id in the library
  (`store::library_ids` takes what is wanted). Before adding a query to a
  list, ask what it does for that account. `ItemFacts::load` and `/api/library`
  ask side by side (`tokio::try_join!`), which is why the pool holds sixteen
  connections. `db::connect` reads the file in place (`mmap_size`), and moves
  rows a thousand at a time (`row_buffer_size`): at sqlx's fifty, half the
  time of a long list went to two threads waking each other. A library list
  leaves the synopsis out (`LibraryItem::as_card`).
- **AniList's "slow down" holds for every call** (`Pace.held`), and people,
  studios and characters wait one second for it at most (`MORE_WAIT`): the
  answer says `pending` and the page asks again, as it does for manga.
- **Administration never reads the database for anyone** (2026-12-24, the
  owners' call): no table browser and no storage breakdown. The breakdown
  asked SQLite's `dbstat`, which walks the whole file: 697 MB on the live
  server took two minutes a time, each reload started another, and eight of
  them held all eight connections, so the site was down until they ended.
  The size shown is the page count in the file's header. Anything an open
  page asks for must not grow with the size of the database.
- **A busy database is an error, never a sign-out** (`auth::session_user`):
  a session that could not be read used to answer 401.
- **Pictures are remade one per core at a time, four at most**
  (`images::remade`). A decoded cover is tens of megabytes, and a search full
  of comics decoded thirty together and was killed at the container's 320 MB
  (2026-12-23 and 24).
- **The image tells glibc to keep two arenas** (`Dockerfile`,
  `MALLOC_ARENA_MAX`, `MALLOC_MMAP_THRESHOLD_`). The kills went on after
  that (2026-12-25 and twice on 26): the process held 600 MB, 270 in memory
  and 330 in swap, in eighteen 64 MB arenas, with a heap of 12 MB. glibc
  gives each thread an arena, up to eight a core, and Frog's threads come
  and go, so each left one part full. Near the limit every query read from
  disk: one day of Airing took 3 s, 13 ms on a laptop. The setting stays on
  the Ampere: what Frog does not hold, the system keeps the database in. When the site is slow
  on the server, look first at `docker stats` and
  `dmesg -T | grep -i oom` there, then at the code.
- **A visitor's front page and Airing are kept five minutes**
  (`prerender::Kept`, `AppState.pages`). They are the same for every
  visitor and take some 180 queries to write, ten times a plain page; one
  writing at a time, the rest wait for it. Signed in, neither is written.
- **Administration's roles and log** (`auth::Role`, `ModAuth`,
  `admin_log.rs`, `lib/admin-log.ts`). Moderator is `app_user.moderator`
  beside the old `role` column, whose CHECK a migration cannot widen;
  `standing` is the generated column that says both. A moderator sees People
  (no emails) and Reports and acts on members only; the server decides
  (`routes::admin::outranks`), the page mirrors it (`manageable`). Everything
  done writes a line with a word and a detail, never an email address, and
  the sentence is made in the browser. Acting on a report closes it, and
  Undo opens it again. A warning is a notification (kind `warning`) and an
  email, and names nobody. An announcement is one row, shown until it is
  closed on that browser (`frog.announcement.closed`). Frog keeps no network
  addresses, so one to block has to be typed in, from Cloudflare's log.
- **Administration shows initials on purpose.** A picture is served only to those
  who can see the profile (`visible` in `routes/profiles.rs`), so drawing one
  there would show it for an account whose profile is hidden.
- **Every theme is checked for contrast** (`tests/profile-colours.test.mjs`,
  read from `app.css`): text, dim and faint text at 4.5:1 on the page, and
  the accent's ink at 3:1, the bar for bold button labels, since an accent
  bright enough to read as text on a dark page cannot also hold 4.5 under
  white. Glass's blue went from #3d9bff to #3893fa for it, and on
  2026-12-30 the accent became the name's own green (#6cc46b with dark words on
  Glass, #2c7742 with white on Glass Light, the owner's call over the violet of
  2.2); the extension wears the same.
- **Themes are tokens only, five of them** (Glass, Glass Light, Pond, Ember,
  Aurora). Each block also answers to `data-theme-preview`, which is how
  `ThemePreview` draws a theme as itself inside another. Aurora's light
  drifts (`body::before`), still under reduced motion. Dark and Light went
  in 1.12: `moveTheme` sends them to Glass and Glass Light. Poster light
  (Settings → Appearance) sets `--room` on the body from a title's palette
  while its page is open.
- **The first frame wears the theme** (`app.html`'s first script,
  `rememberLook` in `lib/settings.svelte.ts`). Every page drew its waiting
  mark dark, whatever theme was chosen. The look is kept on the browser
  (`frog.look`: theme, tone, page colour and the properties a first frame
  shows) and put on before anything draws; the script stands above
  `%sveltekit.head%`, whose own policy would refuse it. The tone outlives a
  sign-out, and a visitor changes it with the switch at the top right
  (`ToneSwitch`: the front page, sign in, sign up). A new account starts from
  a tone picked there (`frog.look.picked`), never from what the account before
  it left. Words over a picture take
  the theme's own colour, so a light theme's shade is heavier than a dark
  one's: dark words need more behind them (`.hero-text::before` on a
  title's page, under `:root[data-tone='light']`). Look at a new picture's words on Glass Light.
- **The library filter matches `title.search_name`**, the name and original
  name with case and accents folded out (`text::fold`), against the typed
  term folded the same way. SQL cannot fold accents, so `upsert_title`
  writes it and `db::fill_search_names` fills any row without one at
  startup. Anything that inserts titles another way gets one on the next
  start, and until then matches by its plain lower-cased name.
- **A page that cannot load never shows the server's message.**
  `lib/failure.ts` picks the words from the status (404 and 400 are the
  page's own "isn't on TMDB" line; 502, 503 and offline have their own), and
  the server keeps the detail in its log. Unknown addresses land on
  `routes/+error.svelte`.
- **Up next** (`store::next_episode`, shared by Home and the title page) is
  the first unwatched episode after where you are: the latest dated watch,
  or the furthest undated one when that lies later in the show. Only once
  nothing after it is left does it go back to the first gap. On the
  611-title Netflix library this moved 17 of 204 shows in progress, each to
  the episode after the furthest watched, and changed nothing else.
- **Last watched counts dated watches only.** An undated watch holds the day
  it was recorded, so counting it made a show read "today" after an import.
  A title with only undated watches has no last-watched day; Home's Continue
  watching then falls back on `updated_at`.
- **Edit mode** (`backend/src/bulk.rs`, `POST /api/library/bulk`) is one request
  per action. Remove, status and favourite answer with the entries as they were
  (`store::EntryRecord`); undo sends those back, and `restore_entries` writes
  them into the signed-in account whatever they say. A title page's remove goes
  the same way. Marking a show here is `bulk::tick_aired`, the same code as Mark
  all watched.
- **Adding a title** (`frontend/src/lib/add.ts`) is one place for every +:
  Search's, a title page's Add to library, and the menu's. The + asks for a
  status in the shared context menu (`chooseStatus`, which `showFrom` opens
  under a button, on a phone as well) with the likely choice focused, unless
  Settings → Watching's `addStatus` names one. Completed asks when, as
  moving a title there does. It sends bulk `add` (`bulk::add`), which never
  touches a title already in the library and answers the ids it added, so
  Undo is a bulk `remove` of exactly those. The same action takes TMDB refs
  (`bulk::resolve_refs`, at most `MAX_ADD` per request), which is how a
  studio's titles go in: Select on its page (`PickBar.svelte`, `addMany`, a
  hundred to a request). Saved settings from before carry `defaultStatus`
  over only when it was not the Watchlist (`current()` in
  `lib/settings.svelte.ts`).
- **Activity tells a manga in the order it was read** (`activity::steps`):
  a day of one manga or comic is up to four cards, the chapters up to a
  volume's end, the volumes finished, the chapters after them, and the
  whole completed. A volume alone hid whatever was read after it.
- **An Activity row** (`ActivityCard.svelte`, `lib/activity.ts`) is words on
  the page's own panel with the cover at its end; Home's is a small thin
  card per thing done (the owner's ask, 2026-12-31): the cover at its left,
  what was done, then who and when, the six newest. A day that
  holds a season's last listed episode, not a rewatch, says "completed
  season N of …" (`Summary.finished_season`), unless TMDB says a later
  episode of that season is still to air (`next_air_season`,
  `next_air_episode`): TMDB often lists only what has aired, and a weekly
  show's newest episode read as its season's end every week; the show's own
  last episode still says finished.
- **Your people** (`backend/src/activity.rs`, `/api/home/activity`) is its own
  request, so nobody who switched the row off reads other accounts. Fourteen
  days, three titles a person with the rest as a number on their last card,
  twelve cards in all. It reads the whole fortnight, so that number is exact. A show is Finished only when it stands completed and its
  last regular episode is in the run. `backend/tests/scoping.rs` also holds that
  `activity.rs` and `taste.rs` name no notes and go through `store::shown_to`.
- **Taste match** (`backend/src/taste.rs`) is `100 - 2 × the average difference`,
  from 5 shared titles up. The doubling is on purpose: people rate near the top,
  so the plain average reads high for anybody. A show rated by season counts at
  the average of its seasons.
- **Someone else's library** is `LibraryBrowser` with `owner`, reading 60 titles
  at a time from `/api/profiles/{name}/library`. Its items are
  `store::SharedItem`, which has no notes field: do not hand that route
  `LibraryItem`.
- **Who sees a profile is one rule** (`profiles::SEES`, Settings → Account
  → Privacy): `profile_visibility` public, members (signed in), followers
  (whoever the owner accepted), following (accounts the owner follows) or
  private. With followers, Follow only asks (`follow_request`,
  `follows::ask`) and the owner answers on the Notifications page; everyone
  who followed before stays. Until then `profiles::locked` gives a signed-in
  member a name and a picture and nothing else (a visitor nothing at all),
  and such an account is found by searching its name, never listed. Private stays invisible: those people were promised
  nobody finds them. `visible`, finding people,
  `store::shown_to` and Recommend all read that fragment, and
  `tests/scoping.rs` holds them to it. `profile_public` is written as
  "visibility is public", so the previous image, which reads only that,
  hides anything less than public; the API's `public` still sets public or
  private. `profile_hides` keeps library, ratings or stats from everyone
  but the owner (`Privacy::keeps`): a hidden library takes the Library,
  Ratings, Bookshelf and Compare tabs and the profile's rows of titles, hidden
  ratings every score and the taste match, hidden stats the figures and
  genres. Profiles are never indexed (`seo::OPEN` has no `/people/`). A
  profile is edited on itself, `/people/{name}?edit` (`ProfileSettings`
  inside `ProfileShell`).
- **What an account holds back** (`privacy.rs`). A title marked private
  (`library_entry.private`, the … menu's Keep private) is left out of
  Activity, the profile's lists, the library others page through
  (`LibraryFilter.shared`), the taste match, Compare and "watched with"
  (`together::after` tells nobody); its owner sees it everywhere.
  `activity_shares` (films, shows, reading) narrows what others see in
  Activity, read in `activity::watches` with the viewer. A block is either
  way and sits inside `profiles::SEES`, so every reader of who-sees-whom
  follows it, and it ends both follows; unblocking finds the account by
  name alone (`privacy::account_id`). A mute only takes someone out of the
  muter's Activity and Home. A report notifies every administrator (kind
  `report`) and lists in Administration → Reports.
- **Search leaves things out** (`sift.rs`, `sift::keep` on one result and
  the words typed, tested without a provider): anything with no picture,
  pornography by its words, and for a title hardly anyone has rated,
  uploads, home videos and risqué words; a book that answers the words
  only loosely. A person or studio with no titles is left out the same way,
  and a person's page drops credits with no picture or votes when they have
  any other (`known` in `routes/titles.rs`). A title in the library always
  comes through, from Frog's own catalogue.
  **Adult titles go everywhere a list is built** (`sift::adult`, also in
  `SearchItem::from_value`, `models::related`, person credits and Frog's
  own catalogue merged into search, `known_titles`): TMDB's `adult` flag,
  explicit words and phrases, Japanese adult-video words matched as text
  (`PORN_CJK`; `text::fold` strips kana marks, so they are not folded),
  and risqué words on a title under 20 votes. They had come in through
  people's credits, which carry the flag and were not read. A title in the
  viewer's own library is the one exception. A person with no picture,
  in a cast, search, Stats or on their page, is their initials over a
  blurred crop of a picture, cropped by name so no two match
  (`Monogram.svelte`): the title's backdrop in a cast, else their
  best-known title's poster (`stand_in`). A studio with no logo borrows
  that poster whole (`StandIn.svelte`, with the word Studio).
- **The top bar folds** (`+layout.svelte`, `measure`): links that do not fit
  go behind More, measured from the bar's own width, so no name is cut off
  at any window size.
- **Where you are is one capsule that travels** (`+layout.svelte`, `place`,
  `.glider`; `.tab-glider` on a phone). It is a single element measured
  from the current link and moved, because a background on each link can
  only appear and disappear, and a `view-transition-name` on the link moved
  its name with it and read as a hop. Two things make it smooth. The bar and
  the tabs are named for the page transition (`frog-bar`, `frog-tabs` in
  `app.css`) with only their new, live picture drawn, so they no longer fade
  and rise with every page; a named element's picture has nothing behind it,
  so the frost is put back on its `::view-transition-group`. And the capsule
  waits for `transition.ready` (`held`): the browser holds the screen still
  from the click until the new page can draw, and a capsule that left at the
  click appeared halfway across. Only the phone's tab bar carries the name
  (`nav.tabs[aria-label='Sections']`): Settings and a profile have a
  `nav.tabs` of their own, and a name on two elements cancels the transition.
- **The logo blinks** (`Logo.svelte`). The mascot is an `<img>`, so each lid
  is a skin-coloured disc drawn over an eye, placed from the drawing's 64
  grid, which every mascot shares (`scripts/mascots.mjs`). Only mascots with
  open eyes have them (`LIDS`); a new one with open eyes needs its line
  there, and never under reduced motion.
- **A filled button deepens its accent** (`--accent-deepen`, `.btn.primary`
  and `.chip.on` in `app.css`). It is for an accent bright enough to
  read as text on a dark page and too bright for white words. Every theme has
  dark ink on its accent now, or a dark accent, and sets 0%; so does anything
  that brings an accent with its own ink (a profile's colour, a poster's).
  `tests/profile-colours.test.mjs` holds every theme's label to 4.5.
- **AniList's covers are fitted and heavy PNGs kept as JPEGs**
  (`images::fit`, `images::slim`). AniList sends some covers as PNGs of 400
  to 600 kB, and has no size between 230 and 460 across, where its 460 is
  130 to 150 kB: the visitor's front page was 9.4 MB of pictures. A cover
  asked for at `w154`, `w185`, `w300` or `w342` is made that wide and kept
  under its own key (`anilist/…@342`, about a fifth of the weight); the
  cover as AniList sends it is not kept for that. A card offers its poster
  at `w185` and `w342` (`Poster.svelte`, `srcset` with its `sizes` written
  out), and the browser takes the one its width and screen need: a phone's
  card is 104 across. Never `sizes="auto"`: Safari takes it on a lazy
  picture as a failed one and fires `error` before asking for anything,
  so on iPhones every card under the first row drew its name instead of
  its cover (2.3.0). A card's first `error` now only drops the `srcset`
  and asks again by `src`. Hardcover keeps a cover in one size, as it was
  uploaded (up to 865 kB in the dev cache), so its covers are fitted the
  same way, at every size up to `w780` (`images::fitted`, key
  `hardcover/…@342`). Any other PNG over `HEAVY_PNG` with nothing
  see-through in it becomes a JPEG when it is fetched, and one kept from
  before the first time it is asked for again (`LOOKED_AT` keeps that to
  once per run). Logos keep their transparency and are left alone. The work
  runs in `spawn_blocking`, once per picture.
- **A book search keeps what answers the words** (`sift::books_named`).
  Open Library answers a name with anything holding one of its words, best
  known first: "project hail mary" brought Othello, King Lear and study
  guides after the book. A book stays when every word typed is in its name
  or its authors', small words aside, and when it is on the bookshelf; when
  nothing answers (a misspelt name) Open Library's own list stands. A cover
  comes from the English edition unless that is a large print, audio, boxed
  or annotated one (`openlibrary::special_edition`), then from the work.
  Open Library's covers are readers' scans, so some stay worn or stickered;
  a keyless source with publishers' covers was looked for and not found
  (Google Books refuses keyless calls from a server).
- **A book search answers from Frog's own index** (`openlibrary/index.rs`,
  tables `book_index` and `book_index_list`). Open Library takes one to six
  seconds for a name and allows one call a second, so books used to land
  long after films and shows. Every work an answer holds is kept (its
  search document, the words it is found by, its readers), and a job reads
  the best read books ahead, a page of a hundred a minute: the best read of
  the last two years (12 pages, again every 7 days) and every English work
  with fifty logs or more (20,484 on 2026-12-12, again every 45 days; a
  hundred logs was 8,500, and twenty would be 61,969, more than the index
  holds). The second
  list is asked with `readinglog_count:[50 TO *]` on purpose: sorted over
  all 23 million English works with editions, Open Library gives up with a
  503 after ten seconds. It is the list `known`; `read` was the same with a
  floor of a hundred, and its row in `book_index_list` is read by nothing. An empty page ends a list only when it lies past
  the list's last work (`past_the_end`); Open Library also answers a search
  it gave up on with nothing, which once closed a list at page one. The
  index holds what a search would list (English, with a cover, kept by the
  literature rules) and at most 60,000 works, the least read going first.
  The route (`routes/browse.rs`) answers a name from the index in
  milliseconds, with `kept=1` only from the index, and asks Open Library
  behind it; what that adds is placed when it comes and is in the index
  from then on. The page asks `kept=1` on every key and the whole question
  once typing pauses. Open Library is asked in any language with 40
  results (asking for English left out every record that lists no
  language, which newer books often do), a name is tried again without its
  leading article, and an account's newest search takes the queued turn of
  its older ones (`NEWEST`). Measured on 101 names, debug build,
  2026-12-12: before, 89 found first, 12 missing, median 1.5 s, slowest
  7.6 s; after, 97 first and 3 missing, and once the index holds them a
  median of 0.07 s, slowest 0.2 s. A name nobody asked before and the
  read-ahead has not met still takes Open Library's own time, about
  1.5 to 3 s. The three still missing are filed under another name at
  Open Library (Septology as "Other Name").
- **A book search lists literature** (`literature.rs`, its rules and the
  reason for each in the module's own docs; `tests/literature.rs` runs them
  on twelve searches recorded from Open Library on 2026-12-11, in
  `tests/fixtures/books`). `judge` reads a plain `Book` (names, authors,
  subjects, publishers, form, readers, editions), so the rules do not
  depend on who lists the books; `openlibrary::as_book` fills it and
  `as_item` writes the verdict on the item (`SearchItem.left_out`, never
  sent). The route acts on it after `listed`, because only then is it known
  what is on the bookshelf, and that always stays. Of 276 recorded results
  126 go: 28 test preparation, 24 activity books, 21 print-on-demand
  filler, 18 textbooks, 17 unread second records, 16 companions, 2 that
  are films. Two things were learnt the hard way. Open Library gathers a
  work's subjects from all its editions, so Hamlet is filed under Study
  guides and Pride and Prejudice under Textbooks: a subject rule never
  applies to a work also filed as fiction, drama or poetry. And a house is
  matched by its whole name: "rea" as a substring was also Andrea and
  Greaves. `literature::screen` runs before `sift::books_named`, so a
  summary carrying the book's name is not what decides which names answer.
  A book's name is the work's unless the English edition's says more of it
  (`openlibrary::says_more`): Open Library files Batman: Year One as the
  work "Batman", which is why its name found a DVD before. A book that
  shares a manga's name goes to Manga (`quality::books_without_manga`)
  unless it is more than five years older than that manga: AniList lists a
  2008 manga of The Great Gatsby, and the novel was missing from its own
  search; and it gives way only to a manga the Manga list itself shows
  (`routes::search::listed` first), so a little-read namesake hides
  nothing. Three more things go once the whole list is known
  (`without_sets_of_listed`, since they are read against the other names
  in it): a listed book's name plus a set word by the same author
  (Mistborn Trilogy, The Twilight Saga; also under a translated name when
  the book is read twenty times as much), two listed books in one name
  (Dune Messiah & Children of Dune), and a listed book's name plus what a
  tie-in adds, whoever wrote it (Official Movie Guide, Adventure Game,
  Cookbook), also where the tie-in's word stands in the article's place
  (The Unofficial Hunger Games Cookbook). A one-word name counts for a tie-in only when it is read
  twenty times as much, because "Home" is in The Home Cookbook. The New
  York Trilogy and The Complete Sherlock Holmes stay: nothing beside them
  says they are sets. A count written out is read too (Books One to
  Four). Two more shapes go there: a much-read listed book's name plus a
  part word by its own author (The Way of Kings, Part One), and a row of
  three names split by commas that starts with a listed one (Ugly Love,
  Maybe Someday, and Maybe Not). What Open Library's readers log by
  mistake goes too, found on 2026-12-12 by asking for fifty much-read
  books: a record named for its binding ("Paperback - the Silent Patient",
  by someone else, 188 logs, an Instagram screenshot for a cover), a
  listed book's name plus copy words under another author when the real
  one is read twenty times as much (a copy under the bare name, such as
  Atomic Habits by Phil Graham, still stands: ROADMAP), a name that starts with a stray colon, a name with lines pasted under it (the
  first line is kept, `openlibrary::tidy`), and journals, workbooks,
  summaries and screenplays of a listed book (`AROUND`). Two records of
  one book whose author's last name is a letter apart are one work
  (Paula Hawkins, Paula Hawkings; `same_author`, names of five letters
  and up). Two rules were too eager and were narrowed: a work with a
  CD-ROM among its editions was read as not a book, which hid 1984 (now
  only when no edition is a book, `BOOK_FORMS`), and a book sharing a
  manga's name left for Manga even when it is much read itself, which hid
  R. F. Kuang's Babel (a book with a hundred logs and no series stays,
  `quality::READ_AS_A_BOOK`). 1984 was hidden a second way: its English
  edition is "Nineteen Eighty-Four", which read as a translated work's
  English name, and a book answers only to the name shown. A name that
  is a number is kept (`openlibrary::renamed`). Still listed, on
  purpose: a real book by someone else under the same name, lower down. A translated work takes its English edition's name, tidied
  (`openlibrary::tidy`). A cover shaped like a screenshot or two open
  pages is refused (`images::cover_shaped`, width to height outside 0.5
  to 1.6) and the card draws the name. In the ranking a book's name is
  measured without its article and before its subtitle, and a book named
  exactly as typed but read twenty times less than the best answer (any
  book holding the words) ranks
  as a name that only starts with the words (`ranking::humble_namesakes`):
  "harry potter" listed a film tie-in called Harry Potter over the
  novels. A book's page adds its publisher, editions and ISBN to
  Information and links to Open Library and to Google Books by ISBN
  (`tmdb/facts.rs`); the link asks Google nothing and needs no key. Google
  Books as the catalogue was looked at for 2.0 and left: its terms forbid
  reordering, filtering and keeping its results, which is what search here
  does, and it answers a server without a key with 429.
- **A book search knows series, typos and namesakes** (`openlibrary/series.rs`,
  `index::spelled`, `literature::without_namesakes`; recorded searches of
  2026-12-16 in `tests/literature.rs`). A series' name lists its books in
  their order under the book that carries the name ("the lord of the
  rings": the whole, then The Fellowship of the Ring, The Two Towers, The
  Return of the King), each a tier below its own name
  (`ranking::series_closeness`), the series' places handed out among the ranks its
  members already earned (`series_in_order`). Open Library's `series_name`
  and `series_position` come first and are never written over; it has
  them for the big series (Harry Potter, The Hunger Games, Dune) and not
  for Mistborn, Stormlight or The Wheel of Time. For the rest, the books a
  search lists without one (eight at most, once each every 60 days,
  `book_series_seen`) are asked of Wikidata behind the answer: P179 and its
  P1545 place, series of 2 to 60 books only, so a publisher's line is never
  one; its books missing from the index are fetched by key and kept, and
  the worker asks about the index's best read books ahead, forty a minute.
  The series' words go in the index's `names`, so its name finds every
  book. A misspelt name is put right only when no book answers the words
  as typed: each word that is not a word the index knows (the last may be
  a beginning) takes the nearest one, one edit for four to six letters and
  two from seven, a doubled letter counting half, the best read word first,
  so "the hobit" is The Hobbit and not habit; three letters or fewer and
  anything with a digit stay. The words are read once every six hours
  (`AppState.book_words`), so a book kept since answers a typo only after
  that; the answer says `spelled` and the Books tab says what it searched
  for. A book of the same name as a much better read one (twenty times)
  goes when it is by someone else and its record says it is about another
  work: a criticism, study-guide, film-adaptation or handbook subject, a
  subject that names a work in brackets, or a self-publishing house
  (`literature::around`). Henry Rivers' The Kite Runner says none of that
  and stays (ROADMAP).
- **A title's Information comes from what the page already asked for**
  (`tmdb/facts.rs`, `lib/title-facts.ts`). TMDB's detail carried the
  original name, language, countries, networks, budget, revenue and
  homepage all along, and AniList's its format, source and season; none
  were shown. `facts` and `links` are pure and cost no call; a line shows
  only when there is something to say, and the block only when a line does.
  Networks stop at three (TMDB lists every local station that carried an
  anime: Jujutsu Kaisen has 28) and countries at three. Links are built
  from the ids Frog keeps, never taken from a provider, except the
  homepage, which TMDB's contributors type in and which is dropped unless
  it is a plain http(s) address. Next episode is for anyone, not only
  whoever tracks the show: `catalog::coming` reads the title's `next_air_*`
  and prefers the listed episode's own day and moment, which `airtime`
  keeps right, so the hard rule about whose day counts holds here too; a
  day already behind us is not shown. Crew has an order of its own
  (`models::CREDITED`), because TMDB lists crew by department and a
  composer could stand before the director.
- **A title's hero is few buttons and plain words** (`routes/t/[id]`,
  `KeepersLine.svelte`, `EpisodeBoard.svelte`). The shelf and the note are
  icons at every size (on a phone they are in the "…" menu), and who keeps
  a title here is a line of words, never capsules: nothing there can be
  pressed. The facts under the name carry their dot in their own left
  margin, which the line's edge clips (`.meta-flow`), so a wrapped line
  never starts or ends with one. Under 760 px the picture's shade comes up
  from the bottom, since the words run its whole width there, and the small
  words over a picture keep a text shadow. A show's season progress rows
  stand in only where the episode ratings grid is not drawn; the grid
  already says what is watched. Under 360 px the top bar shows the mascot
  without the name.
- **A title's page keeps its shape while it loads** (`routes/t/[id]`). The
  waiting page is as tall as the screen (`.waiting`), or the footer stood in
  view and was pushed away when the title came; and the logo's heading is as
  tall as a logo may be (`.logo-heading`, 186 px, 78 on a phone) before the
  picture arrives. Together they were a layout shift of 0.39 on a desktop.
  A label that sits over visible words holds those words, outside brackets
  (`Select`'s "Status: Watching", the search button's shortcut): Lighthouse's
  checker drops anything in brackets before comparing.
- **Lighthouse on this machine needs Kaspersky's scripts blocked.** The
  owner's antivirus writes its own script and stylesheet into every page
  served over plain HTTP, which Lighthouse then counts against the site
  (render-blocking, not HTTPS, unminified). Run it with
  `--blocked-url-patterns="*kaspersky-labs.com*"`. Locally `is-crawlable`
  also fails (no `APP_URL` means noindex) and everything goes over
  HTTP/1.1, which production does not.
- **The first page asks for little** (`vite.config.ts`,
  `scripts/inline-css.mjs`, `routes::page`). Three things, measured with
  Lighthouse's phone profile on 2026-12-12, when Home asked for 54 scripts
  and 19 stylesheets and eight stylesheets held back the first paint.
  Scripts are grouped (`codeSplitting.groups`): everything from packages
  in one file, what six or more pages share in another, 73 chunks down to
  36; SvelteKit's own runtime is left out of the group, or the build stops
  with "Could not find the client runtime chunk". A group takes only the
  files it names (`includeDependenciesRecursively: false`): taking what
  they import as well put SvelteKit's `$app/env` in the shared file, which
  the page loads before it hands over its payload, so the app's version
  read as undefined, the check for a newer version always said yes, and a
  page answered with 404 reloaded itself for ever. The Playwright test
  "an unknown address says so and leads home" is what caught it. The build then writes
  the first page's stylesheets into `index.html` (`npm run build` runs
  `inline-css.mjs` after Vite): SvelteKit's `inlineStyleThreshold` only
  reaches pages it renders on a server, and this app's one page is the
  fallback. Each `<link>` stays, switched off (`disabled` and a `media`
  that never matches), because Vite looks for it by address before
  loading a stylesheet; a font the styles name beside themselves is
  renamed from the root, and the script refuses any other relative
  address. That makes the page 110 kB (21 kB compressed) and it is asked
  for on every visit, so it carries an `ETag` and a browser that still has
  it gets a 304 with no body. A title's backdrop offers 780 wide beside
  1280, and the first six cards of a search ask for their picture at once
  (`Poster`'s `first`): a lazy picture is not asked for until layout.
  Lighthouse's phone profile on this laptop, three runs: landing 55, 66
  and 67, Home 56, 38 and 48, a title 58, 50 and 46, search 52, 54 and 53
  (before, one run: 47, 47, 36, 39); desktop Home 80 and 79, a title 87
  and 78. No stylesheet holds back the first paint any more, and Home asks
  for 26 scripts. The spread between runs is as large as the gain, for the
  reasons below.
- **A page draws before its scripts, and only what is near the screen**
  (`scripts/inline-css.mjs`, `seo.rs`, `lib/pace.ts`, `Later.svelte`,
  `Rail.svelte`). A second round on 2026-12-12, after reading how
  Lighthouse's phone profile reaches its numbers: it replays the load on a
  slow line and counts every request of high priority that ended before
  the first paint as holding that paint back, and every task after it as
  blocking. Six things came of it. (1) The build marks the script preloads
  `fetchpriority="low"` (`lowered`), and the page's preloaded API calls
  are low as well: they still load beside the page, but the first paint is
  not counted as waiting for 20 scripts. (2) The app starts after the
  first frame (`paintFirst`): with its scripts already there it used to
  start before anything was drawn. The page allows its one inline script
  by hash (`csp` in vite.config.ts), so the build writes the hash again;
  with the old hash the page stays on its mark, which is what the first
  try did. (3) The server names the page's first API call in its head
  (`seo::first_asks`: `/api/front` for a visitor's front page, `/api/home`
  with a session cookie, `/api/t/{id}` on a title), so the answer is
  there when the scripts are, as `/api/auth/status` already was; the page
  answers `Vary: Cookie` for it. Only what a page always reads is named:
  an unused preload is a wasted request and a console warning. (4) A
  visitor's front page arrives with its heading in it (`front_heading`,
  `#splash.front` in app.html, `.front-title` in app.css), under the mark,
  where the hero puts both, and `Landing.svelte` moves that very element
  into the hero. The page's largest words are then drawn with the first
  paint instead of after every script. Two things had to hold for the
  browser to count it once: the heading is set in the text face under a
  name of its own with `font-display: block` (`withFrontFace`), because
  drawn first in a stand-in face it was smaller and the app's heading
  counted as a new, larger one; and on that page the app waits for the
  browser's word that the heading is on screen. (5) On a first load the
  parts under a page's top are drawn in turns, one per task (`Later`),
  and a part far down (it holds its `room`, or a skeleton row) only when
  it comes within 600 px of the screen or someone touches the page: a
  visitor's phone draws no row of posters until they scroll, where it
  drew ten. A reload, a step back, a link to `#a-place` and every page
  opened from inside the app draw whole, as before: those return to a
  scroll position. (6) A row is `content-visibility: auto`, so one that is
  drawn but off screen is not laid out, and it measures itself for its
  arrows only when it comes near (`IntersectionObserver`): asking a
  skipped row for its width lays it out after all. The row is as wide as
  the screen with the gutter as its own padding, because a skipped row
  clips to its box and the track bleeds to the edge. The zip reader
  (fflate) stays out of the shared libraries file: every page carried it
  for the import page's sake. Lighthouse's phone profile after it, same
  laptop, one run: landing 69, Home 55, a title 52, search 56 (the round
  before: 67, 48, 46, 53); desktop Home 81, a title 93 (79, 78). Per
  metric on the front page: first paint 2.7 s to 1.8, largest paint 4.5 s
  to 3.3, and the main thread's own work on opening it from about 600 ms
  to 320 (a trace in Edge, not Lighthouse).
- **A title's page arrives with its backdrop** (`seo::title_backdrop`,
  `seo::first_pictures`, `lib/held.ts`, `#splash.title` in `app.html`).
  The server writes the backdrop into the waiting mark, with the very
  `srcset` and `sizes` the hero uses, cut and placed as the hero draws it,
  and names it and the logo in the head at high priority. The hero's own
  backdrop is drawn over it without its entrance (`.backdrop.held`), and
  the mark goes once that copy is decoded (`takeOver`); a page that draws
  no backdrop lets it go at once, and the layout after 8 s in any case.
  Chrome counts an image that fades in from opacity 0 as painted only when
  its animation ends, and one that fades in under a `mask-image` never:
  the hero's backdrop never counted, so the logo, fading in once every
  script had run, was the page's largest paint. On Lighthouse's phone
  profile (2026-12-16, a seeded film, three runs) the largest paint went
  from 5.1 s to 2.7 to 3.2 s and the score from 77–79 to 91–96. With a
  backdrop, the prerendered poster is inside `<noscript>`: the hero shows
  none, and a lazy picture in the clipped `#prerender` is fetched anyway.
  Only `/t/{id}` gets either, never `/t/{id}/order`.
- **What Lighthouse on this laptop cannot say.** Three things here are
  the machine's and not the site's, found on 2026-12-12. Kaspersky
  unpacks every page served over plain HTTP to write its script in, so
  Lighthouse sees the page as 118 kB where a browser without it gets
  24 kB compressed (`uses-text-compression` fails for it): on the slow
  line it replays, that is half a second on the first and the largest
  paint. Everything goes over HTTP/1.1. And a fresh browser's first
  frames wait on its graphics process: a task of about a second as the
  phone profile counts it, with no script of the site's in it
  ("Unattributable"), which was most of the front page's blocking time
  (940 ms) once the first paint came early enough for it to count. An
  earlier note here said the phone score was "mostly the test browser
  starting"; that was right for the blocking time only. The first and
  largest paint were lost in the site's own load chain, and the round
  above is what that gave. A plain page scores 100 on the same machine,
  and the same page scores 58 to 78 from run to run, so compare several
  runs, and check the live site with PageSpeed Insights.
- **Glass blurs less on touch screens** (`app.css`, `--frost` under
  `pointer: coarse`): ten pixels, because a big blur re-drawn on every
  scroll frame is what made a low-end tablet stutter.
  Transparency (Settings → Appearance) clears the top bar only up to 40
  of its 100 (`BAR_CLEAR_MOST` in `lib/settings.svelte.ts`): at 100 its
  white links vanished over a bright backdrop.
- **Keyed lists throw in production.** A repeated key in a Svelte `{#each}` takes
  the whole page down, not just a warning. Anything a provider or a saved setting
  feeds goes through `uniqueBy`, and `models` narrows TMDB's lists as well.
- **Episodes are always listed for a tracked show.** An import ensures them even
  with nothing to tick, a title page does behind the page, and the worker fills
  any left (`fill_missing_episodes`, 25 a tick). Without them a show has no next
  episode, and its total is only TMDB's count.
- **Lists of titles are built from one reading** (`store::ItemFacts`): six
  queries for the whole account, or for the titles a short list shows
  (`load_for`), then `item` per title. One of them is who
  each title was watched with (`watch_with` and `watching_with`), which only
  the owner's `LibraryItem` carries; `SharedItem` leaves it out. Library and shelves go
  through `build_items`; Home loads it once and shares it across its rows. On
  the 611-title library a 399-title shelf went from about 640 ms to 96 ms and
  Home from 145 ms to 86 ms, field for field the same JSON. A six-title shelf
  went from 13 ms to 38 ms, accepted to keep one code path. `build_item` stays
  for the pages about one title. Its totals also cover shelf titles, because a
  title can stay on a hand-picked shelf after leaving the library.
- **Very long shows were measured and left alone** (2026-10-30). Seasons
  already draw only when opened: One Piece (1,180 episodes) shows 25. Its extra
  elements are the episode heatmap, one per episode, 1,262 of 2,387. Drawing
  that only near the screen halves the elements but moved no time past the
  noise: at 4× CPU the main thread blocked 1,838 ms before and 1,453 ms after,
  while Breaking Bad, which it does not touch, went 914 ms to 569 ms. Desktop
  showed nothing. Removing the heatmap outright reached only 1,250 ms, and
  deferring just moves the work to the middle of a scroll, so it was not
  shipped. Compare against an untouched show before trusting any number here.
- **Removing a title takes its watches** (`store::remove_entries`): the
  entry, every watch and every episode's notes go together, and Undo puts
  them back from `EntryRecord`. Decided for 1.9.1 so the library, the diary
  and Stats never disagree about what was watched. Watches with no entry
  left from older versions (246 on the live instance) stay in the diary and
  out of every total: **Stats count only titles in the library.**
- **Stats credits** live in `title_person`, filled by `store::ensure_title`
  and backfilled by the worker, 25 titles every 2 minutes.
- **Pictures are made ready in the browser** (`lib/picture.ts`): avatars at 512
  pixels, banners at 1800 on the long side. JPEG stays JPEG and anything else
  becomes WebP, so transparency lasts; a browser with no WebP writer hands back
  PNG. Anything that moves goes up untouched, because a canvas would keep only
  the first frame: GIFs by their type, APNG and animated WebP by reading their
  bytes (`isAnimated`). The server only checks size and first bytes.
- **Characters are grapheme clusters** (`auth::characters`, `lib/names.ts`), so a
  flag or a family emoji is one. The browser's `maxlength` counts UTF-16 units,
  so `nameLimit` moves it with what is typed. A name past 256 code points is
  refused even under 20 characters, because sign-in would refuse it afterwards.
- **A name is checked and written under `state.names`.** The column is only
  unique as typed, and a case-insensitive index could fail on a database that
  already holds such a pair. One process makes one lock enough.
- **Sign-in's limit is not a username limit.** `USERNAME_MAX` (20) is for a name
  being chosen. Sign-in only refuses names past `SIGN_IN_NAME_MAX` (256), so an
  account older than the limit always gets in. Raise that one if an instance
  ever has a longer name.
- **Reading is `chapter_read`**, one row per chapter on the day it was read,
  owned by the library entry (it leaves with it, and undo and backups carry
  it). How far someone is stays `library_entry.progress`; only reads with a
  day are rows, so a first AniList sync adds none. The diary and Activity
  union it with `watch_event`; Stats reads it in its own Manga half
  (`routes/stats.rs::manga`), and films-and-shows figures never see it.
- **The trailer behind a title** (Settings → Watching → Play trailers) needs
  three things, each learned the hard way: a referrer
  (`referrerpolicy="strict-origin-when-cross-origin"`), or YouTube refuses
  most trailers; no `playlist` loop, which brings next and previous buttons
  (Frog loops by `seekTo` on state 0 instead); and a player that is never
  hidden, because a browser pauses a muted video nobody can see and YouTube
  flashes its button on resuming. So it plays under the title's picture,
  which loads 0.8 s after the page (`AMBIENT_AFTER`) and starts 12 s in, past
  the studio logos (`AMBIENT_FROM`). It lifts only once the player's own
  clock has run six seconds (`AMBIENT_SETTLE`) past that point while playing:
  YouTube's newer player draws a pause button in the middle and the title
  along the top for the first few seconds of playing, controls off or not,
  and again after every seek, jumps ahead included (`AMBIENT_JUMP`). Before
  that, YouTube says "playing" before it draws a frame, while it still seeks to the
  start with its button up, and says it too when autoplay is then refused, so
  a timer from that state showed the button. `verify-trailer` checks it
  frame by frame. The picture thins out towards its foot, so the trailer
  has a cover of its own in the page's colour (`.ambient::after`), or it
  showed through there, playing, while the picture was still up; seen again
  on 2026-12-29: YouTube's pause button still stood 2.7 s into playing and
  was gone at 4.5 s. The picture fades only as it lifts: when the
  player buffers, ends or the tab is hidden it is back at once, since a fade
  back let YouTube's play button show through. It loops 3 s before the end
  (`AMBIENT_LOOP`, from the player's `infoDelivery` times), so the end
  screen and its replay button never come.
- **Hardcover is the book source** (`hardcover.rs`), only
  with `HARDCOVER_TOKEN` set. A book search asks Hardcover first (its search
  forgives typos and knows series and other titles) and falls to the Open
  Library path below when Hardcover lists nothing, fails or takes longer
  than `BOOKS_WAIT`. While someone types (`kept=1`) only what Hardcover
  already answered is shown: a name it was not asked yet answers
  `pending` with no books, where Open Library's kept books used to stand
  in and were swapped for Hardcover's a moment later. With Hardcover on,
  Frog's own book index is not read ahead (`jobs::read_books_ahead`,
  `read_series_ahead`), and the migration of 2026-12-19 emptied it
  (`book_index`, `book_index_list`, `book_series`, `book_series_seen` and
  the kept Open Library searches; nothing anyone keeps). It fills again
  only from searches that fall to Open Library. A name that is a series'
  (`hardcover::series_asked`: a featured series of two books or more whose
  name starts with the words) lists that series' books in order
  (`hardcover::series`, the `SERIES` query, kept a week as
  `hardcover:series:`, 1.2 s at most), one much-read real book per place;
  search's own card for a book stays and learns its place. Then
  `ranking::without_little_read` takes out a book read by fewer than a
  five-hundredth of the best read answer (and by under 50): "hunger
  games" listed a songbook and a Danish companion with 2 to 5 readers
  over Mockingjay. A book on the bookshelf, and one whose whole name is
  what was typed, always stay. A book opened from it is primary `hardcover` (its book
  id), with its ISBNs as aliases and, behind the call, its Open Library work
  found by ISBN (for the film links). A Hardcover book whose ISBN Frog
  already keeps is that title: books kept before stay Open Library's.
  Answers are kept a week in the shared cache (`hardcover:`). Its rules for
  a public site: only totals named as Hardcover's (score, readers), never
  reviews, lists or libraries; covers are uploaded by its users, so About
  says where to ask for a takedown.
  **If books from Hardcover ever stop or look wrong, suspect Hardcover
  first:** its API is in beta, may change without notice and may reset
  keys. The log says "Hardcover refused the key" (a new key fixes it) or
  "Hardcover refused a query" (a field was renamed: compare `BOOK` and
  `SEARCH` in `hardcover.rs` with docs.hardcover.app). Search still works
  meanwhile, from Open Library.
  **A book that is missing on the live site: check the key is on the
  server first.** On 2026-12-17 production answered every book from Open
  Library (no `hardcover_id` on any result of `/api/search/books`), and
  This Immortal Heart, out in 2026, could not be found: Open Library keeps
  it with no cover, and a book search lists only works with one. The key
  goes in `/opt/frog/production/.env`.
- **Books** (`openlibrary/`, `adaptations.rs`, `bookshelf.rs`,
  `LibraryBrowser` with `books`). Open Library's works, English only: a work
  counts when it has an English edition, or lists no language and has a
  Latin name. Nobody needs a key or an account anywhere: the server asks
  Open Library and Wikidata itself, one call a second (three for Open
  Library with `FROG_CONTACT`, which only goes in the User-Agent). A book is
  kind `book`; its authors are `created_by` people with ids
  `-(1_000_000_000_000 + n)` (`openlibrary::author_id`), which no TMDB
  person can have, and are shown as names only. Books and manga never reach
  the Library, its counts or any film-and-show figure: the Library is
  `store::Shelf::Watch` and the Bookshelf `Shelf::Read` (`shelf=read`),
  manga and books together. They are one menu item, Library, whose heading
  carries a Watch | Read | Shelves switch (`LibrarySwitch.svelte`, on all
  three pages); Read shows once there is something to read, unless Settings
  → Watching hides it, which also hides it on the profile. What is
  read is drawn as a book everywhere (the owner's rule, 2026-12-30):
  `Poster` does it by the title's kind, and anything else that draws a
  cover of 88 px or more uses `BookCover` itself (Stats, a series' row, a
  collection being reordered, Rate, the pins). Smaller ones, a row's 38 to
  72 px, stay flat: turned, they read as crooked. Read by the chapter like manga
  (`progress`, `chapter_read`); Open Library has no chapter counts, so
  readers set one on the page for everyone (`catalog::set_chapters`, at most
  2,000). The frontend asks `isReading(kind)` wherever manga used to be the
  only thing read. Adaptations go both ways: a book's page shows the films
  and shows made from it (Wikidata, by its Open Library keys, else its
  English name and first author), a film's page the book or manga it is
  based on, a manga's page its anime (AniList's relations too). A Wikidata
  work that lists more than one Open Library record
  (`wikidata::Found.several`, a series filed as one work) is taken as a
  film's source only when its name is the film's exactly: Dune (2021) read
  "Based on Dune Messiah". A game or a toy (a video game, its series or
  franchise, a board game, a toyline) is never a source: Arcane read "Based
  on the book League of Legends", an art book of that name. An anime's source comes from AniList's relations
  by AniList id, or through `anime_map` for a TMDB show: a SOURCE edge to a
  manga, or an ADAPTATION edge only when the anime's own `source` says it
  came from writing (Gachiakuta files its manga as ADAPTATION; Cowboy Bebop,
  an original, must find none). A sequel season climbs PARENT and PREQUEL up
  to four steps to the first. Looked up once a month per title, asked apart
  from the page so it never waits on Wikidata. The lookup runs in a task of
  its own (`AppState.looking_up` keeps one per title); the request waits at
  most 1.5 s and otherwise answers what is kept with `pending`, and the page
  asks again at 2, 4, 8 and 16 s. The page's request hangs on the title's id
  alone, so a tick never resets it. The rest of a franchise is the watch
  order's (below). "Not an adaptation" keeps the pair as removed for good,
  for everyone. AniList and TMDB both answer "made from this manga", so
  an AniList-only card that TMDB lists too (same kind, year and name
  without spaces or marks) is left out (`adaptations::one_per_screen`):
  Chainsaw Man's Reze Arc showed twice. On a manga's or book's page what
  was made from it stands under the description, two across, never in
  the side column. Goodreads and StoryGraph imports match by ISBN first
  (`docs/IMPORTS.md`).
- **Comics are Metron's** (`metron/`, `/api/search/comics`,
  `/t/{id}/issues`, `/t/{id}/universe`, `ComicIssues.svelte`,
  `ComicUniverse.svelte`). Only with `METRON_API_KEY`; without it the
  Comics tab is empty. A comic is a series there, kind `comic`, provider
  `metron` (its series id), opened at `/title/metron/{id}`: one card per
  series, never an issue, and collected editions (trade paperbacks,
  hardcovers, omnibuses, digital chapters) are left out of search
  (`shape::REPRINTS`), because each holds issues the series already lists.
  Its issues read like a manga's chapters (`progress`, `chapter_read`),
  numbered #1 to the last in order and the specials (#½, #0, annuals)
  after them (`shape::issues`), so "Issue 12 read" is #12; a press on an
  issue's cover marks up to it, with Undo. A series' universe (Metron's,
  from its first issue: Ultimate, Earth 1610) lists that universe's series
  in the order they began, the page's own marked, folded to three either
  side (`shape::universe_order`, at most `UNIVERSE_MOST`). Metron allows 20
  calls a minute and 5,000 a day: `metron::Pace` keeps under 18 and 4,500,
  everything nobody waits on stops at 12, answers are kept (a search a day,
  a series' issues a week), and a page never waits more than 1.5 s
  (`pending`, asked again as books are). Covers come through `/img/metron/…`
  (`images.rs`, `static.metron.cloud`). Metron's data is CC BY-SA 4.0, said
  on About. Known limits: a name typed as one word ("spiderman") finds
  nothing, since Metron matches the name as written; a universe is what
  Metron tags on a series' first issue, so a series it never tagged has
  none. If this laptop cannot reach metron.cloud, it
  is most likely shut out for a day (see the status page's check above).
- **Books never hold a comic or a manga** (`hardcover/forms.rs`,
  `literature.rs`'s `Why::Comic`, `quality::books_without_manga`). Hardcover
  is asked with a filter that leaves out its graphic novels, light novels
  and comics and manga genres (`BOOKS_ONLY`), and, in the same request,
  for only those (`DRAWN_ONLY`): a book in a series read more as comics
  than as books goes (`hardcover::documents`; Saga's third volume and Maus
  II are filed as plain books, while Dune and The Witcher keep their
  novels beside a few comic adaptations). A name with an issue's number
  ("Watchmen #4: Watchmaker") or credits for a penciller, inker,
  colourist, letterer, or an artist on a book with no audiobook, is a comic
  (`forms::issue_named`, `drawn_credits`), in a searched series' books too.
  A manga's volumes, printings and art books ("Berserk Max", "Berserk
  Illustration Book") leave for Manga (`about_the_manga`), and a printing
  typed in Manga ("vagabond omnibus") asks AniList for its work
  (`text::work_named`). On the Open Library path, a comics house
  (`COMIC_HOUSES`) or a subject only a comic carries (the Times' graphic
  books lists, superheroes, Batman as a character; never "Graphic novels",
  which The Hobbit carries for one edition) leaves a record out, and with
  it the other records of that name by the same author. A name Hardcover
  knows nothing of still goes to Open Library; one whose answers were all
  comics or manga answers none.
- **A work AniList has is AniList's** (`anilist/theirs.rs`, the owner's rule
  of 2026-12-28). Hardcover filed Monster: Perfect Edition as a comic and
  Another MONSTER as a plain book, so each stood in Frog twice. `behind`
  (pure) says which AniList entry another source's work is: one of
  AniList's names or synonyms is the work's, printing words aside, and one
  maker's name word is shared, translators and letterers not counting.
  `find` asks AniList six names a call and keeps the answer a week
  (`hardcover:anilists:`). Comics leaves out what is a manga
  (`comics::without_manga`; Metron's only under a manga's name, since its
  lists name no makers), Books a manga's novels AniList has
  (`browse::without_anilists`), opening either leads to AniList's title
  (`catalog::ensure_hardcover`, `ensure_comic`), and the "manga volumes"
  job joins those kept from before (`volumes::gather_doubles`). Only what
  may be one is asked about: by its genres (`forms::may_be_anilists`), or
  because its author made a manga Frog keeps. A novel AniList lacks stays a
  book. AniList ties Berserk's novel to it only as CHARACTER, which
  `written_beside` lets through for a novel named for the manga. In a book
  search AniList's card takes the place and rank of the book it is, or
  "another monster" lost both: AniList names it "Mou Hitotsu no MONSTER".
- **A manga lists its volumes, each with its own cover** (`volumes.rs`,
  `/api/t/{id}/volumes`). AniList counts a manga's volumes and has one
  cover for all of them; Hardcover keeps each volume as a book in a
  series, and every other printing as a series of its own. For a title of
  kind `manga`, with Hardcover's key, the page gets sets: the plain
  volumes first, then each printing (Berserk, Berserk Deluxe Edition;
  Vagabond, Vagabond Omnibus, Vagabond VIZBIG Omnibus Edition), six at
  most. Hardcover's series search is asked by the manga's name
  (`hardcover::series_named`), and `volumes::choose` keeps a series whose
  name is the manga's, or the manga's and words that name a printing
  (`EDITION_WORDS`, "2-in-1"), that holds a book and may be by the same
  maker: one name word shared is enough, because AniList writes Kentarou
  Miura and Hardcover Kentaro Miura. "Berserk of Gluttony" starts with
  Berserk and is another work; four series are called "Invincible". The
  chosen series' books come in one call (`hardcover::series_sets`), and
  each place keeps one (`places::one_per_place`): Berserk's first place
  holds volume 1 (798 readers), the Deluxe Edition's first book, which is
  volumes 1 to 3 (266), and two German omnibuses, so an entry that is
  that place alone stands before one that spans several (Hardcover's
  `compilation` on the entry, or `details` such as "1-3"), then the most
  read with a cover. Before any of that an English book goes first and one
  named for another printing or another volume last (`places::strays`):
  the most read book at Monster's fifth place is the Perfect Edition's
  third. A place with no cover is still listed, by its name; gaps are filled
  up to AniList's count when at least half the volumes are there
  (`volumes::filled`); a printing nobody published in English is not listed
  (`out_by`), nor a volume before its day. The other printings also come
  from everything by the same maker (`hardcover::series_beside`), since a
  search for "Monster" never reached the Perfect Edition. All 307 manga and
  novels kept on the live site were gone through on 2026-12-28, and what
  went wrong became rules for every title. A series may go by any of
  AniList's names, two at once, or its own script (`volumes::fits`:
  Maid-sama's English volumes are "会長はメイド様! [Kaichou wa Maid Sama!]").
  A novel and its manga share a name and an author, so a series is told by
  its volumes (`forms::series_told`): the Accel World manga listed the
  novels. Of several series of one manga the one with most in English
  stands and takes what only the others have (`best_of`). A series far
  longer than the manga is its parent's (`as_long`: Tokyo Ghoul for
  _Tokyo Ghoul: Jack_), and the name before a subtitle is tried only when
  AniList has no other work by it (`another_has`). A maker under a pen name
  is trusted for a name of three words or more (`pen_name`: Buronson), before
  the romaji is tried, which finds a French edition. A series that counts as
  many books as AniList does is the manga's own (`by_count`: "Dragon Ball
  (42 Books)"), and one of its own name in fewer, thicker books is a printing,
  never filled up to AniList's count (`in_thicker_books`: Fist of the North
  Star's eighteen of 300 pages). What follows the name and ends in "Edition"
  is a printing whatever it is called (`a_printing`: Death Note's Black
  Edition). A manga of one volume leaves its sequels to themselves
  (`only_its_own`: The Ghost in the Shell). A few volumes from abroad, or one out of the
  middle, are no row (`own_enough`), and
  a manga or a light novel of one volume, which is in no series, is looked up
  as a book (`single`; "Jujutsu Kaisen, Vol. 0" is Jujutsu Kaisen 0). The
  answers are kept a week (`hardcover:named:`, `hardcover:sets:`). The page never waits: the lookup is a task of its
  own, the request waits 1.5 s and otherwise answers `pending`, as
  adaptations do. A book's `cover` is a picture path like a Hardcover
  book's `poster_path` (`img(cover)`), and it opens at
  `/title/hardcover/{hardcover_id}`. `cargo run --example hardcover_check
-- volumes 30002` prints Berserk's.
- **A cover moves with its reader** (`volumes/covers.rs`, `volume_cover`; the
  owner's pick of 2026-12-28). A manga or a comic shows the cover of the
  volume its reader is on, in the printing they follow, wherever that is
  their own library: Home, the Library, shelves, its page. Every volume's
  cover is kept once for everyone as its volumes are looked up, and which one
  is a reader's is worked out as a list is read, so a tick, a sync and a
  change of printing move it by themselves. Their profile shows it to others
  too; a title's page shows a visitor its own cover. The worker looks kept
  titles up again every fourteen days (`volumes::read_ahead`).
- **Another printing moves by chapters too** (`volumes/holds.rs`). Wikipedia
  says which chapters the plain volumes hold and seldom which a deluxe or a
  perfect edition does, so a printing's books are read by the volumes in
  them: what each says ("1-3", "Collects volumes 4-6"), a count in its name
  ("3-in-1"), else by size, when its books share the manga's volumes out
  evenly and are as much thicker (`by_thickness`). Monster's nine perfect
  volumes hold two each, so AniList at chapter 50 is volume 3. A printing
  nothing says that of is ticked by hand.
- **Volumes tick, and finish the manga** (`volumes.rs`, `wikipedia/`,
  `VolumeShelves.svelte`, `ReadCard.svelte`, `PUT /api/t/{id}/volume`).
  Someone without AniList reads a manga here by its volumes. A press puts
  it in the library as Reading, and the last volume of one that has ended
  completes it; Undo takes back exactly that. A place stays one count of
  chapters, AniList's: which chapters a volume holds comes from Wikipedia's
  chapter lists, kept only when they add up (`wikipedia::lists::decide`),
  and never from an average, because volumes differ. Where no list adds up
  (Berserk, Akira, Bleach) a volume is ticked by hand (`volume_read`,
  `Set.by_hand`) and the chapters stay what they were; once a list appears
  those ticks count as its chapters (`catch_up`). A deluxe or an omnibus is
  only ticked for whoever says they read that one
  (`library_entry.edition`, `/edition`), or one chapter would finish ten
  books. Nothing about volumes is written to AniList, which is read only.
  A manga's lists are read once for everyone, one request a second
  (`volume_lists`). A volume is never a title of its own: opening one leads
  to its manga (`manga_of_book`), and those kept as books before 2026-12-22
  are merged into it by the "manga volumes" job (`gather_strays`). A press
  while the volumes are being looked up waits for them (`settled`): two
  readers of one manga share one lookup, and the second press used to be
  refused.
- **A comic lists its volumes too** (`volumes/comics.rs`,
  `metron/collected.rs`; the same route, rows and ticks as a manga's, over
  its issues). Three sources, each for what the one before lacks. Metron
  keeps trade paperbacks as a series of their own whose detail names the
  issues reprinted ("Saga TPB (2012)"), but has them for some comics only
  (none for The Walking Dead, an empty series for Invincible): its cover,
  year and issues win, number by number (`overlay`). Hardcover has the
  series: `choose` takes one by the comic's makers (by last name), or whose
  name says collected when nobody says who made it, since dozens are called
  "Batman". Which issues a volume holds comes from its entry in the "(Single
  Issues)" series, else its description ("Collects INVINCIBLE #25-30",
  `issues_in`); `fill` works out one or two between known ones, and a
  spin-off's volume (The Boys 5, 8, 10, 13) holds none. A series Hardcover
  numbers by issue (Watchmen: twelve issues, and the book of them all at 1)
  keeps only its collected books, counted in order (`without_issues`), and a
  set that only repeats the issues is dropped. Open Library fills a
  printing that is still coming out (`complete`): of Invincible's Definitive
  Edition Hardcover has 1 and 14 to 20, Open Library 2 to 12, and neither has
  13, whose cover is in the app itself (`images::INVINCIBLE_13`, the owner's
  pick) until a source lists it. Its covers win there (`with_new_covers`):
  Hardcover drew the 2023 volume 1 with 2005's. When Open Library fails, the
  comic does without it for ten minutes (`lately_failed`), so its other
  volumes never wait. A printing whose last three known volumes match the
  comic's own at a fixed distance goes on that way (`follow_own`: its 14 is
  the first edition's 15; Image's site agrees for 13 and 14). New books
  nobody has marked are asked for as well, because the next volumes have no
  reader yet. Under half known, a set is ticked by hand. A range is in issue
  numbers until `mark` makes it places, since specials stand after the run. A
  volume never stands in Books beside its comic (`quality::collected_of`),
  opens as its comic (`volumes::comic_opened`), and one kept on its own joins
  it (`gather_strays`), each proven by the book's Hardcover id, never by a
  name alone.
- **Metron is read ahead** (`metron/index.rs`, `comics.rs`). Its whole list
  of series and every first issue's cover are read once, some 370 calls in
  the first hours after a start, then only what changed. A comic search
  answers from that; until it is full, Metron is asked. A series whose first
  issue follows the last of an older one of the same name is that comic
  going on (Black Hole, two publishers) and shows as one. A series that
  starts late with nothing before it is right as it is: Prophet (2012)
  begins at #21. What Metron lacks comes from Hardcover's graphic novels:
  a book whole in itself, or a series only when Hardcover holds every
  volume of it in English (`hardcover::whole_series`). Comics before
  anything is typed is `comics::popular`, by Hardcover's readers, since
  Metron counts none; the worker prepares it every hour.
- **Covers in lists are one size** (`BookCover.svelte`'s `card`). A card is
  always 2:3; a cover of another shape stands whole over a blurred copy of
  itself, so a row's books share one height. They used to take each
  cover's own shape. Hardcover's covers are its readers' uploads and some
  are small; no larger one exists to ask for.
- **A book is read by the page when its chapters are not known**
  (`catalog::READ_TOTAL`, `chapter_read.span`, `PageAsk.svelte`), and by the
  chapter when they are.
- **Watch orders** (`backend/src/watch_order/`, `WatchOrderCard.svelte`,
  `WatchOrderView.svelte`, `lib/watch-order.ts`). Where a title sits in its
  franchise: a card under the synopsis (a few entries around it with your
  progress, or in a big universe what to see first and what continues it)
  and the whole order, a dialog over the page at `/t/{id}/order`, a page of
  its own when opened there. Strict routing by kind: an anime (AniList's, or
  a TMDB title `anime_map` links, or animated and Japanese) reads AniList's
  relations and nothing else; a film or show TMDB's collection and
  Wikidata's P155/P156 (follows, followed by), P179 (series), P8345 (media
  franchise), P144/P4969 (based on, derivative) and P1434 (fictional
  universe); manga and books are only ever source material. Two rules from
  the owners: a work based on or remade from a screen work is never in its
  order, only "Related" (Ghostbusters 2016 names the 1984 film as its
  original; Metástasis is Breaking Bad's remake, not its spin-off, because
  it shares no P8345 franchise), and an anthology (TMDB keyword or
  Wikidata genre) has no order at all (Fargo: Related, Fargo 1996). A
  universe is twelve or more titles under one P1434 universe or P179
  series; a smaller one (two to eleven, such as Game of Thrones, House of
  the Dragon and A Knight of the Seven Kingdoms) is not a universe but joins
  the chain as a franchise. A TMDB keyword that names one only proposes a
  title, which Wikidata must also place there (X-Men '97 carries the MCU
  keyword and is not in it). A P179 series whose members belong to media
  franchises (P8345) with nothing in common is a list, not a story, and
  adds nothing to a chain (`decide::is_a_list`): Wikidata files every Pixar
  film under "list of Pixar films", which made Monsters, Inc.'s order all
  thirty of them, under the name Toy Story.
  AniList's adverts (three minutes or less in
  all) are left out, and an ALTERNATIVE film beside a TV or ONA series is a
  recap ("Retells the series"). A universe's card shows a thread: earlier and later
  titles whose top-billed characters the title shares (names folded,
  cameos, voices of themselves and narrators left out; a show's from its
  aggregate credits, only those in a few of its episodes, which is how
  Hawkeye reaches Black Widow through Yelena), else its nearest neighbours. Shorts become extras, documentaries leave. Wikidata is
  slow and stumbles, so a page view never waits on it: the page reads the
  kept order, and a title with nothing kept is worked out at once in a task
  of its own (`build::start`, one at a time per title through
  `AppState.ordering`; about 8 s for Code 8 from nothing, where waiting
  behind the queue took minutes), while the card asks again every 2 s.
  Anything else due is queued (`watch_order_due`); the worker
  (`jobs`, "watch orders", every 5 s, two titles a run, four minutes at
  most) gathers, decides and stores, and works an order out again after
  seven days (thirty for a title with none), logging what a franchise grew
  by. A member is always worked out from its order's seed
  (`records::seed_of`): Dune: Prophecy alone finds nothing of Dune. A
  provider that failed during a gather (`Gathered.shaky`) stores nothing
  and the title is tried again the next day (`records::postpone`), so a
  Wikidata stumble never reads as "no order" for a month. An AniList show
  TMDB keeps as one title is several entries there: "you're here" is the
  season you are on, and the others of that title are `this_title`, never
  linked. Each Wikidata query is asked up to three times, and a kind with no
  ids gets no VALUES branch: an empty one makes the service read every
  title it has. `watch_order_override` (by hand only, no screen yet) leaves
  an entry out, changes its role or story place, and wins over AniList,
  Wikidata and TMDB, in that order of trust; with `scope` it holds in one
  universe only (`wikidata:Q642878`, the MCU, leaves out the Netflix and ABC
  Marvel shows, set 2026-12-14; Agent Carter and Cloak & Dagger
  were left in for the owners to decide).
  The title's own JSON carries its order (`watch_order`), so the card draws
  with the page; the whole order is a chunk of its own, loaded when opened.
  More like this leaves out the franchise. A show's episodes can also be
  read in TMDB's other orders (`tmdb::episode_groups`, the Episodes
  heading's order picker), apart from the franchise's. The
  `watch_order_check` example prints what a title comes to
  (`-- movie 438631`, or `tv` or `anilist` and an id) and, with
  `--record <case>`, writes a fixture for `tests/watch_order.rs`, which runs
  nineteen of them (John Wick, Dune, Breaking Bad, Hawkeye in the MCU,
  Attack on Titan, One Piece, Fate, Monogatari, Ghostbusters, Black Mirror,
  Fargo, Oppenheimer, Monsters, Inc., Toy Story, Spider-Man 2002, The
  Walking Dead, Doctor Who). Learnt checking them against published orders
  on 2026-12-21: a studio's line is filed as a P179 series too (every Pixar
  film), so beside `is_a_list` a series counts only when half its members
  share one of the title's P8345 franchises (`a_line`); a reboot with its own TMDB collection is no remake of an
  earlier namesake a wider series brings in (Raimi's Spider-Man and the
  1977 TV film); a show that follows one of its own name carries it on
  (Doctor Who), while films of one name stay remakes; a franchise under
  twelve holds its later shows even when none names another (Daryl Dixon);
  a short is an extra; Related lists only what `quality` lists, since a
  pornographic parody is "based on" its show as well. An AniList episode
  filed as another ending of one series and the prequel of another joins
  the two (Steins;Gate's 23β, `relations::bridge`). A remake takes its own
  line out of the original's order (`decide.rs`, `remade`): its Wikidata
  series the original is not in, and whatever of the franchise came after
  it, so Dune (1984) holds the miniseries and not Villeneuve's films;
  Wikidata's "follows" was tried for this and has Ghostbusters: Afterlife
  follow the 2016 remake. A member the franchise alone brings in, of
  another kind than the title, is a spin-off (Dune: Prophecy). Migration
  202612211400 marks every kept order due, so a release with new rules
  works them out again rather than waiting the seven days.
- **A season AniList splits is shown as its parts** (`anilist::season_parts`,
  `SeasonList.svelte`). TMDB keeps Frieren as one season of 38 episodes;
  the anime map places AniList's Season 2 at its episode 29. A show's JSON
  carries `season_parts` (a TMDB season two or more entries start inside,
  the first at episode 1), and the page draws each part as a season tab
  named from the AniList entry in the watch order it already carries
  ("Season 2" once the show's own name is taken off), numbering its
  episodes from 1. Watches stay on TMDB's episodes; a part's Mark watched
  sends `from` and `to` with the season (`bulk::tick_aired_in`,
  `store::clear_watches_in`). 133 TMDB seasons were split this way on
  2026-12-21.
- **Light novels are AniList's, and stand in Books** (`novels_first` in
  `routes/browse.rs`, `ranking::novels_that_lead`,
  `adaptations::written_beside`). They stay kind `manga` with
  `title.light_novel` set, because their place is a count of chapters and
  the AniList sync is a manga's; only what a reader sees says "Light novel"
  (`kindLabel` in `lib/types.ts`), and the Bookshelf's filter counts them as
  books (Stats still counts them with manga). They come in the same AniList
  call as a name's anime and manga, and go in after the books are ranked:
  above all of them when 500 follow it and no book answers the words better,
  else by rank. `quality` hides format NOVEL, which is what keeps them out
  of every other list, so Books never puts them through it. Until AniList
  has answered, a book search says `pending`. A manga's or an anime's page
  shows those AniList relates to it, a light novel's its manga. Its volumes
  are the Hardcover series named "(Light Novel)", else the unlabelled one of
  its name, never the "(Manga)" one (`volumes::novel_series`), and are
  ticked by hand: Wikipedia's chapter lists are the manga's.
- **AniList is counted by the minute, and a search goes first**
  (`anilist::client::Pace`). AniList allows 30 calls a minute. Until
  2026-12-19 every call waited 2.1 s behind the one before, a search
  included: three names typed 300 ms apart answered after 1.4, 3.2 and
  3.5 s, the last past `ANILIST_WAIT`, so manga often never showed while
  typing. Now Frog counts its calls of the last minute: a search
  (`Api::graphql_now`, through `search_by_name`) goes at once while fewer
  than 26 were sent, and everything nobody waits on (syncs, scores, air
  times, watch orders) keeps its 2.1 s and stops at 18, so a search always
  finds room. Manga also has a request of its own (`/api/search/manga`,
  `browse::manga_alone`), sent beside `/api/search/more`, so it never
  waits for TMDB's people, studios and anime pictures; the two share one
  AniList call per name (`search_by_name` holds a turn per name).
- **Manga and anime search are ranked here** (`media::rank_named`): AniList
  answers by synonym and description too, so only what a title answers is
  kept, synonyms after titles, light novels left to Books. Search's Anime tab is
  AniList's anime by English, romaji or native name (`anime_found`, in the
  same AniList call as manga and characters), then whatever TMDB marks
  animated with Japanese as its language (`SearchItem.anime`), each once and
  out of Films and Shows. An anime the anime lists link to TMDB comes back
  as TMDB's title, drawn with TMDB's name, poster and year
  (`browse::as_tmdb_draws_it`, TMDB's plain detail kept a day, 1.2 s at
  most), and every list gives a title Frog keeps its own id
  (`annotate_library`), so the two answers meet as one card: Steins;Gate 0
  was two.
- **Ctrl K remembers** (`lib/recent.ts`): titles opened and words searched
  for, from the palette or the search page, in `localStorage` under the
  account's name, so the next person on the browser never sees them, and
  forgotten on sign-out.
- **Rate your library is a queue** (`routes/rate`, `lib/rate.ts`). Every key
  and tap acts on the first card the moment it lands; a card on its way out
  is drawn apart (`flying`), so nothing pressed during its animation is lost.
  Each thing done is a `Step`, and Undo, a refused save and a toast's Undo all
  go through `takeBack`, which puts the card back on top once. Saves go out
  in order (`InOrder`). A card's fixes (not watched yet, another status,
  remove) are behind its one "…" button, with S and Delete as keys.
  Measured on 2026-11-17 with 611 titles (release build, 450 of them copies
  of real titles without episodes): the whole library answers in 92–117 ms
  (112 kB) and dealing takes under 1 ms, so reading it whole stays.
  The pile's height is the screen less what stands around it (`.table`:
  480 px on a computer, 470 on a phone, both measured 2026-12-17), so the
  deck is never scrolled to be used. When the bar, the heading or the tabs
  change height, measure again: the numbers had drifted by 60 px and Undo
  and Skip sat under the tabs. A phone under about 700 px tall keeps the
  score and slider in view and Undo and Skip a short scroll away.
- **New Home rows** reach saved layouts once, through `homeRowsSeen` in
  `lib/settings.svelte.ts`. Add the id to `HOME_ROWS` and to the default list.

- **Characters come from what Frog has seen.** Search finds anime characters
  through AniList, and everyone else from the casts of titles somebody on this
  Frog has opened. TMDB has no character search.
- **A show marked Watching by hand, with nothing ticked,** stays in Continue
  watching as "Start S01E01", on purpose. So does one a tracker other than
  Netflix calls `watching`; `docs/IMPORTS.md` takes a tracker at its word.
- **Imports keep the day, not the time.** Every reader sets a watch to 20:00
  UTC on its day, so Trakt's exact time is not kept. Recorded in
  `docs/IMPORTS.md` and pinned by `tests/parsers.test.mjs`.
- **AniList-only titles lack what AniList cannot give**, accepted: no title
  logo for the hero, no episode synopses, streaming links for every country,
  AniList voice actors and studios as AniList people in Stats, and no episode
  names past AniList's episode count. Everything else works as for any title
  (`tests/anilist.rs`, `verify-leapfrog`).
- **Server messages are English only**, like the interface.
- **The browser extension** (`extension/`, `docs/EXTENSION.md`) knows no
  site. Each frame reports its own address, its iframes' addresses, JSON-LD,
  meta tags, the media session, its title and headings; `lib/signals.ts`
  turns those into clues and picks ids before text. An id read from an
  address shape alone (`/tv/123/1/2`) is weak: exact only once Frog's name for
  it agrees with the page, or a site rule says so. A confirmed or corrected
  match teaches a rule for that domain (`lib/rules.ts`); no domain is written
  in the code. Only resolve's fields leave the browser, never an address.
  The token reaches `/api/ext` and `/v1` (the documented API,
  `routes/v1.rs`, which adds the library and a title's page, its OpenAPI
  written by `scripts/api-guide.mjs`, CORS open since it takes no cookie)
  and nothing else (`tokens::TokenAuth`, and
  `Auth` answers a bearer token with 403); a log is the title page's tick
  (`release::after_watch`), idempotent per token for six hours
  (`extension_log`), and never a rewatch unasked: a film or episode already
  watched (or a film already Completed) answers `seen` and writes nothing,
  since playing something again in a browser is as often a check or a
  scene shown to someone; the toast then offers Rewatch, which sends the
  same log with `rewatch`. A player carried over from what the page showed
  before (the address moved in place, or the page names another episode)
  counts only after a minute more of play (`playback::playedHere`), which
  is what stopped movy.sx's Next episode logging the next one at once. Releases attach it under fixed names (`frog-extension-firefox.xpi`,
  `frog-extension-chrome.zip`, `updates.json`), so `releases/latest/download`
  is always the newest: Settings → Connections links there and Firefox's
  `update_url` reads it. Frog serves the Firefox file itself as
  `application/x-xpinstall` (`addon.rs`, `/extension/frog.xpi`), which is
  what lets Firefox install from one click: fetched once per version from
  `FROG_EXTENSION_RELEASES`, opened by a key from `/api/extension/link`
  that lasts an hour, and sent on to GitHub's copy when it has none.
  Releases sign the Firefox build as unlisted in
  `release-please.yml`, since a tag made with `GITHUB_TOKEN` starts no
  workflow. Playwright's own Chromium will not start on the owner's Windows
  machine ("side-by-side configuration"); `E2E_CHANNEL=msedge` runs the suite
  in Edge there, and CI uses Chromium. The popup and settings open with the site's
  own logo (`extension/public/logo.svg`, `logo-light.svg`, `mark.svg`),
  which the frontend's `npm run icons` writes there with the store icons,
  and its tokens (`lib/theme.css`) follow the site's accent.

## Decided against

- **Jellyfin scrobbling, and the generic webhook it needed.** It only sees
  what plays through a Jellyfin server; the owners watch through streaming
  sites, so it would track nothing. The browser extension covers streaming
  sites instead, anime arrives through the AniList sync, and the rest is
  ticked by hand.
- **Plex.** Its webhooks need a paid Plex Pass.
- **Interface languages.** English only, decided 2026-10-26.
- **Moving Netflix shows left On hold.** A show an import left On hold with
  nothing ticked stays On hold: paused is the person's word everywhere in
  Frog, and nothing changes it behind their back. Decided 2026-11-06.
- **Paying Oracle.** The account is Pay As You Go since 2026-12-28, which is
  what got the Ampere, and everything on it stays inside the free allowance:
  a quota refuses more and a budget warns. Never enlarge the machine or add
  a second A1.
