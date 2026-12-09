# CouchFrog 2.0 – Pre-launch plan

Dec 8, 2026 · @Mihai

Frog (the organisation) ships its app as **CouchFrog** on couchfrog.com. Nothing gets released before this whole plan is done: the next public version is 2.0, on the new domain. Give this doc to Claude Code one phase at a time, one branch/PR per phase, so Zjef can keep working in parallel.

## How Claude Code should work through this

1. **Audit before changing.** For each phase, first read the relevant code and post a short inventory (files, endpoints, components touched) in the PR description.
2. **Measure before optimising** (Phase 3): add timing, then fix the biggest number.
3. **Keep the constraints:** zero cost, no paid services, no AI features, Docker as the real runtime, Oracle Micro instance (1 GB RAM) as the server.
4. **Never hard-code domains.** Use env vars: `APP_URL=https://couchfrog.com`, `API_URL=https://api.couchfrog.com`, `STATUS_URL=https://status.couchfrog.com`, `CALENDAR_URL=` (empty until the app is named). api. and status. are being built by a coworker and do not exist yet, so everything that points at them sits behind a flag and falls back gracefully.
5. **No version bump, no deploy to the new domain** until Phase 11 says go.

## Phase 1 – Rebrand to CouchFrog (priority)

**Naming rules**

- App = CouchFrog. Organisation = Frog (footer: "© 2026 Frog"). Remove every user-facing "Frog", "FrogGrav" and "frogwatchlist" string: nav logo, `<title>`, meta tags, PWA manifest, emails, OG images, error pages, README, Docker image/container names, TMDB/AniList app names.
- Put all brand values (name, tagline, URLs, colours, fonts) in one `brand` config/token file so the next rename is a one-line change.

