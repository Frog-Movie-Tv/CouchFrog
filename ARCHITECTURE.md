# Frog — architecture

A film, TV, anime, manga and book tracker open to anyone: one Rust binary,
one SQLite file, one installable web app. Everything in it is free to build, run
and host.

Deeper guides: [the catalog](docs/CATALOG-IDENTITY.md),
[AniList](docs/ANILIST.md), [imports and exports](docs/IMPORTS.md), and the
[deployment](docs/DEPLOY-ORACLE.md).

---

## Decisions taken up front

| Question   | Answer                                                               | Why                                                                                                                                                                                                                                                                                                                                  |
| ---------- | -------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Users      | Open sign-up, by email                                               | Every personal table carries a `user_id` with a foreign key, and `backend/tests/scoping.rs` fails the build if a query forgets it. Isolation is enforced per request, not hidden in the interface.                                                                                                                                   |
| Profiles   | Opt in, instance only                                                | Off until an account turns it on, and visible only to other accounts on the same instance. On, others see the whole library and its ratings, their dated watching on Home and a taste match, never its notes (`store::SharedItem`, `activity::Summary`). Every route except `/healthz` and the auth endpoints sits behind a session. |
| Imports    | Letterboxd, Trakt, IMDb, TV Time, MyAnimeList, Netflix, Frog backups | All of them reduce to one intermediate shape, so a new source is a parser rather than a redesign. AniList is read on its own and never written to.                                                                                                                                                                                   |
| Scrobbling | The browser extension only                                           | Media servers only see what plays through them, and the owners watch on streaming sites. The extension (`extension/`, [docs/EXTENSION.md](docs/EXTENSION.md)) reads any page, asks Frog what it is and logs it with a token that reaches `/api/ext` alone. Plex is out regardless: its webhooks need Plex Pass.                      |
| Hosting    | Oracle Cloud's free Ampere, Docker, Caddy                            | A public site on a free instance, HTTPS issued automatically, updating itself from the newest release image. See [docs/DEPLOY-ORACLE.md](docs/DEPLOY-ORACLE.md). It still runs on a laptop for development.                                                                                                                          |

---

## Shape of the system

```
              Any browser, or the installed PWA
                              │  HTTPS
                              ▼
                    Caddy  —  TLS, security headers, CSP
                              │
                              ▼
┌──────────────────────────────────────────────────────────┐
│  frog  —  one process, one container                     │
│                                                          │
│  axum router                                             │
│   ├── /api/*     JSON, session-cookie auth               │
│   ├── /img/*     image proxy + cache                     │
│   └── /*         static SvelteKit build, SPA fallback    │
│                                                          │
│  background worker (tokio tasks)                         │
│   ├── every 30 min: expire sessions, prune the TMDB      │
│   │   cache, trim the picture cache to its budget,       │
│   │   refresh airing shows, announce episodes            │
│   ├── every 30 s: sync AniList accounts that are due     │
│   ├── every 2 min: backfill credits for older titles     │
│   └── every 5 min: tell administrators about failed      │
│       server jobs (ops.jsonl)                            │
│                                                          │
│  SQLite (WAL)  ──  /data/frog.db                         │
│   accounts · libraries · episodes · watches · caches     │
└──────────────────────────────────────────────────────────┘
          │  HTTPS, cached aggressively         │
          ▼                                     ▼
  api.themoviedb.org                   graphql.anilist.co
```

### Why it is one process

A separate job runner would mean a second container, a queue and a way to
talk between them. For a tracker this size every job is a `tokio::spawn` and
a sleep. The worker is its own module (`jobs/`), so it can move out without
touching the routes if it ever has to.

### The status page and the API guide

Two static sites in `deploy/sites/`, served by Caddy itself on their own
names (`STATUS_DOMAIN`, `API_DOMAIN`), not by Frog. That is the point of the
status page: when Frog is down, Caddy still serves it and its request for
`/status.json` fails, which it shows as Frog being down.

`/status.json` (`routes/meta.rs`) is public like `/healthz` and only reads
`state.uptime`, which the `uptime` job fills every five minutes
(`uptime.rs`): one keyless request to TMDB, AniList, TVmaze, Open Library and
Wikidata each, anything below 500 counting as up (Metron by its
`robots.txt`: see CLAUDE.md), and Oracle's public
status feed. A day of checks is kept in memory; a restart forgets it. These
probes are the one place a provider is reached without its client, on
purpose: they read no data and carry no key.

The API guide's route list (`deploy/sites/api/routes.json`) is written by
`scripts/api-guide.mjs` from the router and each handler's `///` comment and
extractors, and `frontend/tests/api-guide.test.mjs` fails when it is out of
date. `node scripts/preview-sites.mjs` serves both the way Caddy does.

### Why SQLite and not Postgres

The working set is a few people's watch histories. Postgres would add a
container, a connection string to get wrong and a backup story. SQLite in
WAL mode handles the worker and the HTTP handlers concurrently, and a backup
is one file.

---

## Backend

`backend/`, Rust 2021, axum 0.8 + sqlx 0.9 + tokio.

The layers, from the outside in. A layer may use the ones below it, never
the ones above.

| Layer       | Modules                                                                                                                                                                                                                                                                                                     | Does                                                                                                                                                                                                                      |
| ----------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| HTTP        | `routes/*`                                                                                                                                                                                                                                                                                                  | Parse and check the request, name the account (`Auth`, `AdminAuth`), call the layer below, shape the answer.                                                                                                              |
| Domain      | `catalog`, `transfer`, `anilist`, `adaptations`, `accolades`, `bookshelf`, `badges`, `extension`, `release`, `airtime`, `airing`, `announce`, `reset`, `activity`, `taste`, `franchise`, `watch_order`, `bulk`, `push`, `jobs`, `home`, `stats`, `shelves`, `timeline`, `profiles`, `two_factor`, `volumes` | Decisions and workflows: which title a provider id names, what an import means, who wins a sync, when an episode is out, what a show's status is, what to tell whom and when.                                             |
| Persistence | `catalog`, `store`, `anilist::records`, `images`, `db`, `account`, `admin`, `signup`, `follows`, `prefs`, `studios`                                                                                                                                                                                         | Reads and writes. `catalog` owns the shared titles, episodes and provider ids; `store` owns one account's library; each domain may own its own tables (`anilist::records` owns `anilist_*`, `images` owns `image_cache`). |
| Providers   | `tmdb`, `tvmaze`, `hardcover`, `openlibrary`, `wikidata`, `anilist::client`, `anilist::media`                                                                                                                                                                                                               | Talking to other services, cached; nothing else calls them directly. `catalog::ensure` is how a provider's answer becomes a title.                                                                                        |
| Shared      | `auth`, `tokens`, `config`, `error`, `state`, `text`, `region`, `palette`, `throttle`, `totp`, `ops`, `mail`, `seo`, `prerender`, `indexnow`                                                                                                                                                                | Small and specific; no catch-all helpers module.                                                                                                                                                                          |

No route holds SQL. Each area's statements live in the module below it
(`account`, `admin`, `home`, `signup`, `follows`, `prefs`, `profiles`, `shelves`,
`stats`, `studios`, `timeline`, `two_factor`), or in `store` and `catalog`
when more than one area reads them. See CLAUDE.md for the rule.

