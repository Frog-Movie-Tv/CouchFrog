// The library filtered in the browser, by the server's rules. Run with `npm test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { fold, narrow } from '../src/lib/library-filter.ts';

const item = (id, name, over = {}, entry = {}) => ({
	id,
	kind: 'movie',
	name,
	genres: [],
	release_date: null,
	last_watched_at: null,
	rewatches: 0,
	...over,
	entry: {
		status: 'completed',
		rating: null,
		favourite: false,
		added_at: `2026-01-0${id}T00:00:00Z`,
		updated_at: `2026-01-0${id}T00:00:00Z`,
		...entry
	}
});

const all = [
	item(
		1,
		'Amélie',
		{ genres: ['Comedy'], search_name: 'amelie\nle fabuleux destin' },
		{ rating: 90 }
	),
	item(2, 'Breaking Bad', { kind: 'tv', genres: ['Drama'], rewatches: 1 }, { status: 'watching' }),
	item(3, 'zodiac', { genres: ['Drama'] }, { favourite: true, rating: 70 }),
	item(4, 'Øresund', { kind: 'tv' }, { status: 'planned' })
];

test('fold reads like the server', () => {
	assert.equal(fold('Amélie'), 'amelie');
	assert.equal(fold('Øresund'), 'oresund');
	assert.equal(fold('Straße'), 'strasse');
});

test('names match folded, original names too', () => {
	assert.deepEqual(
		narrow(all, { q: 'AMELIE' }).items.map((i) => i.id),
		[1]
	);
	assert.deepEqual(
		narrow(all, { q: 'fabuleux' }).items.map((i) => i.id),
		[1]
	);
	assert.deepEqual(
		narrow(all, { q: 'ores' }).items.map((i) => i.id),
		[4]
	);
});

test('a status counts every filter but itself', () => {
	const r = narrow(all, { status: 'completed', genre: 'Drama' });
	assert.deepEqual(
		r.items.map((i) => i.id),
		[3]
	);
	assert.deepEqual(r.counts, { watching: 1, completed: 1 });
	assert.deepEqual(r.genres, ['Comedy', 'Drama']);
});

test('favourites, rewatches and kinds narrow', () => {
	assert.deepEqual(
		narrow(all, { favourite: true }).items.map((i) => i.id),
		[3]
	);
	assert.deepEqual(
		narrow(all, { rewatched: true }).items.map((i) => i.id),
		[2]
	);
	assert.deepEqual(
		narrow(all, { kind: 'tv' }).items.map((i) => i.id),
		[4, 2]
	);
});

test('sorts put what has no value last, then by name', () => {
	assert.deepEqual(
		narrow(all, {}).items.map((i) => i.id),
		[4, 3, 2, 1]
	);
	assert.deepEqual(
		narrow(all, { sort: 'rating', order: 'desc' }).items.map((i) => i.id),
		[1, 3, 2, 4]
	);
	assert.deepEqual(
		narrow(all, { sort: 'rating', order: 'asc' }).items.map((i) => i.id),
		[3, 1, 2, 4]
	);
	assert.deepEqual(
		narrow(all, { sort: 'name', order: 'asc' }).items.map((i) => i.id),
		[1, 2, 3, 4]
	);
});
