// Writes deploy/sites/api/routes.json, the API guide's full reference, from
// the router itself (backend/src/routes/mod.rs). Reading the code rather than
// keeping a list by hand means the guide cannot drift from what Frog serves.
//
//   node scripts/api-guide.mjs          write the file
//   node scripts/api-guide.mjs --check  fail when the file is out of date
//
// Only the public API is written (`isPublicApi`). Per route: the methods,
// the path, who may call it (from the handler's
// extractors: AdminAuth, TokenAuth, Auth or AnyAuth, or none) and the handler's `///`
// comment, else the `//` comment above the route in the router.

import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const repo = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const routesDir = join(repo, 'backend', 'src', 'routes');
const out = join(repo, 'deploy', 'sites', 'api', 'routes.json');

// Paths the guide leaves out: the app's own files, not an API.
const SKIP = new Set(['/robots.txt', '/img/{size}/{*path}', '/extension/frog.xpi']);

// The guide is for the public: what a personal token reaches, and the
// health checks a monitor may ask. The app's own session and administrator
// routes are not an API anyone else calls, so they are not listed.
const HEALTH = new Set(['/healthz', '/readyz', '/status.json']);
const isPublicApi = (route) => route.access === 'token' || HEALTH.has(route.path);

/** Every `.route("path", get(a).post(b))` call, with the comment above it. */
export function readRouter(source) {
	const found = [];
	let prefix = '';
	const lines = source.split('\n');
	let comment = [];
	for (let i = 0; i < lines.length; i++) {
		const line = lines[i].trim();
		if (line.startsWith('let api = Router::new()')) prefix = '/api';
		if (line.startsWith('Router::new()') && !line.includes('let api')) prefix = '';
		if (line.startsWith('//')) {
			comment.push(line.replace(/^\/\/\s?/, ''));
			continue;
		}
		if (!line.startsWith('.route(')) {
			if (line) comment = [];
			continue;
		}
		// A route can span lines; gather until its parentheses close.
		let text = line;
		let depth = count(text, '(') - count(text, ')');
		while (depth > 0 && i + 1 < lines.length) {
			i++;
			text += ' ' + lines[i].trim();
			depth = count(text, '(') - count(text, ')');
		}
		const path = text.match(/\.route\(\s*"([^"]+)"/)?.[1];
		if (!path) continue;
		const handlers = [
			...text.matchAll(/\b(get|post|put|patch|delete)\(\s*([a-z_]+)::([a-z_0-9]+)\s*\)/g)
		].map((m) => ({ method: m[1].toUpperCase(), module: m[2], fn: m[3] }));
		found.push({ path: prefix + path, handlers, note: comment.join(' ') });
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
	if (at < 0) return { doc: '', access: 'unknown' };
	const before = source.slice(0, at).split('\n');
	const doc = [];
	// Skip the blank start of the fn line, then attributes, then read `///`.
	for (let i = before.length - 2; i >= 0; i--) {
		const line = before[i].trim();
		if (line.startsWith('#[')) continue;
		if (!line.startsWith('///')) break;
		doc.unshift(line.replace(/^\/\/\/\s?/, ''));
	}
	const signature = source.slice(at, source.indexOf('{', at));
	let access = 'public';
	if (/\bAdminAuth\b/.test(signature)) access = 'admin';
	else if (/\bTokenAuth\b/.test(signature)) access = 'token';
	else if (/\b(Any)?Auth\b/.test(signature)) access = 'session';
	return { doc: doc.join(' '), access };
}

export function build() {
	const router = readFileSync(join(routesDir, 'mod.rs'), 'utf8');
	const sources = new Map();
	const sourceOf = (module) => {
		if (!sources.has(module)) {
			const file = join(routesDir, `${module}.rs`);
			const nested = join(routesDir, module, 'mod.rs');
			sources.set(
				module,
				existsSync(file)
					? readFileSync(file, 'utf8')
					: existsSync(nested)
						? readFileSync(nested, 'utf8')
						: ''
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
				about: doc || route.note || ''
			};
			if (isPublicApi(entry)) routes.push(entry);
		}
	}
	return routes;
}

/** `/api/t/{id}/episodes` → "t"; anything outside /api → "server". */
function groupOf(path) {
	if (!path.startsWith('/api/')) return 'server';
	return path.split('/')[2] || 'api';
}

const isMain = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
	const json = JSON.stringify(build(), null, '\t') + '\n';
	if (process.argv.includes('--check')) {
		const current = existsSync(out) ? readFileSync(out, 'utf8') : '';
		if (current !== json) {
			console.error('deploy/sites/api/routes.json is out of date: run node scripts/api-guide.mjs');
			process.exit(1);
		}
		console.log('API guide is up to date');
	} else {
		writeFileSync(out, json);
		console.log(`wrote ${out}`);
	}
}
