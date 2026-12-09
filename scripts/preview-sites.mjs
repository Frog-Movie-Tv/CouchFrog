// Serves the status page and the API guide (deploy/sites) the way Caddy does,
// for working on them without a server:
//
//   node scripts/preview-sites.mjs        status on 8077, API guide on 8078
//
// Requests Caddy passes to Frog go to a Frog running on FROG (default
// http://127.0.0.1:8080). Stop that Frog to see the status page say so.

import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const sites = join(resolve(dirname(fileURLToPath(import.meta.url)), '..'), 'deploy', 'sites');
const FROG = process.env.FROG ?? 'http://127.0.0.1:8080';

const TYPES = {
	'.html': 'text/html; charset=utf-8',
	'.css': 'text/css; charset=utf-8',
	'.js': 'text/javascript; charset=utf-8',
	'.json': 'application/json',
	'.svg': 'image/svg+xml'
};

const SHARED = new Set(['/common.css', '/icon.svg', '/logo.svg']);

function serve(site, passes) {
	return async (req, res) => {
		const url = new URL(req.url, 'http://x');
		if (passes(url.pathname)) return proxy(req, res);
		const root = SHARED.has(url.pathname) ? sites : join(sites, site);
		const path = url.pathname === '/' ? '/index.html' : url.pathname;
		// Stay inside the site's folder whatever the address says.
		const file = normalize(join(root, path));
		if (!file.startsWith(root)) return end(res, 403, 'forbidden');
		try {
			const body = await readFile(file);
			res.writeHead(200, {
				'content-type': TYPES[extname(file)] ?? 'application/octet-stream'
			});
			res.end(body);
		} catch {
			end(res, 404, 'not found');
		}
	};
}

async function proxy(req, res) {
	const chunks = [];
	for await (const chunk of req) chunks.push(chunk);
	const headers = { ...req.headers };
	delete headers.host;
	try {
		const answer = await fetch(FROG + req.url, {
			method: req.method,
			headers,
			body: chunks.length ? Buffer.concat(chunks) : undefined
		});
		res.writeHead(answer.status, {
			'content-type': answer.headers.get('content-type') ?? 'text/plain'
		});
		res.end(Buffer.from(await answer.arrayBuffer()));
	} catch {
		// What Caddy answers when Frog is not there.
		end(res, 502, 'bad gateway');
	}
}

function end(res, status, text) {
	res.writeHead(status, { 'content-type': 'text/plain' });
	res.end(text);
}

createServer(serve('status', (p) => p === '/status.json' || p === '/healthz')).listen(8077, () =>
	console.log('status page on http://localhost:8077')
);
createServer(
	serve('api', (p) => p.startsWith('/api/') || p === '/healthz' || p === '/status.json')
).listen(8078, () => console.log('API guide on http://localhost:8078'));
