// The API guide's route list (deploy/sites/api/routes.json) is read from the
// router. These keep it current and keep the reader honest.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { build, readHandler, readRouter } from '../../scripts/api-guide.mjs';

const saved = JSON.parse(
	readFileSync(new URL('../../deploy/sites/api/routes.json', import.meta.url), 'utf8')
);

test('the guide lists what the router serves', () => {
	// Out of date: run node scripts/api-guide.mjs and commit routes.json.
	assert.deepEqual(saved, build());
});

test('only the extension routes take a token', () => {
	const token = build().filter((r) => r.access === 'token');
	assert.ok(token.length > 0);
	assert.ok(token.every((r) => r.path.startsWith('/api/ext/')));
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
