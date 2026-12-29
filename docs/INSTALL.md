# Running your own CouchFrog

[← back to the README](../README.md)

**You may not need this page.** CouchFrog is a public site: open it, sign up
with an email address, and add it to your home screen. There is nothing to
install.

This page is for running a copy of your own. There are two ways:

|                         |                                                                                                                                                              |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **On a server**         | A public site with HTTPS, backups and updates that install themselves. [DEPLOY-ORACLE.md](DEPLOY-ORACLE.md) does this on a free Oracle instance, step by step. |
| **On your own machine** | Docker, or the binary on its own, on a laptop or a home server, reached privately over Tailscale. The rest of this page.                                      |

Either way it costs nothing to run. A free TMDB key is the only credential it
needs.

---

## 1. Get a TMDB key (free)

1. Make an account at <https://www.themoviedb.org/signup>.
2. Go to <https://www.themoviedb.org/settings/api> and request a
   **Developer** key for personal, non-commercial use.
3. Copy either the **API Key (v3 auth)** or the **API Read Access Token
   (v4)**. Both work.

TMDB asks for attribution, which the app shows in the footer of every page.

---

## 2. Configure it

From the repository root:

```powershell
Copy-Item .env.example .env
```

Open `.env` and set at least `TMDB_API_KEY`. Everything else is optional and
described in `.env.example`:

| Setting                                    | What it adds                                                                                           |
| ------------------------------------------ | ------------------------------------------------------------------------------------------------------ |
| `MDBLIST_API_KEY`                          | IMDb, Rotten Tomatoes, Metacritic and other scores on title pages ([free key](https://mdblist.com/preferences)) |
| `METRON_API_KEY`                           | Comics: every series, its issues and its universe ([free account](https://metron.cloud))               |
| `FROG_ADMIN_USERNAME`, `FROG_ADMIN_PASSWORD` | The first account, made at start-up; leave blank to make it on the setup screen instead              |
| `SMTP_URL`, `MAIL_FROM`                    | Confirmation links for new accounts, and notifications by email                                       |
| `TURNSTILE_SITE_KEY`, `TURNSTILE_SECRET`   | Cloudflare Turnstile on sign-up                                                                        |
| `FROG_REGION`                              | Which country's release dates and streaming services to show (`BE` by default)                         |
| `FROG_IMAGE_CACHE_MB`                      | How much room posters and stills may take (512 by default)                                             |
| `FROG_MEMORY_LIMIT`                        | The most memory the container may take on a server (`deploy/compose.yml`, 320m unless set)            |

`.env` is in `.gitignore` and stays there. Never commit a key.

---

## 3. Start it

### With Docker

Install [Docker Desktop](https://www.docker.com/products/docker-desktop/)
(free for personal use), make sure it is running, then:

```bash
docker compose up -d --build
```

The first build compiles everything and takes a few minutes; later ones take
seconds.

### Without Docker

With Rust and Node installed:

```powershell
.\scripts\run-local.ps1
```

It builds what is missing and serves on <http://127.0.0.1:8080>, with the
database in `./data/frog.db`. `-Port 9000` moves it, `-Rebuild` builds afresh.

### Check it

```bash
curl http://127.0.0.1:8080/healthz
```

Then open <http://127.0.0.1:8080> and make your account. The first one is the
owner.

---

## 4. Reach it from your phone, privately

Both ways bind to `127.0.0.1` only. [Tailscale](https://tailscale.com)'s free
plan puts your machine and your phone on one private network, with no port
open to the internet:

1. Install Tailscale on the machine and on the phone, signed in to the same
   account.
2. On the machine:

   ```bash
   tailscale serve --bg 8080
   ```

3. Set `FROG_SECURE_COOKIES=1` in `.env` and restart.

It is now at `https://<machine>.<tailnet>.ts.net`, with a real certificate.
Rename the machine in Tailscale's admin page to change that address, then run
`tailscale serve` again.

HTTPS matters on a phone: installing the app, offline mode and notifications
all need it. About shows whether offline mode is active.

> Do **not** run `tailscale funnel`. That publishes it to the open internet.

To install it, open the address in Chrome on Android and choose **Add to Home
screen**.

---

## Updating

**Settings → Check for updates** asks GitHub whether there is a newer
release, and **What's new** says what changed.

```bash
git pull && docker compose up -d --build     # Docker
git pull; .\scripts\run-local.ps1 -Rebuild   # without Docker
```

Your library lives in the database and is never touched by an update.

To take the published image instead of building, point `docker-compose.yml`
at `ghcr.io/frog-movie-tv/couchfrog:latest` and run
`docker compose pull && docker compose up -d`. For a machine you are not
sitting at, `deploy/update.sh` does this on a timer, backs up first and rolls
back if the new version does not answer. [DEPLOY-ORACLE.md](DEPLOY-ORACLE.md)
sets it up.

---

## Backups

Settings → Data exports your library at any time. For the whole database:

```bash
docker run --rm -v frog_frog-data:/data -v "$PWD:/backup" \
  debian:bookworm-slim tar czf /backup/couchfrog-backup.tar.gz -C /data .
```

Restore with `tar xzf` the same way. Only `frog.db` matters; the caches fill
again by themselves.

---

## Forgotten passwords

With a mail relay set (`SMTP_URL` and `MAIL_FROM`), **Forgot password** on
the sign-in page emails a link to the account's confirmed address. It works
once, for an hour.

Nobody else can make one for an account: without a mail relay, passwords
cannot be reset. The owner alone can always make their own from a shell on
the machine:

```bash
docker exec frog frog owner-reset-link
```

(On a server set up with `deploy/install.sh` the container is
`frog-production`.) It prints an address starting with `/reset`: put your own
site's address in front of it and open it.

---

## Troubleshooting

**"No TMDB key" in the header.** `TMDB_API_KEY` is empty or did not reach the
process. Check `.env`, then `docker compose up -d` or restart `run-local.ps1`.

**Signed out right after signing in.** `FROG_SECURE_COOKIES=1` over plain
HTTP: the browser drops the cookie. Set it to `0`, or put Tailscale Serve in
front.

**The setup screen asks me to sign in.** An account already exists.
`docker compose down -v` starts over, and erases the library with it.

**The phone cannot reach it.** Check both devices with `tailscale status`, and
the container with `docker compose ps`.

Developing CouchFrog itself is in [DEVELOPMENT.md](DEVELOPMENT.md).
