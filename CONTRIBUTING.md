# Contributing

Thanks for wanting to help. CouchFrog is made by two people in their spare
time, so a short, focused change is the easiest one to take.

## Before you start

- **A bug:** open an issue with the bug report form, saying what you did, what
  you expected and what happened.
- **An idea:** open an issue with the feature form before writing code, so we
  can say whether it fits. [ROADMAP.md](ROADMAP.md) lists what is planned.
- **A security problem:** never in an issue. See [SECURITY.md](SECURITY.md).

Some things stay out on purpose: anything that costs money to run, AI
features, tracking or ads, and interface languages other than English.

## Making a change

[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) has the whole story. In short:

1. Run it with `.\scripts\dev.ps1` (Windows) or `./scripts/dev.sh`, with a free
   TMDB key in `.env`.
2. Branch from `main` (`fix/…`, `feat/…`, `docs/…`) and commit with
   [Conventional Commits](https://www.conventionalcommits.org).
3. Read [ARCHITECTURE.md](ARCHITECTURE.md) before moving code, and keep every
   query on personal data naming its owner (`backend/tests/scoping.rs`).
4. Anything people can notice brings a line under Upcoming in
   [RELEASE-NOTES.md](RELEASE-NOTES.md), short and plain.
5. Run the checks the pull request template lists, then open the pull request.

By contributing you agree that your work is released under the
[MIT licence](LICENSE), and to keep to the [code of conduct](CODE_OF_CONDUCT.md).
