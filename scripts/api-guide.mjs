// Writes deploy/sites/api/routes.json, the API guide's full reference, and
// backend/src/routes/openapi.json, the same routes as OpenAPI 3.1 (served at
// /v1/openapi.json), from the router itself (backend/src/routes/mod.rs).
// Reading the code rather than keeping a list by hand means neither can drift
// from what Frog serves.
//
//   node scripts/api-guide.mjs          write both files
//   node scripts/api-guide.mjs --check  fail when either is out of date
//
// Only the public API is written (`isPublicApi`). Per route: the methods,
// the path, who may call it (from the handler's
// extractors: AdminAuth, TokenAuth, Auth or AnyAuth, or none) and the handler's `///`
// comment, else the `//` comment above the route in the router.

import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const routesDir = join(repo, "backend", "src", "routes");
const out = join(repo, "deploy", "sites", "api", "routes.json");
const openapiOut = join(repo, "backend", "src", "routes", "openapi.json");
const brand = JSON.parse(readFileSync(join(repo, "brand.json"), "utf8"));

// Paths the guide leaves out: the app's own files, not an API.
const SKIP = new Set([
  "/robots.txt",
  "/img/{size}/{*path}",
  "/extension/frog.xpi",
]);

// The guide is for the public: the versioned API a personal token reaches,
// and the health checks a monitor may ask. The app's own session and
// administrator routes, and the extension's /api/ext (the same handlers as
// /v1), are not an API anyone else calls, so they are not listed.
const HEALTH = new Set(["/healthz", "/readyz", "/status.json"]);
const isPublicApi = (route) =>
  route.path.startsWith("/v1/") || HEALTH.has(route.path);

/** Every `.route("path", get(a).post(b))` call, with the comment above it. */
export function readRouter(source) {
  const found = [];
  let prefix = "";
  const lines = source.split("\n");
  let comment = [];
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i].trim();
    const named = line.match(/^let (\w+) = Router::new\(\)/);
    if (named)
      prefix = named[1] === "api" ? "/api" : named[1] === "v1" ? "/v1" : "";
    else if (line.startsWith("Router::new()")) prefix = "";
    if (line.startsWith("//")) {
      comment.push(line.replace(/^\/\/\s?/, ""));
      continue;
    }
    if (!line.startsWith(".route(")) {
      if (line) comment = [];
      continue;
    }
    // A route can span lines; gather until its parentheses close.
    let text = line;
    let depth = count(text, "(") - count(text, ")");
    while (depth > 0 && i + 1 < lines.length) {
      i++;
      text += " " + lines[i].trim();
      depth = count(text, "(") - count(text, ")");
    }
    const path = text.match(/\.route\(\s*"([^"]+)"/)?.[1];
    if (!path) continue;
    const handlers = [
      ...text.matchAll(
        /\b(get|post|put|patch|delete)\(\s*([a-z_0-9]+)::([a-z_0-9]+)\s*\)/g,
      ),
    ].map((m) => ({ method: m[1].toUpperCase(), module: m[2], fn: m[3] }));
    found.push({ path: prefix + path, handlers, note: comment.join(" ") });
    comment = [];
  }
  return found;
}

function count(text, ch) {
  return text.split(ch).length - 1;
}

/** A handler's `///` comment and who may call it, from its module's source. */
export function readHandler(source, fn) {
  const at = source.search(new RegExp(`pub(?:\\(crate\\))? async fn ${fn}\\b`));
  if (at < 0) return { doc: "", access: "unknown" };
  const before = source.slice(0, at).split("\n");
  const doc = [];
  // Skip the blank start of the fn line, then attributes, then read `///`.
  for (let i = before.length - 2; i >= 0; i--) {
    const line = before[i].trim();
    if (line.startsWith("#[")) continue;
    if (!line.startsWith("///")) break;
    doc.unshift(line.replace(/^\/\/\/\s?/, ""));
  }
  const signature = source.slice(at, source.indexOf("{", at));
  let access = "public";
  if (/\bAdminAuth\b/.test(signature)) access = "admin";
  else if (/\bTokenAuth\b/.test(signature)) access = "token";
  else if (/\b(Any)?Auth\b/.test(signature)) access = "session";
  return { doc: doc.join(" "), access };
}

