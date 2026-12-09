// The API guide: the full route list from routes.json (written by
// scripts/api-guide.mjs) and the Try it form. Requests go to this page's own
// origin, where Caddy passes /api to Frog, so no other origin is involved.

const $ = (id) => document.getElementById(id);

// The product's name, which `npm run icons` writes into the page from brand.json.
const NAME =
  document.querySelector('meta[name="application-name"]')?.content ?? "";

// Only these can be tried with a token; the rest need a signed-in browser.
const TRYABLE = new Set(["token", "public"]);

const EXAMPLES = {
  "POST /api/ext/resolve": { title: "Breaking Bad", season: 1, episode: 3 },
  "POST /api/ext/log": { title_id: 87, season: 1, episode: 3 },
  "POST /api/ext/undo": { log_id: 5521 },
};

const GROUP_NAMES = {
  ext: "Personal token",
  server: "Server",
  auth: "Signing in",
  t: "Titles",
};

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function routeRow(route) {
  const row = el("div", "route");
  row.dataset.search =
    `${route.method} ${route.path} ${route.about}`.toLowerCase();
  const head = el("div", "route-head");
  head.append(
    el("span", `method ${route.method.toLowerCase()}`, route.method),
    el("code", "path", route.path),
    el("span", `access ${route.access}`, route.access),
  );
  row.append(head);
  if (route.about) row.append(el("p", "about", route.about));
  return row;
}

function drawReference(routes) {
  const groups = new Map();
  for (const route of routes) {
    if (!groups.has(route.group)) groups.set(route.group, []);
    groups.get(route.group).push(route);
  }
  // Token routes first: they are the ones anyone outside the app uses.
  const order = [...groups.keys()].sort((a, b) =>
    a === "ext" ? -1 : b === "ext" ? 1 : a.localeCompare(b),
  );
  const parts = order.map((name) => {
    const section = el("section", "group");
    section.append(el("h3", "", GROUP_NAMES[name] ?? name));
    for (const route of groups.get(name)) section.append(routeRow(route));
    return section;
  });
  $("routes").replaceChildren(...parts);
}

function filter(term) {
  const words = term.toLowerCase().split(/\s+/).filter(Boolean);
  for (const row of document.querySelectorAll(".route")) {
    row.hidden = !words.every((w) => row.dataset.search.includes(w));
  }
  for (const group of document.querySelectorAll(".group")) {
    group.hidden = !group.querySelector(".route:not([hidden])");
  }
}

// Paths with a {placeholder} need a value from the person, so leave them out.
function setUpTry(routes) {
  const select = $("try-route");
  const usable = routes.filter(
    (r) => TRYABLE.has(r.access) && !r.path.includes("{"),
  );
  usable.sort((a, b) =>
    a.access === b.access ? 0 : a.access === "token" ? -1 : 1,
  );
  for (const r of usable) {
    const option = el("option", "", `${r.method} ${r.path}`);
    option.value = `${r.method} ${r.path}`;
    select.append(option);
  }
  select.addEventListener("change", showBody);
  $("try-form").addEventListener("submit", send);
  showBody();
}

function showBody() {
  const key = $("try-route").value;
  const isPost = !key.startsWith("GET ");
  $("try-body-label").hidden = !isPost;
  $("try-body").value = isPost
    ? JSON.stringify(EXAMPLES[key] ?? {}, null, 2)
    : "";
}

async function send(event) {
  event.preventDefault();
  const [method, path] = $("try-route").value.split(" ");
  const token = $("try-token").value.trim();
  const headers = {};
  if (token) headers.Authorization = `Bearer ${token}`;
  let body;
  if (method !== "GET") {
    try {
      body = JSON.stringify(JSON.parse($("try-body").value || "{}"));
    } catch {
      $("try-status").textContent = "The body is not valid JSON.";
      return;
    }
    headers["Content-Type"] = "application/json";
  }
  $("try-status").textContent = "Sending…";
  const out = $("try-out");
  try {
    const started = performance.now();
    const response = await fetch(path, {
      method,
      headers,
      body,
      credentials: "omit",
    });
    const ms = Math.round(performance.now() - started);
    const text = await response.text();
    let shown = text;
    try {
      shown = JSON.stringify(JSON.parse(text), null, 2);
    } catch {
      // Not JSON: show it as it came.
    }
    $("try-status").textContent =
      `${response.status} ${response.statusText} · ${ms} ms`;
    out.textContent = shown;
  } catch {
    $("try-status").textContent =
      `No answer. Is ${NAME} up? See the status page.`;
    out.textContent = "";
  }
  out.hidden = !out.textContent;
}

async function start() {
  // The examples name this page's address, whatever it is served as.
  const base = location.origin.replace("//api.", "//");
  if (base !== location.origin) {
    $("base").textContent = base;
    for (const code of document.querySelectorAll("pre code")) {
      code.textContent = code.textContent.replaceAll(
        "https://couchfrog.com",
        base,
      );
    }
  }

  $("filter").addEventListener("input", (e) => filter(e.target.value));
  try {
    const response = await fetch("/routes.json");
    const routes = await response.json();
    drawReference(routes);
    setUpTry(routes);
  } catch {
    $("routes").textContent = "The route list could not be loaded.";
  }
}

start();