**Wordmark font** (done on the rebrand branch: all four are bundled and `/dev/brand` compares them; the pick is `"wordmark"` in `brand.json`) (all free/OFL, self-hosted – not loaded from Google's CDN, which is a GDPR problem in the EU):

| Option                          | Feel                                    | Notes                                                                            |
| ------------------------------- | --------------------------------------- | -------------------------------------------------------------------------------- |
| Bricolage Grotesque (ExtraBold) | Characterful, grown-up, slightly quirky | My pick: playful without looking childish                                        |
| Fredoka (SemiBold)              | Round, cosy, very friendly              | Matches the frog mascot, but risks the "childish" feel you dislike in the labels |
| Outfit / Sora (Bold)            | Clean, geometric, techy                 | Safe, but less personality                                                       |

Have Claude Code build a temporary `/dev/brand` page rendering "CouchFrog" in all three, in every theme, at nav size and hero size, then pick. Keep the body font as it is; the wordmark font is only for the logo and big headings.

**Assets:** SVG logo (mark + wordmark, and mark only), favicon set (16/32/ico), apple-touch-icon, maskable PWA icons, OG image template (logo + title poster for shared title links), brand colours as tokens.

## Phase 2 – Content quality filter (API)

**Problem:** TMDB contains everything – student shorts, music videos, fan uploads, making-ofs, adult titles, duplicates. The "In Shapes" screenshot is a textbook case: an 11-minute musical short for an EP, no year, a company ("Absurdistan") listed as a director, and cast with no photos.

**Design:** one server-side gate, `isListable(item)`, applied at ingestion and on every endpoint that lists content (search, trending, top rated, recommendations, person credits, calendar/airing, landing page rows). Store the result in the DB as `quality_tier` (`listable` / `hidden` / `blocked`) so it is computed once, not per request. Thresholds live in one config file, not scattered in code.

**Films (TMDB)** – hide unless all pass:

- `adult = false` and `video = false` (blocked outright otherwise).
- Runtime ≥ 40 min (the usual feature-film line). Shorts are hidden unless they are notable (e.g. vote\_count ≥ 200).
- Has `poster_path`, `overview` and at least one genre.
- Released titles: `release_date` present and vote\_count ≥ \~15 (tune it). Upcoming titles (status Planned / In Production / Post Production): allowed when popularity is above a threshold or the title is attached to a known collection or franchise, so Doomsday-style upcoming films stay.
- Exclude by TMDB keywords: short film, music video, making of, behind the scenes, featurette, student film, concert recordings (look up the keyword IDs during implementation).
- Deduplicate: same normalised title + year + director → keep the one with most votes.

**Shows (TMDB)**

- Block `type` = News, Talk Show, Video. Allow Scripted, Miniseries, Documentary; Reality only above a vote threshold (big reality shows are real, random ones aren't).
- Needs poster, `first_air_date`, ≥ 1 episode, vote\_count threshold as for films.
- Hide web series whose episodes are under \~5 min (not anime).

**Anime (AniList)**

- `isAdult = false`. Hide format MUSIC. TV / TV\_SHORT / MOVIE always pass the other checks; ONA / OVA / SPECIAL only above a popularity threshold.
- Popularity threshold for obscure entries (tune; e.g. ≥ 500).
- **Cross-source dedupe:** the same anime exists in TMDB (as a TV show) and AniList. Map them (AniList ID ↔ TMDB ID via title + year + episode count, or an existing mapping list) and show one canonical entry. Otherwise search shows everything twice.

**Manga (AniList)** – `isAdult = false`; MANGA and ONE\_SHOT above a popularity threshold; decide whether NOVEL (light novels) belongs to manga or books.

**Books** – require a cover, an author and a real work (group editions into one work).

**Manga ↔ Open Library dedupe:** Open Library also lists manga (often every volume and edition as its own book), so the same series shows up under both Manga and Books. Rules:

- AniList is the only source for manga and light novels. Open Library results that match an AniList manga are dropped from Books (match on normalised title, incl. romaji/English, plus author/mangaka; strong hints are subjects like "Manga" or "Comics & Graphic Novels" and titles ending in "Vol. N" / "#N").
- Leftover volume entries of one series collapse into one series entry, never one card per volume.
- In the All tab, a title appears once, under its canonical type.

**People & credits**

- **Missing cast photos (intentional, but can be better):** reusing the title's poster keeps the row looking full, but six identical posters read like duplicate cards and suggest the actor _is_ the film. Better placeholder that keeps the same moody look: a blurred, darkened crop of the **title's backdrop** (a different crop per actor, offset by a hash of their name so no two look alike), with the actor's **initials as a large monogram** in the CouchFrog wordmark font and the "Actor" label kept. Fallback when the title has no backdrop: a soft glass gradient seeded from the name. Build it next to the current version on `/dev/brand` and pick one.
- Sort cast by billing order; cap the visible list with "Show all".
- Person pages only list credits that pass `isListable`.

**Safety rules**

- Anything already in a user's library always stays visible **to that user** (never break someone's history).
- An admin allowlist/blocklist table overrides the rules.
- Hidden titles get `noindex` and never appear in public rows.
- A one-off backfill job runs the gate over everything already cached.
- Unit tests with fixtures: "In Shapes" hidden; Dune: Part Three, Avengers: Doomsday, One Piece, a popular reality show visible. Also check why "Signal (2016)" sits in "Trending this week" between 2026 releases.

## Phase 3 – Performance (filters take 1–3 s, books are slow)

**Step 1: measure.** Add `Server-Timing` headers and log external API latency per call (TMDB, AniList, TVmaze, books API). Record before/after numbers in the PR.

**Likely causes, in order of suspicion:**

1. **Library filters hit the server.** 446 items is tiny: load the library once and filter/sort/count client-side. Status chip changes should be instant (< 100 ms).
2. **No debounce or cancellation.** Text inputs debounce \~250 ms; chips fire instantly; every request uses an `AbortController` so stale responses can't overwrite newer ones.
3. **UI blanks while refetching.** Keep showing the previous results (stale-while-revalidate) and only use skeletons on the first load.
4. **N+1 queries / missing indexes.** Check for per-card metadata fetches; add indexes on `(user_id, status)`, `(user_id, media_type)`, `updated_at`.
5. **Live calls to external APIs on every view.** Add a metadata cache table with TTLs (title details 7 days, trending 6 h, search results 24 h) plus a small in-memory LRU. This also matters on the weak Micro instance.
6. **Images.** Use the right TMDB size (`w342` for grids, not `original`), lazy-load below the fold, set width/height to avoid layout shift.

**Books specifically:** search probably waits on the slowest source. Fix:

- Query each category in parallel and render each section **as it arrives**. Never `Promise.all` the whole page.
- Give books a \~1.5 s timeout with a "Books still loading" row instead of blocking.
- If it's Open Library: always pass `fields=` and `limit=` (shrinks the response massively) and cache. Compare against Google Books API (free tier) and keep the faster one.

**Targets:** filter change < 100 ms; cached search < 500 ms; uncached search first results < 1 s.

## Phase 4 – Public landing page & logged-out browsing (priority)

Modelled on AniList: logged-out visitors land on a real front page, not a login wall.

**Front page (`/` when logged out; logged-in users get their home feed):**

1. Hero: headline + one-line pitch (e.g. "Every film, show, anime, manga and book you love – on one couch."), Sign up / Log in.
2. Four feature blocks with icons: Track everything (films, shows, anime, manga, books) · Shelves · Airing calendar · Stats.
3. Inline search + filter bar (like AniList).
4. Live rows (all through the quality filter): Trending films · Trending shows · Airing this season (anime) · Popular manga · All-time popular.
5. Footer: About, Privacy, Terms, TMDB & AniList attribution, Status (hidden until status. exists), calendar app download (hidden until it exists).

**Public vs gated:** search, title pages, person pages, the airing calendar and public profiles are viewable logged out. Actions (add to library, rate, add to shelf, follow) open a sign-in modal and, after login, **complete the action** the user clicked.

**Open registration (replaces invite links):** today an account can only be made through an invite link. For 2.0 anyone can sign up from the front page.

- Remove the invite-link flow completely: routes, token tables/columns, admin UI for generating links, related env vars and emails. Existing accounts are untouched; old invite URLs redirect to the normal signup page.
- Because signup is now open to the internet, add abuse protection in the same PR: Cloudflare Turnstile on signup and login (free, no cookie banner needed), rate limits per IP, required email verification before an account can post activity or comments, disposable-email blocklist, reserved usernames (admin, api, status, support, couchfrog, frog…) and username rules.
- Admin basics for an open site: list/search users, suspend/delete an account, remove a comment or profile text.

**SEO for public pages:** server-rendered titles and meta, OG cards per title, `sitemap.xml`, `robots.txt`, canonical URLs, structured data (Movie / TVSeries).

## Phase 5 – Search rework

- **Anime tab is missing.** Tabs become: All · Films · Shows · Anime · Manga · Books · People · Characters · Studios. Update the placeholder text, which also omits anime.
- Quality filter (Phase 2) and cross-source dedupe on every tab.
- Ranking: exact/prefix title match first, then popularity; transliterated anime titles match too (romaji, English, native).
- Filters panel: year, genre, format, status, country, sort. Sync all filters to URL query params so results are shareable and the back button works.
- Ctrl K palette: recent searches, keyboard navigation, jump straight to a title.
- Card overlays: the four buttons on every poster are noisy. Show them on hover (desktop) and long-press (touch) only.
- Empty, error and "no results – try Anime instead" states.

## Phase 6 – Status labels

**Problem:** the rainbow dots look childish, and "Dropped" is a black dot on a dark background (invisible).

**Recommended:** monochrome status icons (e.g. Lucide: play-circle Watching, check-circle Completed, bookmark Watchlist, pause-circle On hold, x-circle Dropped). Colour appears **only on the active segment**, as a thin underline plus a softly tinted count pill. Colours come from muted per-theme tokens (`--status-watching`, …) so they also work on light themes.

Apply it everywhere a status shows: library tabs, the "Add to library" button, card badges, profile, activity feed. Use "Reading" / "Chapters" wording for manga and books (the title page currently says "Start watching" regardless of type).

## Phase 7 – Shelves redesign

**Keep:** face-out covers followed by spines, exactly as now.

**What feels off (my read):** the heavy metal side posts and the separate dark footer bar make it look like a UI widget rather than furniture; the red glowing bar at the end reads like an error; the hover title ("The New Mutants 1h 34m") overlaps the spines; spine heights look random.

Have Claude Code build `/dev/shelves` with three switchable variants, then pick one:

1. **Floating ledge** – no posts; a thin lit ledge with a soft shadow under the books; name, type chip, "32h 49m to go" and "Open" sit as a header **above** the books; progress is a thin bar along the ledge's front edge. Clean and modern.
2. **Bookcase niche** – each shelf is a recessed niche with an inner shadow and warm light from above, tinted by the covers' average colour; shelves stack like a real bookcase. The cosiest option and fits the "couch" name.
3. **Spine-forward** – mostly spines; hovering pulls a spine out and turns it face-out (3D transform); only the "up next" title is face-out by default; progress as a bookmark ribbon.

**For every variant:** replace the red end bar with a ghost "+ add" spine; consistent spine height per media type; spine text colour picked for contrast against the cover; drag to reorder; horizontal scroll-snap on mobile; tooltips that never overlap the books; respect `prefers-reduced-motion`.

## Phase 8 – Themes

Remove **Light (Paper)** and **Dark (Charcoal)**; they are too close to Glass Light and Glass. Keep **Glass** (default) and **Glass Light**. Add three that keep the frosted-glass style but each bring something new:

| Theme  | Look                                                     | What's new                                               |
| ------ | -------------------------------------------------------- | -------------------------------------------------------- |
| Pond   | Deep green/teal glass, lily-pad accent                   | The brand theme: CouchFrog's own colours                 |
| Ember  | Warm amber-to-plum backdrop, cosy "couch at night"       | Warm, low-blue palette for long reading sessions         |
| Aurora | Dark glass over slowly drifting northern-light gradients | Subtle animated background (static under reduced motion) |

Plus one cross-theme option: **Adaptive backdrop** – the page background softly picks up colours from the poster of the title you're viewing.

Technical: every theme is a token set (background, glass alpha, blur, border, text, accent, status colours, shadow); theme preview cards render a real mini-UI; users on removed themes migrate to Glass / Glass Light; every theme passes WCAG AA contrast.

## Phase 9 – Privacy & security

**Privacy settings (AniList parity and more):**

- Profile visibility: Public · Logged-in users only · Followers only · Private.
- Separately hide: library, stats, scores, each shelf (per-shelf public/private).
- Private entries: mark one title as private (never in activity or the public library).
- Activity creation toggles per status, as on AniList: Watching/Reading, Planning, Completed, Dropped, Paused, Rewatching/Rereading; plus ratings and new shelves.
- Who can comment on or like activity; block and mute users; report.
- Opt out of search-engine indexing for the profile.

**GDPR (required before going public in Belgium/EU):** privacy policy and terms pages; data export (JSON/CSV); account deletion that really deletes; self-hosted fonts; no third-party trackers, so no cookie banner is needed.

**Security hardening:**

- Auth: argon2id/bcrypt, rate limits on login/signup/reset, email verification, one-time expiring reset tokens, optional TOTP 2FA, active-sessions list with "log out everywhere".
- Cookies `HttpOnly; Secure; SameSite=Lax`. For api. and the calendar app use tokens (OAuth2 PKCE or personal access tokens), not a shared `.couchfrog.com` cookie.
- CSRF protection, CORS allowlist, security headers (CSP, HSTS once the domain is stable, Referrer-Policy, frame-ancestors).
- API keys server-side only: check the client bundle, and **check git history for committed keys and rotate them**.
- Sanitise user content (bios, comments); re-encode and size-limit avatar uploads.
- Rate-limit public endpoints now that logged-out browsing exists, to protect TMDB/AniList quotas.
- Docker as non-root, only ports 80/443 open, Cloudflare proxy in front (free caching and DDoS protection).
- Nightly DB backup stored off the instance, with a tested restore.

## Phase 10 – Feature-completeness audit & cleanup

**Method:** for each feature, Claude Code lists **every place it appears** and checks they all behave the same. Results go in a table in the PR.

Known gaps to start with:

- Continue watching / continue reading split: done on Home, **missing on Profile**. Check widgets, notifications and activity too.
- Navigation differs between builds (one shows "More ▾", another shows Stats + Settings). Pick one nav for everyone, plus a mobile bottom nav.
- Media-type wording: watching/episodes vs reading/chapters everywhere (buttons, library, stats, activity).
- Title page: no year, genres, rating, seasons or where-to-watch on some titles.
- Books are already live: bring them to the same level as the rest (quality filter, dedupe against manga, fast search, "Reading"/pages wording and progress, books on shelves and in stats).
- Characters and Studios tabs: finish or hide.
- Notifications bell and every Settings toggle: verify they work and persist.
- Every page has loading, empty and error states; branded 404/500 pages.

Cleanup: unused routes, components, endpoints, env vars and dependencies; leftover TheTVDB code; stale feature flags.

## Phase 11 – 2.0 launch readiness

**Domain cutover**

- Cloudflare DNS: `couchfrog.com` canonical, `www` → 301 to apex, `frogwatchlist.duckdns.org` → 301 to couchfrog.com (keep for months).
- TLS via Cloudflare origin certificate; update OAuth callback URLs (AniList etc.); SPF/DKIM/DMARC if the site sends email.

**Prepare for the subdomains (coworker builds them)**

- **api.couchfrog.com:** design it now even though it isn't live: versioned `/v1`, token auth, OpenAPI spec, CORS. Make the web app call its own API through `API_URL`, so moving it to the subdomain is a config change.
- **status.couchfrog.com:** expose `/health` (alive) and `/ready` (DB + external APIs reachable) as JSON for the status page to poll.
- **Calendar app:** give each user a private iCal feed URL of their airings (works with Outlook/Google immediately) plus token API access; add an `/apps` download page that stays hidden until the app exists.

**Quality bar**

- Accessibility pass (keyboard, focus rings, alt text, contrast) and a responsive pass on phone and tablet.
- Error monitoring (free tier or self-hosted GlitchTip) and uptime checks.
- Tests: unit tests for filter rules; Playwright smoke tests for landing → search → title → add to library → privacy toggle.
- Import from AniList, MyAnimeList, Letterboxd and Trakt, plus export. This is the biggest onboarding win for 2.0.
- Onboarding after signup: pick a theme, import or add a few favourites.
- "What's new in 2.0" page and a version number in the footer.
- **Required attribution:** TMDB's terms require the "uses the TMDB API but is not endorsed or certified by TMDB" notice plus their logo; credit AniList and TVmaze too.

## Suggested order

| #   | Phase                     | Why here                                                                     |
| --- | ------------------------- | ---------------------------------------------------------------------------- |
| 1   | Rebrand                   | Priority; touches every page, do it before other UI work                     |
| 2   | Quality filter            | The landing page and search show trending content, which must be clean first |
| 3   | Performance               | Caching layer is reused by the landing page and search                       |
| 4   | Landing + public browsing | Priority; needs 1–3                                                          |
| 5   | Search                    | Builds on 2 and 3                                                            |
| 6–8 | Labels, shelves, themes   | Visual work, can run in parallel (good split with Zjef)                      |
| 9   | Privacy & security        | Must be done before the site is public on its own domain                     |
| 10  | Audit & cleanup           | Catches what earlier phases missed                                           |
| 11  | Launch readiness          | Go/no-go for 2.0                                                             |

**Definition of done for 2.0:** every phase merged; filter tests green; filter changes < 100 ms; Lighthouse ≥ 90 on landing and title pages; no "Frog" strings left except the organisation name; privacy toggles verified logged out; backup restore tested; redirects from the old domain working.

## Decisions still yours

- Wordmark font (after seeing `/dev/brand`).
- Shelf variant (after seeing `/dev/shelves`).
- Short films: hidden completely, or a "Show shorts" toggle in search filters?
- Name of the calendar app and its subdomain.
