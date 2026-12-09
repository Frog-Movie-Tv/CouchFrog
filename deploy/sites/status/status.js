// The status page. Reads /status.json, which Caddy passes to Frog, every
// minute. When that request fails, Frog itself is down: the page is served
// by Caddy alone so it can still say so.

const REFRESH_MS = 60_000;

// The product's name, which `npm run icons` writes into the page from brand.json.
const NAME =
  document.querySelector('meta[name="application-name"]')?.content ?? "";

const WORDS = { up: "Operational", slow: "Slow", down: "Down" };

// Oracle's statuspage levels, in Frog's three states.
const ORACLE = { none: "up", minor: "slow", major: "down", critical: "down" };

const $ = (id) => document.getElementById(id);

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function row(name, state, word, extra) {
  const li = el("li");
  const head = el("div", "row-head");
  head.append(
    el("span", `dot ${state}`),
    el("span", "name", name),
    el("span", "word", word),
  );
  li.append(head);
  if (extra) li.append(extra);
  return li;
}

function ago(stamp) {
  if (!stamp) return "";
  const seconds = Math.max(
    0,
    Math.round((Date.now() - Date.parse(stamp)) / 1000),
  );
  if (seconds < 60) return "just now";
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} min ago`;
  return `${Math.round(minutes / 60)} h ago`;
}

function bars(history) {
  const wrap = el("div");
  const strip = el("div", "bars");
  strip.setAttribute("role", "img");
  const up = history.filter((c) => c.state !== "down").length;
  const share = history.length
    ? Math.round((up / history.length) * 1000) / 10
    : null;
  strip.setAttribute(
    "aria-label",
    share === null
      ? "No checks yet"
      : `Answered ${share}% of ${history.length} checks`,
  );
  for (const check of history) {
    const bar = el("i", check.state);
    const time = new Date(check.at).toLocaleTimeString([], {
      hour: "2-digit",
      minute: "2-digit",
    });
    bar.title =
      check.ms == null ? `${time}: no answer` : `${time}: ${check.ms} ms`;
    strip.append(bar);
  }
  const scale = el("div", "scale faint");
  scale.append(el("span", "", history.length ? ago(history[0].at) : ""));
  scale.append(el("span", "", share === null ? "" : `${share}% answered`));
  wrap.append(strip, scale);
  return wrap;
}

function latest(service) {
  return service.history[service.history.length - 1];
}

function render(data) {
  const frogState = data.frog.ok ? "up" : "down";
  $("frog").replaceChildren(
    row("Website and API", "up", WORDS.up),
    row("Database", frogState, data.frog.ok ? WORDS.up : WORDS.down),
    row("Version", "up", data.frog.version),
  );

  const services = data.services.map((s) => {
    const last = latest(s);
    const state = last ? last.state : "";
    const word = last
      ? `${WORDS[state]}${last.ms != null ? ` · ${last.ms} ms` : ""}`
      : "Not checked yet";
    return row(s.name, state, word, bars(s.history));
  });
  if (!services.length)
    services.push(row("First check in a few minutes", "", ""));
  $("services").replaceChildren(...services);

  const oracleState = ORACLE[data.oracle.indicator] ?? "";
  $("hosting").replaceChildren(
    row("Oracle Cloud", oracleState, data.oracle.description ?? "Unknown"),
  );

  const states = [
    frogState,
    ...data.services.map((s) => latest(s)?.state),
    oracleState,
  ];
  summary(
    states.includes("down") ? "down" : states.includes("slow") ? "slow" : "up",
    states.includes("down")
      ? "Something is down"
      : states.includes("slow")
        ? "Some services are slow"
        : "All systems operational",
  );
}

function summary(state, title) {
  $("summary-dot").className = `dot ${state}`;
  $("summary-title").textContent = title;
  $("summary-time").textContent = `Checked ${new Date().toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
  })}`;
}

function frogDown() {
  $("frog").replaceChildren(row("Website and API", "down", WORDS.down));
  $("services").replaceChildren(row(`Unknown while ${NAME} is down`, "", ""));
  $("hosting").replaceChildren(row("Oracle Cloud", "", "Unknown"));
  summary("down", `${NAME} is down`);
}

async function refresh() {
  try {
    const response = await fetch("/status.json", { cache: "no-store" });
    if (!response.ok) throw new Error(`status ${response.status}`);
    render(await response.json());
  } catch {
    frogDown();
  }
}

refresh();
setInterval(refresh, REFRESH_MS);