export function build() {
  const router = readFileSync(join(routesDir, "mod.rs"), "utf8");
  const sources = new Map();
  const sourceOf = (module) => {
    if (!sources.has(module)) {
      const file = join(routesDir, `${module}.rs`);
      const nested = join(routesDir, module, "mod.rs");
      sources.set(
        module,
        existsSync(file)
          ? readFileSync(file, "utf8")
          : existsSync(nested)
            ? readFileSync(nested, "utf8")
            : "",
      );
    }
    return sources.get(module);
  };

  const routes = [];
  for (const route of readRouter(router)) {
    if (SKIP.has(route.path)) continue;
    for (const h of route.handlers) {
      const { doc, access } = readHandler(sourceOf(h.module), h.fn);
      const entry = {
        method: h.method,
        path: route.path,
        group: groupOf(route.path),
        access,
        about: doc || route.note || "",
      };
      if (isPublicApi(entry)) routes.push(entry);
    }
  }
  return routes;
}

/** `/v1/t/{id}` → "v1"; anything else → "server". */
function groupOf(path) {
  return path.startsWith("/v1/") ? "v1" : "server";
}

/** What each query string of the API takes, by path. */
const QUERIES = {
  "/v1/library": [
    ["status", "watching, completed, planned, paused or dropped"],
    ["shelf", "watch (films and shows) or read (manga, comics and books)"],
    ["kind", "movie, tv, manga or book"],
    ["genre", "one genre, by name"],
    ["q", "part of a name"],
    ["favourite", "true for favourites only"],
    ["sort", "added, updated, name, rating, release or last_watched"],
    ["order", "asc or desc"],
    ["limit", "how many, 1 to 500; 100 when left out"],
    ["offset", "how many to skip, from next_offset"],
  ],
};

/** The routes as an OpenAPI 3.1 description. */
export function openapi(routes) {
  const paths = {};
  for (const r of routes) {
    const params = [...r.path.matchAll(/\{(\w+)\}/g)].map((m) => ({
      name: m[1],
      in: "path",
      required: true,
      schema: { type: m[1] === "id" ? "integer" : "string" },
    }));
    for (const [name, about] of QUERIES[r.path] ?? []) {
      params.push({
        name,
        in: "query",
        required: false,
        description: about,
        schema: { type: "string" },
      });
    }
    const op = {
      summary: r.about.split(/(?<=\.)\s/)[0],
      description: r.about,
      operationId: `${r.method.toLowerCase()}${r.path.replace(/[^a-z0-9]+(.)?/gi, (_, c) => (c ?? "").toUpperCase())}`,
      tags: [r.group],
      responses: {
        200: {
          description: "OK",
          content: { "application/json": { schema: { type: "object" } } },
        },
      },
    };
    if (params.length) op.parameters = params;
    if (r.method === "POST") {
      op.requestBody = {
        required: true,
        content: { "application/json": { schema: { type: "object" } } },
      };
    }
    if (r.access === "token") {
      op.security = [{ token: [] }];
      op.responses[401] = { description: "No token, or one that was revoked" };
      op.responses[429] = {
        description: "Too many wrong tokens from one address",
      };
    }
    if (r.path.includes("{"))
      op.responses[404] = { description: "No such title" };
    (paths[r.path] ??= {})[r.method.toLowerCase()] = op;
  }
  return {
    openapi: "3.1.0",
    info: {
      title: `${brand.name} API`,
      version: "1",
      description: `Log what you watch and read your library from your own scripts and players, with a personal token from Settings → Connections.`,
    },
    servers: [{ url: "/" }],
    components: {
      securitySchemes: {
        token: {
          type: "http",
          scheme: "bearer",
          description: "A personal token, frog_…",
        },
      },
    },
    paths,
  };
}

const isMain =
  process.argv[1] &&
  resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  const routes = build();
  const files = [
    [out, JSON.stringify(routes, null, "\t") + "\n"],
    [openapiOut, JSON.stringify(openapi(routes), null, "\t") + "\n"],
  ];
  if (process.argv.includes("--check")) {
    for (const [file, json] of files) {
      const current = existsSync(file)
        ? readFileSync(file, "utf8").replace(/\r\n/g, "\n")
        : "";
      if (current !== json) {
        console.error(`${file} is out of date: run node scripts/api-guide.mjs`);
        process.exit(1);
      }
    }
    console.log("API guide is up to date");
  } else {
    for (const [file, json] of files) {
      writeFileSync(file, json);
      console.log(`wrote ${file}`);
    }
  }
}
