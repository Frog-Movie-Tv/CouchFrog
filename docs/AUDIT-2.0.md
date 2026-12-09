# The 2.0 audit

Every feature the 2.0 plan names, checked wherever it appears, on
2026-12-10. **Checked** means read in the code and covered by a test or seen
in the browser; **left** names what is still to do, and the same line is in
ROADMAP.md.

## Features, everywhere they appear

| Feature                                  | Where it appears                                                                                                                                                                                           | Same everywhere                                       | Checked by                                                                                                         |
| ---------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| Continue watching and Continue reading   | Home's two rows, a profile's Watching and Reading rows (`routes/profiles.rs::watching_cards`)                                                                                                              | Yes: chapters for manga and books, episodes for shows | read in the code                                                                                                   |
| Navigation                               | Top bar on wide screens, folding into More by measured width (`+layout.svelte`, `measure`); a floating tab bar on phones (under 760 px)                                                                    | One bar per size, for every account                   | e2e runs desktop and Pixel 7; the long-name test                                                                   |
| Watching vs reading words                | Title page (Start reading), library cards, `ContinueCard` (`unit`), the diary (`chapterRange`), Stats' Manga and Books halves, the profile's rows                                                          | Yes                                                   | read in the code                                                                                                   |
| Title page facts                         | Year, genres, rating, seasons and where to watch come from TMDB's detail; an AniList-only title lacks what AniList has not got (CLAUDE.md, accepted)                                                       | Yes, where the provider has them                      | read in the code; not every title re-checked                                                                       |
| Books                                    | Quality gate (`sift`: a loose match is left out; one card per series), dedupe against AniList's manga answer, search answering in 1.5 s then `pending`, Reading and Chapters words, shelves, Stats → Books | Yes                                                   | read in the code; Phase 3's timings; e2e search                                                                    |
| Characters and Studios tabs              | Search's tabs, a character's and a studio's own page                                                                                                                                                       | Finished: both answer and open                        | e2e search tests                                                                                                   |
| Notifications bell and Settings switches | The bell (`lib/inbox.svelte.ts`), Settings → Account → Notifications (`inbox::Wants`), every Settings group saved through `/api/settings`                                                                  | Yes                                                   | e2e "the bell counts what is new…", "a notification can be removed…", theme and status settings surviving a reload |
| Loading, empty and error pages           | `Spinner`, `Empty` with art, `LoadFailed` (`lib/failure.ts`), `routes/+error.svelte`                                                                                                                       | Yes                                                   | e2e "a page that cannot load says so…", "calendar and diary load and explain themselves when empty"                |
| Who sees a profile                       | Profile, its tabs, finding people, Activity, Your people, Recommend: all through `profiles::SEES`                                                                                                          | Yes                                                   | `tests/api.rs` visibility tests, `tests/scoping.rs`, e2e "privacy keeps a profile…"                                |

## Cleanup

| What                     | Found                                                                                                                                      | Done                           |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------ |
| Unused components        | `settings/BadgeSettings.svelte`, replaced by the profile's Badges tab                                                                      | Removed                        |
| Unused modules           | `lib/download.ts`: exports come from the server, Year in review saves its own picture                                                      | Removed                        |
| API routes nothing calls | None: every route in `routes/mod.rs` has a caller in the app, the extension, a script or a test                                            | —                              |
| Environment variables    | Every one in `.env.example` and `deploy/*.env.example` is read                                                                             | —                              |
| Dependencies             | Every crate is used; the three packages no source names are used through config (Prettier's Svelte plugin, SvelteKit's peer, Node's types) | —                              |
| TheTVDB                  | The client went in 2026-11; what is left is the community anime id lists' TVDB season and offset, which placing anime still needs          | Kept on purpose                |
| Feature flags            | No stale ones: `/dev/brand` and `/dev/shelves` wait on the owners' choices                                                                 | Both in ROADMAP.md             |
| The audit itself         | A console error now names the page it came from                                                                                            | Changed in `scripts/audit.mjs` |

## Left

- A Lighthouse run on the landing and title pages (needs the production
  build behind Caddy; Phase 11).
- An intermittent "compute-pressure is not allowed" console message from
  an embedded third-party frame was seen in two of four audit runs; the audit now says which page, so the next sighting can be traced.
