// The status page. Reads /status.json, which Caddy passes to the app, every
// minute. When that request fails the app itself is down: Caddy serves this
// page alone, so it can still say so.
//
// Each row is one thing over the last 24 hours: its uptime and one bar an
// hour. The services' history is the app's own checks of them, one round
// every few minutes; the app's own uptime is how many of those rounds ran,
// since a round only runs while it is up.

const REFRESH_MS = 60_000;
const HOURS = 24;
const HOUR_MS = 3_600_000;

// The product's name, which `npm run icons` writes into the page from brand.json.
const NAME =
  document.querySelector('meta[name="application-name"]')?.content ?? "";

const WORDS = { up: "Operational", slow: "Degraded", down: "Down" };

// Oracle's statuspage levels, in the page's three states.
const ORACLE = { none: "up", minor: "slow", major: "down", critical: "down" };

const $ = (id) => document.getElementById(id);

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

const worst = (states) =>
  states.includes("down")
    ? "down"
    : states.includes("slow")
      ? "slow"
      : states.length
        ? "up"
        : "";

/** The hour each of the last 24 starts at, oldest first. */
function hours(now) {
  const top = Math.floor(now / HOUR_MS) * HOUR_MS;
  return Array.from({ length: HOURS }, (_, i) => top - (HOURS - 1 - i) * HOUR_MS);
}

/** A service: each hour as its worst check, and the share that answered. */
function serviceDay(history, now) {
  const starts = hours(now);
  const recent = history.filter((c) => Date.parse(c.at) > now - HOURS * HOUR_MS);
  const buckets = starts.map((start) =>
    worst(
      recent
        .filter((c) => {
          const at = Date.parse(c.at);
          return at >= start && at < start + HOUR_MS;
        })
        .map((c) => c.state),
    ),
  );
  const up = recent.filter((c) => c.state !== "down").length;
  return { buckets, share: recent.length ? (up / recent.length) * 100 : null };
}

/**
 * The app: a round of checks every `every` seconds while it runs, so an
 * hour with rounds missing is an hour it was partly down.
 */
function appDay(services, every, now) {
  const rounds = new Set();
  for (const s of services)
    for (const c of s.history) rounds.add(Math.round(Date.parse(c.at) / 60_000));
  const times = [...rounds].map((m) => m * 60_000).sort((a, b) => a - b);
  const step = every * 1000;
  const since = Math.max(times[0] ?? now, now - HOURS * HOUR_MS);
  const buckets = hours(now).map((start) => {
    const end = Math.min(start + HOUR_MS, now);
    if (end <= since) return "";
    const from = Math.max(start, since);
    const expected = Math.max(1, Math.floor((end - from) / step));
    const seen = times.filter((t) => t >= from && t < end).length;
    return seen === 0 ? "down" : seen < expected * 0.8 ? "slow" : "up";
  });
  const seen = times.filter((t) => t >= since).length;
  const expected = Math.max(1, Math.floor((now - since) / step) + 1);
  return {
    buckets,
    share: times.length ? Math.min(100, (seen / expected) * 100) : null,
  };
}

function percent(share) {
  if (share === null) return "—";
  return `${share >= 99.95 ? 100 : share.toFixed(share >= 99 ? 2 : 1)}%`;
}

function row(name, state, day) {
  const li = el("li");
  const head = el("div", "row-head");
  head.append(
    el("span", `dot ${state}`),
    el("span", "name", name),
    el("span", "word", state ? WORDS[state] : "Unknown"),
    el("span", "share", day ? percent(day.share) : ""),
  );
  li.append(head);
  if (day) {
    const strip = el("div", "bars");
    strip.setAttribute("role", "img");
    strip.setAttribute(
      "aria-label",
      day.share === null
        ? "No checks yet"
        : `${percent(day.share)} up over the last 24 hours`,
    );
    const starts = hours(Date.now());
    day.buckets.forEach((state, i) => {
      const bar = el("i", state);
      const at = new Date(starts[i]).toLocaleTimeString([], {
        hour: "2-digit",
        minute: "2-digit",
      });
      bar.title = `${at}: ${state ? WORDS[state] : "no data"}`;
      strip.append(bar);
    });
    const scale = el("div", "scale faint");
    scale.append(el("span", "", "24 h ago"), el("span", "", "Now"));
    li.append(strip, scale);
  }
  return li;
}

function render(data) {
  const now = Date.now();
  const app = appDay(data.services, data.every_seconds || 300, now);
  const appState = data.frog.ok ? "up" : "down";
  const rows = [row(NAME, appState, app)];
  const states = [appState];
  for (const s of data.services) {
    const last = s.history[s.history.length - 1];
    const state = last ? last.state : "";
    states.push(state);
    rows.push(row(s.name, state, serviceDay(s.history, now)));
  }
  const oracle = ORACLE[data.oracle.indicator] ?? "";
  states.push(oracle);
  rows.push(row("Oracle Cloud", oracle, null));
  $("rows").replaceChildren(...rows);

  const overall = worst(states.filter(Boolean));
  summary(
    overall,
    overall === "down"
      ? "Something is down"
      : overall === "slow"
        ? "Some services are degraded"
        : "All systems operational",
  );
  $("foot").textContent =
    `Version ${data.frog.version} · Refreshes every minute.`;
}

function summary(state, title) {
  $("summary-dot").className = `dot ${state}`;
  $("summary-title").textContent = title;
  $("summary-time").textContent = `Updated ${new Date().toLocaleTimeString(
    [],
    { hour: "2-digit", minute: "2-digit" },
  )}`;
}

function appDown() {
  $("rows").replaceChildren(row(NAME, "down", null));
  summary("down", `${NAME} is down`);
}

async function refresh() {
  try {
    const response = await fetch("/status.json", { cache: "no-store" });
    if (!response.ok) throw new Error(`status ${response.status}`);
    render(await response.json());
  } catch {
    appDown();
  }
}

refresh();
setInterval(refresh, REFRESH_MS);
