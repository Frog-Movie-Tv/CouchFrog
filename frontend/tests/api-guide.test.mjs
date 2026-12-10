// The API guide's route list (deploy/sites/api/routes.json) is read from the
// router. These keep it current and keep the reader honest.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { build, openapi, readHandler, readRouter } from '../../scripts/api-guide.mjs';

const saved = JSON.parse(
	readFileSync(new URL('../../deploy/sites/api/routes.json', import.meta.url), 'utf8')
);

test('the guide lists what the router serves', () => {
	// Out of date: run node scripts/api-guide.mjs and commit routes.json.
	assert.deepEqual(saved, build());
});

test('the guide lists the versioned API, each route behind a token but its description', () => {
	const v1 = build().filter((r) => r.path.startsWith('/v1/'));
	assert.ok(v1.length > 0);
	assert.ok(
		v1.every((r) => r.access === 'token' || r.path === '/v1/openapi.json'),
		'a /v1 route without a token'
	);
	assert.ok(!build().some((r) => r.path.startsWith('/api/')), 'the app’s own /api is not listed');
});

test('the OpenAPI description is current and names every route', () => {
	const saved = JSON.parse(
		readFileSync(new URL('../../backend/src/routes/openapi.json', import.meta.url), 'utf8')
	);
	const routes = build();
	assert.deepEqual(saved, openapi(routes));
	assert.equal(saved.openapi, '3.1.0');
	for (const r of routes) {
		const op = saved.paths[r.path]?.[r.method.toLowerCase()];
		assert.ok(op, `${r.method} ${r.path} is described`);
		assert.equal(!!op.security, r.access === 'token');
	}
});

test('a router named v1 is read under /v1', () => {
	const routes = readRouter(`
    let v1 = Router::new()
        .route("/me", get(ext::me))
        .route("/t/{id}", get(v1::title));
    Router::new()
        .route("/healthz", get(meta::healthz))`);
	assert.deepEqual(
		routes.map((r) => [r.path, r.handlers[0].module]),
		[
			['/v1/me', 'ext'],
			['/v1/t/{id}', 'v1'],
			['/healthz', 'meta']
		]
	);
});

test("the guide shows the public API only, never the app's own routes", () => {
	const routes = build();
	assert.ok(routes.every((r) => r.access === 'token' || r.access === 'public'));
	assert.ok(!routes.some((r) => r.path.startsWith('/api/admin')));
});

test('a route spread over lines, with two methods, is read whole', () => {
	const source = `
    let api = Router::new()
        // Shelves and their titles.
        .route(
            "/shelves/{id}",
            get(shelves::get).put(shelves::rename),
        )
        .route("/x", delete(x::drop));
    Router::new()
        .route("/healthz", get(meta::healthz))`;
	const routes = readRouter(source);
	assert.deepEqual(
		routes.map((r) => [r.path, r.handlers.map((h) => h.method).join(',')]),
		[
			['/api/shelves/{id}', 'GET,PUT'],
			['/api/x', 'DELETE'],
			['/healthz', 'GET']
		]
	);
	assert.equal(routes[0].note, 'Shelves and their titles.');
});

test('who may call a handler comes from its extractors', () => {
	const source = `
/// For administrators.
pub async fn a(admin: AdminAuth) -> X {}
/// Anyone signed in.
#[allow(clippy::too_many_arguments)]
pub async fn b(auth: Auth, State(s): State<AppState>) -> X {}
pub async fn c(State(s): State<AppState>) -> X {}
/// Signed in, even while held for an email.
pub async fn d(AnyAuth(auth): AnyAuth) -> X {}`;
	assert.deepEqual(readHandler(source, 'a'), { doc: 'For administrators.', access: 'admin' });
	assert.deepEqual(readHandler(source, 'b'), { doc: 'Anyone signed in.', access: 'session' });
	assert.deepEqual(readHandler(source, 'c'), { doc: '', access: 'public' });
	assert.deepEqual(readHandler(source, 'd'), {
		doc: 'Signed in, even while held for an email.',
		access: 'session'
	});
});