| Module                                                                                                                                                                                                                                                                                                                                      | Responsibility                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `config`                                                                                                                                                                                                                                                                                                                                    | Reads the environment once. A missing TMDB key is a warning, not a crash, so you can still reach the UI and be told what is wrong.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `db`                                                                                                                                                                                                                                                                                                                                        | Pool setup, WAL, busy timeout, migrations embedded in the binary, the line-ending fix that lets a database move between Windows and the server, and the one table rebuild SQLite cannot do inside a migration (`rebuild_title`). Sets the schema generation (`SCHEMA_GENERATION`, SQLite's `user_version`) that tells `deploy/update.sh` when the previous image can no longer run on the database.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `auth`                                                                                                                                                                                                                                                                                                                                      | Argon2 password hashing, session tokens, roles, the `Auth` and `AdminAuth` extractors.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `tmdb`                                                                                                                                                                                                                                                                                                                                      | HTTP client, response cache, the curated mapping from TMDB's JSON to what a screen draws (`models`), and what a page says about the title itself (`facts`: original name, language, countries, networks, money, outward links).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `catalog`                                                                                                                                                                                                                                                                                                                                   | Frog's titles and their provider ids (`title_external`): finding a title by any provider's id, making or refreshing one from a provider, episodes, credits, where a title comes from and its language (`origin`, `store_origin`), poster colour. `load` opens a stored title and says what it gives: a detail marked `only_kept` is only what Frog stored, because TMDB could not be reached; `load_answered` refuses one, so a backfill never marks a title done from nothing.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `store`                                                                                                                                                                                                                                                                                                                                     | One account's library, in four files (`store/`: `mod` the library, `people` who may be shown to whom, `records` an entry whole for undo and backups, `merge` moving data between titles): entries, the filtered list and what its filters offer (`LibraryFilter`, on one `Shelf`: films and shows, or manga and books), progress, "up next", a title's history (`history`: started, finished, rewatches), the days another place knows (`set_known_dates`, and `replace_known_dates`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| for AniList's, which win), who else has a title (`others_with`), emptying it, and moving one account's data between titles (`move_title_data`), or every account's at once when a copy is folded into its title (`merge_copy`). Removing a title takes its watches and episode notes with it, held in `EntryRecord` so undo puts them back. |
| `images`                                                                                                                                                                                                                                                                                                                                    | The picture cache in SQLite, and its budget.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `bulk`                                                                                                                                                                                                                                                                                                                                      | One action on many titles of a library, one request each, and the marking of aired episodes it shares with "Mark all watched" (`tick_aired`, `When`). Removing, changing a status or favouriting answers with what the titles held (`store::EntryRecord`), which is what undo sends back.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `activity`                                                                                                                                                                                                                                                                                                                                  | What everyone has been watching and reading, the viewer included, for Home's Activity row and the Activity page; a manga or book added, started or finished (`status_change`) is a card of its own. `summarise` adds up one person's watches on plain values, a card per title; `everything` pages through all of it, a title a day per card. Only the viewer (`store::myself`) and the accounts `store::shown_to` names, only dated watches of titles still in that library, and never notes.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `taste`                                                                                                                                                                                                                                                                                                                                     | How alike two people rate things, and two libraries side by side. `score` and `compare` are the decisions on plain values; `between` and `library_of` are the reads.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `keepers`                                                                                                                                                                                                                                                                                                                                   | Who on Frog keeps a title, is watching or reading it now and has finished it (`/t/{id}/keepers`), counting only confirmed, enabled accounts that show their library, never a private entry; and a show's episode scores by season with the viewer's watched ones (`/t/{id}/episode-scores`). Open to read, through `Viewer`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `franchise`                                                                                                                                                                                                                                                                                                                                 | A franchise across films and shows, read by `watch_order`'s gather: TMDB collections hold only films, so a show joins one by name (`franchise_of`, `belongs`), and a show page finds the collection named after it. A show of the same name must also be the films' kin (`kin`): their original language and, where both name one, a country in common (Dark is German, its namesake collection Japanese), no more than ten years before the first film, and animated only beside an animated film. That holds both ways: for shows added to a film's collection, and for the collection a show finds by its name.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `watch_order`                                                                                                                                                                                                                                                                                                                               | A title's place in its franchise, worked out by the worker and kept per franchise (`watch_order`, `watch_order_member`), never on a page view: the page reads what is kept and queues the title (`watch_order_due`). `gather` asks the providers, `decide` is pure and routes by kind: an anime walks AniList's relations alone (`relations`: PREQUEL/SEQUEL make the line, side stories, spin-offs, alternatives and character pieces hang off it, summaries are recaps, SOURCE edges are its source material, capped at 60 anime and 15 steps); a film or show reads its TMDB collection and Wikidata's follows/followed by, series and media franchise. A work based on or remade from a screen work is only related, never ordered, and a remake takes its own line out of the original's order (its series, and what of the franchise came after it); an anthology has no order; a universe (twelve or more titles under Wikidata's fictional universe or series; a TMDB keyword only proposes a title, which Wikidata must also place there) is a release order with a story thread for each title, by the characters it shares (a show's from its aggregate credits, recurring only). Manga and books are never in an order. `watch_order_override` corrects a bad result by hand and wins over everything; its `scope` holds one to a single universe (the Marvel Netflix and ABC shows are left out of the MCU that way). `build::for_page` adds the account's progress, and the title's page carries it (`watch_order` in its JSON), so the card draws with the page; `tests/watch_order.rs` runs recorded fixtures. |
| `release`                                                                                                                                                                                                                                                                                                                                   | When an episode counts as out, which of a day's episodes the calendar lists (`calendar_keeps`: a special airing beside a regular episode is its bonus, not a second entry), the status a show should have (`reconcile`), and whether Continue watching has anything to say about it (`continues`). For a title followed as a count, a manga's chapters, `set_count` moves the count and `counted_status` the status.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `transfer`                                                                                                                                                                                                                                                                                                                                  | Imports (matching, applying) and exports.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `anilist`                                                                                                                                                                                                                                                                                                                                   | AniList sign-in, and reading each account's list into its library. Read only.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `tvmaze`                                                                                                                                                                                                                                                                                                                                    | TVmaze's public API, no key: a show by TMDB's external ids (`/lookup/shows`), else a search by name, and its episodes' season, number, day and `airstamp` with the network's zone, in one call (`listing`), and a day's schedule for a country or for streaming (`schedule`). An empty `airtime` means no time of its own, whatever the stand-in `airstamp` says: the episode takes the show's `schedule.time` in its channel's zone, when there is one. Spaced to stay under 20 calls in 10 seconds; a 429 waits.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `openlibrary`                                                                                                                                                                                                                                                                                                                               | Open Library, read without a key: English works only (`is_english`, an English edition or a Latin name with no language listed), a work as a `SearchItem` in TMDB's shape (`as_item`) and as a page (`shape`), search by name, by name and author (`find`), and by ISBN or edition (`work_of_isbn`, `work_of_edition`). Answers are kept in the shared cache. One call a second, three with `FROG_CONTACT`, which goes in the User-Agent; 429 and server errors wait and try again. Covers go through the picture cache as `/openlibrary/{id}`. `subjects` turns its free-text subjects into Frog's genres. `openlibrary::index` keeps every work an answer held (`book_index`: the search document, the words it is found by, its readers) and reads the best read books ahead, a page a minute (`book_index_list` says how far); a search by name reads it first and asks Open Library behind it. A misspelt name is put right from the words the index knows (`index::spelled`: the nearest word by edit distance, the best read first). `openlibrary::series` keeps the series Wikidata (P179, with P1545 as the place) gives the books a search lists, and every book of them (`book_series`, `book_series_seen`), for series Open Library's own `series_name` leaves out; a series' name then lists its books, in order (`ranking::series_in_order`).                                                                                                                                                                                                                                                                    |
| `wikidata`                                                                                                                                                                                                                                                                                                                                  | Wikidata's SPARQL endpoint, no key: what a film or show was based on (P144 to an Open Library id, P648, or an AniList manga id, P8731) and what was made from a book or manga (its P4947 and P4983 TMDB ids). The series a book is part of (P179, with its books and their places), for `openlibrary::series`. One query a second, with Open Library's User-Agent.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `adaptations`                                                                                                                                                                                                                                                                                                                               | A book or manga and the films and shows made from it, both ways. Pairs are kept by provider id in `adaptation`, looked up at most once a month per title (`adaptation_checked`) from Wikidata, and for manga and anime from AniList's own relations: an anime's source is a SOURCE edge to a manga, or an ADAPTATION edge when its `source` says it came from writing, climbing PARENT and PREQUEL to a first season; a TMDB show reaches AniList through `anime_map` (`anilist::anilist_of`). A pair a member takes away is kept as `removed` so no provider brings it back; a member may link two titles by hand. Wikidata's source is read as Open Library knows it today: a merged work is followed to the work it became (`openlibrary::current_work`), a series stands by its first volume (P527 with its ordinal), and a work with no ids is found by its name and author; an edition that answers to none of those is dropped. A whole answer replaces the pairs Wikidata gave before (`forget`), and the other films and shows made from the same story come back as `also`. A migration (`202612141600_adaptations_again`) has every title looked up again once.                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `accolades`                                                                                                                                                                                                                                                                                                                                 | The awards a film, a show or a person won or was nominated for, from Wikidata (P166 and P1411, found by TMDB id: P4947, P4983, P4985), on a title with who it went to and on a person with the work it was for. Two small queries for a title, one for a person; `read` is pure and gathers Wikidata's several statements about one win into one line. An answer is kept a week in `tmdb_cache` (`accolades:…`), an empty one too. Named apart from `awards`, which is Frog's own badges.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `bookshelf`                                                                                                                                                                                                                                                                                                                                 | Whether an account's Bookshelf shows: it has a book, and they did not hide it (`app_setting` `bookshelf_hidden`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `brand`                                                                                                                                                                                                                                                                                                                                     | The product's name, slug and tagline from `brand.json` (compiled in by `build.rs` as `BRAND_*`), the User-Agent every outgoing request carries, and the instance's own addresses (`APP_URL`, `API_URL`, `STATUS_URL`, `CALENDAR_URL`) read once from the environment for `/api/health`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `airtime`                                                                                                                                                                                                                                                                                                                                   | When one of TMDB's episodes airs, its day and moment, nothing else: AniList's `airingSchedule` for anime (Animation from Japan), matched by the day in Japan (±1) through `anime_map`, else by number when only one airing answers; TVmaze for the rest and for what AniList cannot place, paired by name, day and number, surest first, one to one (`match_tvmaze`); an episode TVmaze has not listed yet takes the show's usual slot on that weekday (`usual_slot`, `air_source` 'slot'). Neither: TMDB's day, and pages say "time TBA". `airtime_show` keeps how each TMDB show is found, for good; a show not found gets a daily second chance from TVmaze's day schedules for its countries and streaming (`schedules_if_due`, `schedule_match`). `refresh_due` works every listed and tracked show out again every six hours and writes `air_date`, `air_at` and `air_source` on `episode` and `airing_episode`; TMDB refreshes leave a provider's day alone.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `airing`                                                                                                                                                                                                                                                                                                                                    | The Airing page. Once a day `refresh_list` reads TMDB's `/discover/tv` for every show with an episode from last week to four weeks ahead, uncached (`Tmdb::fetch`), and keeps the shows (`airing_show`) and those episodes (`airing_episode`); and `/discover/movie` for films released in `FROG_REGION` then, in cinemas or digital (`airing_film`, `film_release`). `day` reads one day for one viewer: an episode falls on its moment's day in the viewer's zone, else TMDB's day; one entry per show or film, most popular first, a page at a time, narrowed to shows, anime or films (`Kind`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `announce`                                                                                                                                                                                                                                                                                                                                  | Notifications: what is due for one account now (`due`), in its time zone (`app_setting` `time_zone`, reported by the browser), and what the notification says (`Announcement::payload`). An episode goes out at its `air_at`, else at midnight on its day, or when Frog learns of it (`episode.dated_at`) if TMDB listed it late; a film on its release day. Once each (`push_sent`, `push_sent_title`), on the Notifications page (`inbox`) and pushed to any subscribed browser.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `inbox`                                                                                                                                                                                                                                                                                                                                     | The Notifications page: what each account was told (`notification`), written where the decision to tell is made, so push and the page never disagree and nothing lands twice (`ref_key`). A removed notification stays as a hidden row (`removed_at`), so the same event is never written again and Undo can bring it back. Which kinds an account wants (`app_setting` `notify_kinds`, `Wants`) covers push and the page alike. Kept 90 days.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `recommend`                                                                                                                                                                                                                                                                                                                                 | A title one account suggests to another (`recommendation`): who may be chosen (profile on, still wanting them), sending (a repeat refreshes the one row and tells afresh), the recipient's For you list, and its answer (added, dismissed, or undone).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `together`                                                                                                                                                                                                                                                                                                                                  | Who a watch was with (`watch_with`, on the owner's own watches) and who a show is being watched with now (`watching_with`, named on every episode ticked from then on). The people named are told on their Notifications page, one line per show while they have not answered it (an answered line stays, and the next watch starts another), and choose: Add to my diary copies the watches into their own account, Not me takes their name off. Nothing is written into another account without them.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `push`                                                                                                                                                                                                                                                                                                                                      | Web Push: subscriptions and sending.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `jobs`                                                                                                                                                                                                                                                                                                                                      | The background worker: one table of jobs (`JOBS`), each on a task of its own that says how long to wait before it runs again, so a slow one never holds up another. Credits and origins are filled for older titles 25 at a time.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `ops`                                                                                                                                                                                                                                                                                                                                       | Reads what the deploy scripts recorded in `ops.jsonl`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `addon`                                                                                                                                                                                                                                                                                                                                     | The browser extension's signed Firefox build, fetched once per version from the release and served as an add-on so Firefox installs it from one click; only through an hour-long link Settings asks for, else on to the release page's copy.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `palette`                                                                                                                                                                                                                                                                                                                                   | Pulls an accent colour out of a poster.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `text`                                                                                                                                                                                                                                                                                                                                      | Case and accent folding for search.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `sift`                                                                                                                                                                                                                                                                                                                                      | What a search leaves out (`keep`, on one result and the words typed): no picture, pornography, and for a title hardly anyone has rated, uploads and home videos. `adult` is the part every list uses: search, credits, related titles and Frog's own catalogue.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `literature`                                                                                                                                                                                                                                                                                                                                | What a book search lists. `judge` says of one book (a plain `Book`: names, authors, subjects, publishers, form, readers, editions) whether it is literature and if not why: not a book, activity, companion, test preparation, textbook, proceedings, government, catalog, periodical, manga, filler, unread. `screen` applies it to a list, never taking what is on the bookshelf, and keeps one card per work. Pure, with the reason for every rule in its own docs; tested on recorded provider answers (`tests/literature.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `hardcover::forms`, `metron`                                                                                                                                                                                                                                                                                                                | `forms` keeps Hardcover's comics and manga out of Books: `BOOKS_ONLY` and `DRAWN_ONLY` are the two filters a book search sends together, `kind` reads one hit (names, genres, category, roles, audiobook) as comic, manga or prose, `issue_named` and `drawn_credits` catch single issues and drawn books. `metron` is the comics provider: `Pace` (20 calls a minute, 5,000 a day), a search by series (`search_listed`), a series (`detail`), its issues (`page_issues`) and its universe's series in order (`page_universe`); `metron::shape` turns Metron's JSON into cards, a detail, issues and an order, pure and tested. Tests: `tests/volumes.rs`, the unit tests in both.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `volumes`, `wikipedia`                                                                                                                                                                                                                                                                                                                      | A manga's volumes, each with its own cover (`/t/{id}/volumes`), from Hardcover's series: `choose` picks the series named like the manga or one of its printings (pure), `sets` lists one book for each place (`hardcover::places`), `of` runs the lookup on a task of its own and answers `pending` after 1.5 s. `tick` marks one read or not, `follow` chooses the printing, `gather_strays` merges volumes kept as books into their manga, `gather_doubles` whatever else AniList has too (`anilist::theirs`). `volumes::holds` (pure) is which volumes a deluxe or omnibus holds. `volumes::covers` keeps each volume's cover (`volume_cover`) and picks the one its reader is on as a list is read. `wikipedia` reads which chapters each volume holds: `lists` (pure, wikitext in, volumes out), `records` (`manga_volume`, `manga_edition`, `manga_volume_check`). Open to read, through `Viewer`; empty without Hardcover's key. Tests: `tests/volumes.rs`. A comic's are `volumes::comics`: Metron's paperbacks (`metron::collected`), then Hardcover's series, then Open Library for a printing with holes, each volume with the issues it holds A light novel (`title.light_novel`, of kind `manga`) takes the series Hardcover names so.                                                                                                                                                                                                                                                                                                                                                                            |
| `comics`, `metron::index`                                                                                                                                                                                                                                                                                                                   | The Comics tab. `metron::index` keeps every series Metron lists (`comic_series`, `comic_series_list`), read ahead by the worker, answers a search from it and joins a series another carries on. `comics` adds Hardcover's graphic novels where Metron has nothing, and `popular` is the list before anything is typed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `older_books`, `turns`, `hardcover::pace`                                                                                                                                                                                                                                                                                                   | `older_books` moves a book kept from Open Library to its Hardcover book by ISBN, the title staying itself. `turns` keeps one question to a provider at a time for each thing asked. `hardcover::pace` keeps what nobody waits on from using up Hardcover's calls.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `timing`                                                                                                                                                                                                                                                                                                                                    | Server-Timing: `Timed::timed` in place of `send` records each provider call for the request under way (a task-local), and the middleware writes `app` and one entry per provider on every response. Calls of a second or more are logged.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `quality`                                                                                                                                                                                                                                                                                                                                   | Whether a title is worth listing: one pure `judge` over what a provider says (runtime, keywords, show type, votes for TMDB; a cover and a form for AniList; a cover and an author for books), each source by its own rules (`docs/RULES.md`), thresholds in `backend/quality.json`. Stored per title (`title.quality_tier`; the rules alone decide) and applied to every list through `routes::search::listed` after the library is marked, so a title in someone's library always stays theirs. Folds `sift`'s rules in. Also one card per title (`one_each`) and manga volumes out of Books.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |

| `spelling` | A misspelt film, show, anime or manga: the best known names of TMDB and AniList read ahead into `known_name` (`known_name_list` says how far each list is), and the nearest whole name to what was typed. |
| `ranking` | One measure for every search result (`score`): the name, a typed year, how known it is at its source on a shared scale, its kind, its picture. Each search route marks its items with it (`SearchItem.rank`) and the page merges TMDB's, AniList's and Open Library's lists into one by that number (`lib/search-merge.ts`). Pure. |
| `clock` | One way to write a moment: `YYYY-MM-DDTHH:MM:SSZ` (`Stamp::stamp`, `clock::now`). Text comparisons between moments rely on every writer using it, triggers and imports included. |
| `genres` | One genre vocabulary: TV's combined genres (Sci-Fi & Fantasy, Action & Adventure, War & Politics, Kids) mapped onto the film ones, for Stats, profiles, filters and shelves alike. |
| `reset` | Password reset links: emailed by Forgot password for an hour, or the owner's from the shell for a day; single-use, one per account, stored as a hash. A change to the account's password or role withdraws its link. |
| `throttle` | Counts failed attempts in memory. Keys are fixed-size hashes, a refused request stores nothing, the worker sweeps what has expired, and the map has a ceiling. |
| `account` | One account's own settings: name, password, devices, profile fields and uploaded pictures. |
| `admin` | Administration's reads and writes: every account, roles, switching off, deleting, and how big the instance is. Who may act on whom stays in `routes::admin`. |
| `signup` | Open sign-up: reserved names, throwaway domains, Turnstile, and the confirmation link (made, opened once, swept after an hour). |
| `follows` | Who follows whom: follow, unfollow, both ways, asking and accepting, and the counts on a profile. |
| `prefs` | Each account's preferences blob (`app_setting` `preferences`). |
| `two_factor` | Authenticator secrets and recovery codes: turning it on and off, and `second_factor_ok` at sign-in. |
| `profiles` | What a profile shows of one account, to whoever `visible` lets see it: cards, ratings, figures, pictures. |
| `badges` | Badges an administrator makes and gives out. `badge` is shared, like a title, and holds the finished pictures (1024 and 128 px PNGs, made round in the browser), the original upload as pixels, and the editor's settings; `badge_award` is personal: who holds it, who gave it, whether it shows and where. The checks (`check_picture`, `check_name`) are plain functions. Pictures are served through the holder's profile (`routes::profiles::badge_image`), so only someone who may see that profile can load one. `shown` is only whether it stands beside the name. `condition` (JSON, `awards::custom`) lets a badge made here be earned on its own at a count; without one it is given by hand. |
| `awards` | Badges Frog gives on its own, from `backend/badges/catalogue.json`. Totals count every watch; moments count only watches recorded as they happened (`eligible`: pure rules on when and how a watch was recorded, its pace, and library-update days). `facts` reads one account, `rules` decides every badge as plain functions, `give` awards, takes back within a day and notifies once per run, `custom` decides the conditions of badges made here from the same counts, `art` draws the pictures from the SVGs on request. The worker runs each account when what it counts changes or its day turns over. `rules` also says how far along each counted badge is (`Tally.progress`), which `awards::progress` works out on request for a profile's Badges tab (`/api/profiles/{name}/badges`): the badges held, then every automatic one still to come, with progress for the holder only. Pictures of badges still to come are served to anyone signed in (`/api/badges/{id}/{size}`), automatic ones only. |
| `events` | Countdowns to films' releases, made from TMDB's films in cinemas and coming to them. `mod` decides as plain functions: zero (midnight where each person is, or a pinned moment), how long a film stays (while in cinemas, 7 to 90 days), when an event is over everywhere, the milestones, the days a badge can be earned, slugs. `auto` reads TMDB's two lists every six hours and picks the most popular (`pick`, pure); `make::automatic` reads the day a film opens and writes the event; `records` owns `event`, `event_state`, `event_hidden` and `event_seen`, and the account's switch that hides every event; `badge` draws the Opening Night badge from the poster; `sync` (the worker, every minute) checks days, tells each account once per milestone through `inbox::tell`, deletes an event two days after it is over and its badge when nobody holds it; `view` shapes Home's carousel (most popular first), `/events` and an event's page. `awards::events` gives Opening Night from an `eligible` watch while the film is in cinemas. |
| `shelves` | Shelves: hand-picked lists, watchlists and smart shelves (`Rules`, `evaluate`), their summaries, and every statement on `shelf` and `shelf_item`. |
| `timeline` | The calendar and the diary for one account, and moving a diary day (`redate`). |
| `stats` | What Stats counts, all time or one year, through one `Scope`; the manga half; and `narrow`, the days, streaks and people under a pick; `rewind`, a year or one month of it, with its months (`/api/stats/rewind?year=&month=`, Stats' "in review"). `streaks` is shared with profiles. |
| `digest` | Your week (`digest:{user}:{monday}`): on Monday from 09:00 in the account's zone, once, what the account watched last week: episodes, films, chapters, its time and its most watched title. Nobody else's watching. Off in Settings → Account → Notifications (`Wants::digest`). |
| `home` | Home in one request (continuing, waiting, this week, recent, favourites, shelves, and the recommendations the hero turns through, with which row its title came from), "Because you watched", and the trending titles the hero features (`featured`: TMDB's trending week, minus the library, made Frog titles; its own request because a new pick needs TMDB). |
| `studios` | Studios credited on titles Frog holds, and the TMDB logo of a studio AniList names (`studio_match`). |
| `routes` | One module per area. |

### Personal tokens

The browser extension signs in with a token made in Settings → Connections
(`tokens`): 256 random bits with a `frog_` prefix, shown once, stored as its
SHA-256 in `api_token` with when it was last used. `TokenAuth` is the only
extractor that reads `Authorization: Bearer`, and only the four `/api/ext`
routes and `/v1` take it; `Auth` answers a bearer token with 403, so a token
can never reach settings, the account, two-factor or administration. Wrong
tokens count against the caller's address (`AppState::token_failures`).

`/v1` (`routes/v1.rs`) is the API for people's own programs, the one the API
guide documents: the extension's four handlers again, the library a page at
a time and a title's page, with CORS open to any origin since a token sends
no cookie. `scripts/api-guide.mjs` writes the guide's `routes.json` and
`routes/openapi.json`, served at `/v1/openapi.json`, from the router itself;
`tests/api-guide.test.mjs` fails when either is stale. `/api/ext` stays for
the extension.

`extension` resolves what a page shows into one of Frog's titles, with a
confidence: exact from Frog's id (a learned site rule), TMDB's or IMDb's;
likely or a guess from a name, scored on the name, the year and the kind. An
episode counted from the start of the show is placed with
`anilist::locate`, as the AniList sync places one. A log is the title page's
own tick (`store::add_watch`, then `release::after_watch`), recorded in
`extension_log` so the same episode from the same token within six hours is
one watch and undo takes back exactly that watch, and the title's place in the
library with it.

### The calendar feed

`feed` gives an account an address any calendar app can subscribe to
(`/api/feed/{code}.ics`, made in Settings → Connections): the Calendar's own
reading (`timeline::calendar`, so `release::FOLLOWED` and films on the
watchlist) from two weeks back to three months ahead, as iCalendar.
`feed::render` is pure: an episode with a moment starts then for half an
hour, one with a day alone fills the day, and each event's UID is the
title and episode, so a moved episode moves rather than doubling. The code
is 128 random bits kept as its SHA-256 in `calendar_feed`, one per account;
a new address replaces the old at once. Asking with a code is counted like
any visitor (`Viewer`), so guessing runs into the same limit.

### Sessions and accounts

A session token is 32 random bytes. Only its SHA-256 is stored, so a stolen
database file does not hand over live sessions. The cookie is `HttpOnly`,
`SameSite=Lax`, and `Secure` when `FROG_SECURE_COOKIES=1` (set that whenever
something in front terminates TLS, which Caddy does on the deployed site).

The first account is the owner, made from `FROG_ADMIN_USERNAME` /
`FROG_ADMIN_PASSWORD` at boot or from the setup screen, which refuses once
any account exists. Everyone after that signs up (`POST /api/auth/signup`)
with a name, an email and a password: five sign-ups an hour per address,
Cloudflare Turnstile when its keys are set, reserved names and throwaway
domains refused. With a mail relay (`mail`, `SMTP_URL`) the address is
confirmed by a link (`signup`, `email_verification`), and until then the
account is out of everyone else's sight. A confirmed address signs in as
well as the name does. With a relay every account owes a confirmed address
(`signup::hold`): one without, from before sign-up opened or made at setup,
or still waiting on its link, may read but not change anything. `Auth` and
`Viewer` refuse its writes; `AnyAuth`, for giving an address or sending its
link again, does not, and the app shows a sheet it cannot close
(`ConfirmEmail.svelte`). Without a relay nothing is held.

Reading what exists needs no account. Those routes take `Viewer` (an account
or nobody), which holds a visitor to 120 requests a minute per address, and
pictures take `Glance`, which counts them apart. Whose watching you see is
whom you follow (`follows`, `follow`); recommending needs both ways.
`privacy` keeps the rest of what an account holds back: a library entry
marked `private` leaves Activity, the profile, the taste match and
"watched with"; `activity_shares` names which kinds make activity; `block`
hides two accounts from each other (inside `profiles::SEES`, so every
reader follows it) and `mute` quiets one in the muter's Activity. A
`report` goes to every moderator and administrator as a notification and to
Administration → Reports, where it can be acted on (`admin::warn`, clear the
profile, switch off).

`auth::Role` has four steps: member, moderator, administrator, owner. A
moderator (`ModAuth`) has People and Reports and may act on members only;
everything else in Administration is `AdminAuth`'s. `admin_log` notes what
each of them did, `site_notice` holds the one line over every page (in
`/api/auth/status` and `/api/notifications/unread`), and `sign_up_blocks` the
domains and network addresses no account may be made from.
`seo` writes each page's head into `index.html` (title, description,
picture, JSON-LD for a title) and answers `robots.txt` and `/sitemap.xml`
when `APP_URL` is set. An address no page draws (`seo::PAGES_DRAWN`, checked
against `frontend/src/routes` by a test), or a title that does not exist, is
answered 404 with noindex; a title's canonical address is `/t/{id}` whichever
address opened it, and a provider's address answers 301 to it. The worker
writes the sitemap ahead (`AppState.sitemap`), with the day a title's words
or pictures last changed (`title.page_changed_at`). `prerender` writes the
main content of a title, a person, a studio, a
visitor's front page and Calendar into the same HTML, as plain markup with
real links, for crawlers that do not run scripts; the layout removes it as
the app starts. A title's page also arrives with its backdrop drawn under
the waiting mark (`seo::title_backdrop`), which the page's hero takes over
(`lib/held.ts`). `indexnow` tells search engines which titles are new or
changed: `catalog` notes them, the worker sends them together every five
minutes, and only in production (`INDEXNOW_KEY` and a live `APP_URL`).

Every error under `/api` is JSON, `{"error": "…"}`: an unknown path is
`no_such_api`, and `json_errors` rewrites what axum's own extractors refuse
(a body that does not parse, a path id that is not a number, a missing
Content-Type) in plain words, so the API guide's promise holds.

Someone who forgets a password gets a single-use link (`/reset?code=…`): by
email from Forgot password on sign-in when a mail relay is set up
(`POST /api/auth/forgot`, `reset::mailable` and `reset::issue_mailed`, an hour,
only to a confirmed address of an account that is not switched off). No
administrator can make one for someone else. Forgot password
answers the same whether or not a name matches, sends from a task of its own so
its timing says nothing either, and is limited per address and per account. `POST
/api/auth/reset` is public on purpose, since its user cannot sign in: the code is
128 random bits, only its hash is stored, attempts are throttled by address, and
every bad code gets one answer after the same password work. The owner has nobody
above them, so `frog owner-reset-link`, run on the server, makes theirs.
A rename goes through `Auth` and the current password; nothing is keyed by a
name, so only the addresses built from it change.

A new username takes 2 to 20 characters, counted as a person counts them, so a
flag or a family emoji is one. Sign-in never
applies that limit, because accounts older than it may have longer names; it
only refuses names past 256 characters, which it answers like a wrong password
without storing anything. An unknown name does the same password work as a real
one (`auth::spend_password_work`), so the time an answer takes does not say
which names exist, and it counts towards the same throttle for the same reason.

### The TMDB cache is the offline story

Every TMDB request is keyed by path plus query and stored in `tmdb_cache` with
a TTL that matches how fast that data actually changes. The body is gzipped
JSON (`tmdb::pack`), four to five times smaller than the text it replaced;
rows written as text before still read, and the worker packs them a batch
per tick (`tmdb::pack_older`). AniList's cached answers share the table and
the packing.

| Endpoint            | Fresh for |
| ------------------- | --------- |
| search              | 1 hour    |
| movie details       | 7 days    |
| tv details, seasons | 12 hours  |
| person              | 7 days    |
| trending            | 6 hours   |

When TMDB is unreachable or returns an error, Frog serves the stale row rather
than an error page. A title you have opened once keeps working on a train.
Rows more than 30 days past their expiry are pruned by the worker.

### Images never hotlink

`/img/{size}/{path}` fetches from `image.tmdb.org` (and, for AniList-only
titles, AniList's and Crunchyroll's image hosts) once and stores the bytes in
SQLite (`crate::images`). The service worker can cache posters for offline,
canvas reads are same-origin, and a second viewing costs the provider
nothing. Sizes are allowlisted so the endpoint cannot become an open image
relay.

The cache is held to a budget, `FROG_IMAGE_CACHE_MB` (512 by default). Every
worker tick drops pictures nobody has looked at for 180 days, then, while it
is over budget, the least recently served until it is under nine tenths of
it. A picture is marked as served at most once a day, and a dropped one is
simply fetched again the next time a page wants it. Only `image_cache` rows
are ever deleted; SQLite reuses the freed pages, so the file does not
shrink. A library of a few hundred titles takes roughly 0.5 MB a title
across poster, backdrop and stills.

### Poster-driven colour

When a title is first fetched, the backend pulls its `w92` poster, quantises it
into 4×4×4 RGB buckets, and scores each bucket by population **and** saturation,
ignoring near-black, near-white and grey. Averaging a poster always produces
mud; this picks the colour a person would actually name. The three resulting
hexes are stored on the row, so the page paints tinted on first render with no
flash and no client-side work.

### Data model

```
app_user ── session, recovery_code, password_reset, app_setting,
            email_verification, follow (one way, to another account),
            follow_request (asked, not yet answered),
            block, mute (each to another account), report (about another),
            admin_action (what they did, or was done to them; either may go),
            user_image, push_subscription, push_sent, push_sent_title,
            notification (the Notifications page, per account),
            recommendation (from one account to another, about a title),
            badge_award ── badge (shared: name, pictures, editor settings, rule)
            api_token ── extension_log (what the extension logged, for undo)
            calendar_feed (one private feed address, as a hash)

title (shared catalog; id is Frog's own) ──┬── episode ──┬── episode_state  (notes, per account)
  kind (film, show, manga, book), metadata,│             └── watch_event    (the diary, per account)
                                           │                    └── watch_with (who it was with)
                                           ├── watching_with (per account: who a show is watched with)
  merged_into                              ├── library_entry ── chapter_read  (a manga's or book's reads)
                                           ├── title_external (TMDB / AniList / IMDb / Hardcover / Open Library / ISBN ids; one primary)
                                           ├── library_entry (per account: status, rating, …)
                                           ├── season_rating (per account, per season or part)
                                           ├── shelf_item ── shelf (per account)
                                           └── title_person (credits, shared)

anilist_link · anilist_oauth · anilist_entry      per account
anime_map · anilist_media · anilist_chain         shared AniList knowledge
airtime_show                                      shared: a TMDB show's AniList and TVmaze ids
airing_show ── airing_episode · airing_film       shared: the Airing page's week, by TMDB id
airing_state                                      shared: when that list was last built
tmdb_cache · image_cache                          shared caches
adaptation · adaptation_checked                   shared: which book or manga a film or show was made from
book_index · book_index_list                      shared: Open Library works a search answers from, and how far they are read ahead
comic_series · comic_series_list                  shared: every comic series Metron lists, and how far its lists are read
manga_volume · manga_edition · manga_volume_check shared: the chapters each volume holds, by printing, and when it was read
volume_read                                       per account: volumes ticked by hand, where no list gives their chapters
book_series · book_series_seen                    shared: the series Wikidata gives books, and when each book was asked about
watch_order ── watch_order_member      shared: a franchise's order (JSON) and which titles are in it
watch_order_due · watch_order_override shared: titles to work out next; corrections by hand
title_merge                                       per account: every move between titles
status_change                                     per account: each status change, by trigger
```

Decisions worth naming:

- **Frog owns its catalog.** A title is Frog's row and Frog's id; TMDB,
  AniList and IMDb ids are kept beside it in `title_external`, one provider
  id to one title, one primary provider per title. Personal rows point at
  Frog's ids only. Pages and the API address titles as `/t/{id}`; a
  provider's address (`/title/tv/1399`, `/title/anilist/21`) opens a title
  and moves to its own. [docs/CATALOG-IDENTITY.md](docs/CATALOG-IDENTITY.md)
  has the rules for merges and providers that lose a title.
- **Watches and opinions are separate.** `watch_event` is append-only
  history; notes live in `episode_state`, ratings in `library_entry` (films
  and whole shows) and `season_rating` (a season, or an AniList part of
  one). Rewatching does not clobber an opinion. Episodes are not rated.
- **Ratings are always 0–100 internally.** The score format (100 point, 10
  point decimal, 10 point, 5 stars, 3 smileys) is a display concern only, so
  switching it never rewrites or rounds data.
- **Watches carry a source** (`manual`, `import`, `anilist`). Only a
  source's own watches are ever taken back by it. AniList's first sync of
  an entry is a backlog and leaves its watches undated; what it moves on
  after that is dated to the sync, so it reaches the diary and Activity.
- **Watches also say when and how they were recorded** (`logged_at`,
  `logged_how`: tick, extension, anilist, together, bulk, import,
  anilist_first, unknown), on `watch_event` and `chapter_read`. A trigger
  fills both from the source for writers that say nothing; marking many at
  once, a copy from someone else's watch and undo set them themselves.
  Badges about a moment read them (`awards::eligible`); rows from before
  they existed stay NULL and count for totals only.
- **An episode keeps TMDB's word for it** (`episode.episode_type`,
  `airing_episode.episode_type`): `finale` or `mid_season`, nothing else. A
  premiere needs none, being a season's first episode; the frontend words
  both (`lib/episode-mark.ts`) on a show's page, in the Calendar and on
  Airing.
- **Manga are AniList's titles.** Kind `manga`, primary provider AniList,
  never on TMDB. Chapters stand in `episode_count`, volumes in
  `season_count`, and how far in someone is is a count
  (`library_entry.progress`) rather than ticked episodes, as for an
  AniList-only show with no episode list (`store::is_counted`). What was
  read on which day is `chapter_read`, a row per chapter owned by the
  library entry: the diary, Activity, Home's Continue reading and the Manga half
  of Stats read it beside `watch_event`, never in place of it, so no film or
  episode figure ever counts a chapter.
- **Books are Open Library's works, in English.** Kind `book`, primary
  provider `openlibrary` (`OL82563W` kept as the work), with an English
  edition's ISBNs as aliases so an import finds it. `title.pages` is Open
  Library's median page count. Chapters are counted the way a manga's are,
  but Open Library knows none, so `episode_count` is set by a reader on the
  page (`PUT /api/t/{id}/chapters`) for everyone. Books stay out of the
  library and every film-and-show figure: the library list leaves them out
  unless asked for `kind=book`, which is the Bookshelf, and Stats counts
  them in a Books half of their own.

- **Events are rows the worker writes.** `event` holds the title, the day
  it opens here, TMDB's popularity, when TMDB last listed it in cinemas,
  On or Off, a pinned moment, and `removed` for one an administrator took
  away (kept so it is not made again). The worker deletes an event two
  days after it is over (`events::ends`). Its badge is a `badge` row (rule
  `event.{slug}.opening`) with its pictures kept, so it outlives the
  event, but only while someone holds it. `event_state` is when TMDB's
  lists were last read. `event_hidden` and `event_seen` are personal (a
  hidden event is off Home and silent; seen means the confetti has played
  for that account, on any device).

Specials (season 0) never count towards completion. Marking a season watched
only adds rows for episodes with no watch yet, so it cannot silently inflate
your rewatch counts.

---

## Frontend

`frontend/`, SvelteKit 3 + Svelte 5 runes, built with `adapter-static` as a
pure SPA. The Rust server owns routing and falls back to `index.html`.

- **Filters live in the address.** Search and Library keep theirs there with a
  shallow navigation, so Back and a shared link land on the same list. A
  shallow address is in `page.shallow`, not `page.url`: read it through
  `lib/address.ts`.
- **One library page, two owners.** `LibraryBrowser` is your Library, and read
  only, in pages, someone else's (`/people/{name}/library`). The second is served
  as `store::SharedItem`, a type with no notes in it, so a new field on an entry
  stays private until someone names it there. Your own is read whole and
  filtered in the browser by `lib/library-filter.ts`, which mirrors the
  server's rules and is tested against them.
- **Links go by Frog's id.** `lib/titles.ts` (`titleHref`, `titleKey`) is
  the one place that decides a title's address: `/t/{id}` once Frog has it,
  the provider's address for a search result it does not.
- **Routes are pages, components are parts.** A route composes; a part with
  its own state and purpose is a component in `src/lib/components/`
  (Settings' groups are in `src/lib/components/settings/`). Shared logic is
  a module in `src/lib/`.
- **Design tokens in `app.css`.** Every colour, radius and spacing step is a
  custom property. Frog is drawn as glass: translucent panes over a light that
  sits fixed behind the page (`body::before`, built from three glows). Every
  appearance (Glass, the default, Glass Light, Dark, Light) is only a token
  set over the same components; the token contract is at the top of
  `app.css`. A glow chosen in Appearance (`lib/glow.ts`) writes the three
  `--room` glows onto the root over any theme's own; themes taken out are
  moved to their nearest when settings load (`glow::moveTheme`); a glow of
  one's own (`custom`, `glowColour`) is the chosen colour with its hue turned
  a little each way (`glow::family`). Panes (`--bg-elev`) are translucent and never
  blurred, since only the light is behind them and a blur would hold the fixed
  menus inside them (Select) to their box. Transparency (Settings →
  Appearance, `clear`, 0 to 100) makes the glass clearer than the theme has
  it: `glow::clearer` mixes the theme's own `--bg-elev`, `--bg-elev-2` and
  `--bg-bar` with nothing, down to a quarter, written inline on the root.
  A noise grain over the glass (acrylic) shipped to staging on 2026-12-14
  and was taken out the same day: the owners want plain glass. Anything that opens over the
  page uses `--bg-float`, which is solid, so a menu never shows what is under
  its words. Only the two bars are frosted (`--frost`): a blurred pane makes
  the browser draw again whatever scrolls under it. Each theme names its tone
  (`THEMES` in `settings.svelte.ts`), set as `data-tone` on the root for the
  few rules that differ between light and dark. A title page overrides
  `--accent` locally from its poster, and a profile from its owner's colour.
  Settings saved with the old theme editor's `customTheme` and `savedThemes`
  still load; `RETIRED` in `settings.svelte.ts` leaves them out.
- **Shared primitives in `app.css`.** `.btn`, `.chip`/`.chips` (toggles that
  wrap), `.segmented` (one of a few, the chosen child `.on`), `.toggle-switch`,
  `.card` (a pane), `.list-pane` (rows in one pane with hairlines between),
  `.sticky-head` and `.page-head`. A page reaches for these before writing its
  own; what is only that page's stays in its component.
- **A long word cannot widen a page.** `app.css` sets `overflow-wrap: anywhere`
  on `body`, so a name with no spaces wraps wherever it lands, in flex and grid
  rows too. Rows of Frog's own words opt out where they would stack letters.
- **Fonts and icons are bundled.** Fontsource packages and Phosphor paths
  inlined in `Icon.svelte`, each as [regular, filled] with the Phosphor name
  over it; nothing is fetched from a CDN at runtime. Frog's own face asks for
  Apple's system face first, which only Apple devices have, then Inter.
- **View Transitions.** Cross-route fades plus a real shared-element morph: a
  poster in the library grid carries `view-transition-name`, and the same name
  lands on the hero poster of the title page.
- **Back closes what is on top.** Menus, sheets, dialogs and the command
  palette call `backCloses` (`lib/layers.svelte.ts`), which holds a
  `CloseWatcher` while the layer is open: Back on Android and Esc close the
  newest one. It never adds history steps — those raced the shallow
  navigations that keep Library's and Search's filters in the address.
- **Menus stay on screen.** `use:onScreen` (`lib/onscreen.ts`) nudges a
  dropdown back inside the window on a computer; on a phone `Select` and
  `Rating` draw as a sheet from the bottom over a scrim.
- **One context menu.** A right-click, or a hold on a touch screen, opens
  the menu in `ContextMenu.svelte`, mounted once in the layout and driven by
  `lib/menu.svelte.ts` (`use:contextMenu={source}` on the card). What a title
  or a shelf offers is built in `lib/menus.ts`, so a card in Library, on a
  shelf, on Home or in Search offers the same things in the same words; a
  page only says where the card is and what to read again afterwards. The
  actions reuse the bulk endpoint Library's edit bar uses, so each one comes
  with its undo.
- **Pip.** `Mascot.svelte` is the mascot as a whole frog on a lily pad: one
  inline SVG, posed by a class (`idle`, `lost`, `asleep`, `searching`,
  `happy`, `wave`, `dizzy`, `hop`) and dressed by the mascot chosen in
  Settings. It holds still when animations are off, or when the system asks
  for reduced motion. `Empty` picks a pose from its `art` (asleep for
  nothing yet, searching for nothing found, happy for all done, lost for a
  page that is not there, dizzy for a failure, waving on an empty Home);
  `Spinner` and the pull to refresh hop; sign-in and the welcome wave;
  `toasts.cheer` puts a jumping Pip beside the message when a show's last
  episode or a manga's last chapter goes in.
- **Profiles are tabs.** `ProfileShell` loads a profile once and draws
  `ProfileHeader` over each tab: Overview, Library (`LibraryBrowser` with
  `embedded`), Ratings and Compare.
  A profile's colour (`app_user.profile_color` and `profile_shade`, two
  names the server checks against `profiles::COLOURS`) is applied by
  `ProfileShell` as `--accent`, `--accent-ink` and `--accent-soft` on the
  page's own root, never on the theme. The values live only in
  `lib/profile-colours.ts`, one for the light themes and one for the dark,
  and `tests/profile-colours.test.mjs` holds every pair to 4.5:1.
  A banner goes across the top: `banner_height` (short, tall, full) sits
  beside `banner_top_position`, which follows `banner_position` until it is
  chosen. `app_user.banner_layout` is retired and read by nothing: it held
  "vertical" for a banner as a column, which is gone, so those profiles
  show theirs across the top.
- **An event on Home is one title in the hero.** `HomeCarousel` shows it
  among the others with its countdown, turns at zero by the
  browser's clock, and plays `Confetti` (a canvas over the hero alone, about
  three seconds) once per account. `lib/events.ts` holds the words and
  numbers, pure and tested.
- **Badges are finished in the browser.** `BadgeEditor` (Administration →
  Badges, `/admin/badges`) reads an upload with `lib/badge.ts`: an SVG is drawn to 2048 px and
  only its pixels go further; an animated file gives its first frame. The
  person crops under a round frame, and `lib/badge-fill.ts` takes the
  background out: a flood fill from the border and any spot tapped, never
  machine learning, comparing colours in Oklab so a pastel is not taken for
  white. Its strength starts from the border's own grain
  (`suggestTolerance`). The pixels along the cut are unmixed: each one's
  coverage is read from where its colour falls between the background and the
  picture's colour just inside, and the background is taken out of it, so a
  cut-out keeps no pale fringe; the walk inwards stops at plain picture, so
  white inside a letter is never touched. Gaps narrower than the seal are
  closed before the fill runs and opened again after, so it cannot leak
  through a broken outline; the outline is then smoothed, a pixel that gains
  coverage taking the picture's colour beside it. All three scale with the
  drawing's size, so the 512 px preview and the 1024 px badge agree. Brush strokes (erase, or restore the
  picture as it was) are kept in the picture's own coordinates and drawn after
  the fill as curves with a feathered edge, over a view that magnifies without
  moving the crop; the ink trails the pointer, which steadies a mouse. The fill runs
  in `badge-fill.worker.ts` so the sliders stay smooth. The badge is cut to a
  circle on the canvas, saved as a lossless 1024 px PNG and a 128 px one made
  by halving step by step, and sent with the original and the editor's
  settings, so editing picks up where it stopped. `Badges` draws a row of
  them and opens the card for one.
- **Badges Frog gives on its own are drawn by a script.**
  `npm run badges` (`scripts/build-badges.mjs`, with `scripts/badges/`:
  `draw.mjs` for the medallion, ribbon and stroke-drawn numbers, `parts.mjs`
  for the frog and its props, `scenes.mjs` for one scene per badge) writes
  `backend/badges/art.json` from the catalogue; `--sheet <file>` writes a
  page of every badge for review. A ladder's steps take metals in order
  (none for a first step at 1, then bronze, silver, gold, jade, ruby,
  sapphire, amethyst, diamond, aurora); a badge on its own has a ring for how
  rare it is. `Badges` shows only a ladder's highest step beside a name
  (`lib/badge-ladder.ts`).
- **Rating as a deck.** `routes/rate` deals the unrated titles of the library
  one card at a time, the finished ones unless Everything is chosen; which
  titles, in what order, and the keys a format gets are pure functions in
  `lib/rate.ts` (tested in `tests/rate.test.mjs`). It saves through
  `api.track` like a title page and needs no route of its own; the next two
  cards' scores load ahead. On a touch screen a sideways scroller lies over
  the pile and the top card's slide and tilt are scroll-driven animations
  (`animation-timeline`), so the compositor follows the finger with no script
  per frame; ending on a side skips, and the card flies on from where it was
  let go (`Flyer.from`). A mouse, or a browser without
  scroll-driven animations, drags the card once a frame instead. Measured at
  4x CPU on a phone-sized page: 47 frames drawn and none dropped over a drag
  that drew 27 and dropped 3 when a script moved the card.
- **How a score is entered.** Every number format (a hundred points, ten, ten
  with a decimal) is slid to on `ScoreSlider`; five stars are filled in on
  `StarPicker`, empty to start, the left half of a star a half; smileys are
  three buttons. The same parts serve the deck and `Rating`. The scales and
  where a touch lands on the stars are `lib/score-entry.ts`, tested in
  `tests/score-entry.test.mjs`. `Score` shows a rating in the chosen format
  wherever one appears, and `Stars` draws five-star scores as icons, the half
  star clipped from the same star.
- **Stats in two halves**, as AniList keeps them: films and shows from
  `watch_event`, manga from `chapter_read` and the counts
  (`/api/stats/manga`), chosen with `?half=manga`.
- **Stats is a dashboard.** `/api/stats` sends, beside its sums, a row per
  title (`facts`: genres, year, rating, and minutes, films and episodes per
  month or year). A bar clicked on the page narrows everything else to the
  titles under it: `lib/stats-filter.ts` works each chart out from every pick
  but its own, tested in `tests/stats-filter.test.mjs`. Nothing picked, the
  page shows the server's sums as they are.
- **Shelves come in three kinds.** Hand-picked, smart, and watchlists: a
  watchlist is a hand-picked shelf with `shelf.watchlist` set, whose picker
  searches everything rather than the library. Any hand-picked shelf takes a
  pasted list (`lib/import/list.ts` reads it into import rows, the import's
  matcher finds them, `ShelfFromList` adds them in order).
- **Shelves are drawn as a bookcase.** `/api/shelves` sends each shelf's
  first 48 titles as `books` and its `minutes` (`shelves::bookcase`); Home's
  row asks without them. `shelves::lengths` works out each title's
  `Length` (whole, left, episodes left) in two queries for the account:
  released episodes from the list, else TMDB's count × runtime, nothing left
  once watched or Completed; each book also says `watched`, as `lengths`
  counts it. `lib/books.ts` decides what stands face out, which title is
  next and how much is seen (`tallyOf`, `nextOnShelf`), each spine's width
  from that length, and the sort orders. `ShelfRow` (a computer) and
  `ShelfCard` (a phone) draw a shelf's covers face out with
  `FaceOut`; inside a shelf the covers stand on ledges (films, shows, anime,
  manga, books and comics together, `partOf` the kind chips), and its List view
  is `ShelfList`, a plain table. `AddTitles` is the search that puts anything on
  it. `lib/bookcase.ts` keeps the last answers per account and reads a
  shelf on hover, so both ends of the zoom (`html[data-zoom]` in `app.css`,
  set in the layout's `onNavigate`) draw at once; only the opened shelf's
  books carry `view-transition-name`.
- **Search follows typing.** Titles are asked `SEARCH_PAUSE` (60 ms) after a
  key; manga (`/api/search/manga`) and characters, people and studios
  (`/api/search/more`) once typing pauses (`MORE_PAUSE`, 350 ms), because
  they reach AniList, which counts calls by the minute. The two share one
  AniList call per name (`anilist::media::search_by_name`), which goes
  ahead of Frog's paced AniList work (`anilist::client::Pace`). Each new key
  cancels the requests it replaces (`AbortSignal`), so late answers never
  land and the server stops waiting on them.
- **Kinds have one home.** `lib/types.ts` holds what each kind is called
  (`KIND_LABEL`), its icon (`KIND_ICON`) and a status in its words
  (`statusLabel`: a manga is Reading, not Watching). A manga's page counts
  chapters with `ChapterCount`, which saves a run of taps as one request.
- **A rating is whole.** `store::whole_rating` keeps every saved rating a
  whole number from 0 to 100, which every format shows exactly, whoever sends
  it; imports clean theirs first (`lib/import/common.ts::cleanRating`), so an
  odd score never fails a title.
- **A null clears.** `LibraryPatch` reads a field sent as null as "clear it"
  and a field left out as "leave it" (`store::sent`); serde alone read both
  as left out, so Clear never cleared.
- **Optimistic episode ticks.** The checkmark is the most-used control in the
  app, so it updates immediately and rolls back if the request fails.
- **Service worker.** App shell and hashed assets cache-first; posters
  cache-first; API reads network-first with a cached fallback; API writes
  network-only. `/api/auth/*` is never cached — a stale "authenticated" would
  show library chrome to someone signed out.
- **Imports are parsed here**, not on the server; see
  [docs/IMPORTS.md](docs/IMPORTS.md).

---

## How it was built

What each release added is in [RELEASE-NOTES.md](RELEASE-NOTES.md); what is
left is in [ROADMAP.md](ROADMAP.md).

|                  |                                                                                                                                          |
| ---------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| **0.1 Spawn**    | Accounts, TMDB search, tracking, episodes, the library wall, title and person pages, the PWA, one Docker image, CI.                      |
| **0.2 Ripple**   | The mascot and the Pond theme, Home split from Library, the command palette, the theme editor, server-side settings.                     |
| **0.3 Tadpole**  | Imports from four trackers, export, the calendar, the diary, About.                                                                      |
| **0.4 Lily Pad** | Full stats and the year in review, Web Push, shelves, recommendations, anime imports, two-factor.                                        |
| **0.5 Ribbit**   | Several accounts with enforced isolation, invitations, profiles, administration, AniList sync — and the whole thing deployed.            |
| **0.6 Leapfrog** | AniList both ways through its own sign-in, placed by id; Settings in groups; administrators delete accounts; fuller profiles.            |
| **0.7 Treefrog** | One search for titles, people, characters, studios and members; AniList placed by id, name and prequel chain; trailers; streaming links. |

---

## What is deliberately not here

- **No AI or LLM anywhere.** Recommendations are weighted sums over TMDB's
  own graph.
- **No media-server scrobbling.** A media server only sees what plays
  through it. The browser extension logs what plays on any site instead;
  anime also arrives through the AniList sync, and the rest is ticked by hand.
- **No paid APIs, analytics, error reporting or font services.** TMDB's free
  key is the only credential; AniList's sign-in is free too.
- **No paid host.** It runs on a free Oracle instance, and on your own
  machine just as well. See [docs/DEPLOY-ORACLE.md](docs/DEPLOY-ORACLE.md).

## Ratings

`backend/src/ratings.rs` keeps what other sites score a title in
`title_rating`, on Frog's own title and matched only by provider id: TMDB's,
AniList's through `title_external` or `anime_map`, and MyAnimeList's through
AniList. MDBList carries IMDb, Rotten Tomatoes, Metacritic and the rest; its
key stays on the server. The worker refreshes what somebody tracks, up to a
hundred titles a pass (ten MDBList requests), and `/api/t/{id}/scores` gives a
title page its first look, and another look when the title is due and has
nothing from MDBList yet (`look_now`).
A title page shows AniList, IMDb, Rotten Tomatoes, Metacritic, Letterboxd
and MyAnimeList as percentages, each with its own mark (Simple Icons, CC0,
inlined in `Scores.svelte`). While MDBList has nothing for a title (its daily
limit, or no match yet), TMDB's own score stands in.

A title with no AniList id of its own gets AniList's score through the
MyAnimeList id MDBList gives. MDBList is asked by MyAnimeList id as `movie` or
`show`, never `any`, which it refuses. So is an anime whose borrowed TMDB id
MDBList does not answer for. A title checked while no MDBList key was set is
asked again within two days, not a month.

## Logos

A title's logo is TMDB's, or none. fanart.tv was asked for the rest until
the hero stopped drawing a logo; nothing showed what it alone gave, so it
was removed. `title.logo_path` and `title_logo_check` stay.
