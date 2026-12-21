// What the watch order card and view draw. Run with `npm test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
	around,
	byYear,
	cardEntries,
	entryHref,
	extrasLine,
	inFranchise,
	markOf,
	partLine,
	partsAround,
	partWhen,
	progress,
	rows,
	standing
} from '../src/lib/watch-order.ts';

const entry = (name, fields = {}) => ({
	kind: 'movie',
	tmdb_id: null,
	anilist_id: null,
	id: null,
	name,
	poster_path: null,
	date: null,
	year: null,
	form: 'film',
	role: 'main',
	number: null,
	story: null,
	note: null,
	in_library: null,
	watched: false,
	current: false,
	...fields
});

/** Entries in release order; numbers and counts filled as the server does. */
function franchise(entries, fields = {}) {
	let n = 0;
	for (const e of entries) if (e.role === 'main') e.number = ++n;
	const release = entries.map((_, i) => i);
	const watched = (i) => entries[i].watched;
	const mains = release.filter((i) => entries[i].role === 'main');
	const next = release.some(watched) ? (mains.find((i) => !watched(i)) ?? null) : null;
	return {
		name: 'Dune',
		shape: 'chain',
		origin: 'tmdb',
		entries,
		release,
		story: null,
		up_next: { release: next, story: null },
		thread: null,
		source_material: [],
		mains: mains.length,
		extras: entries.length - mains.length,
		watched_mains: mains.filter(watched).length,
		...fields
	};
}

test('the card shows the entry before, this one and the next', () => {
	const f = franchise([
		entry('One', { watched: true }),
		entry('Two', { watched: true }),
		entry('Three', { current: true }),
		entry('Four'),
		entry('Five')
	]);
	assert.deepEqual(around(f), [1, 2, 3]);
	assert.equal(partLine(f), 'Part 3 of 5');
	assert.equal(progress(f), 2 / 5);
});

test('at either end the three slide along', () => {
	const first = franchise([
		entry('One', { current: true }),
		entry('Two'),
		entry('Three'),
		entry('Four')
	]);
	assert.deepEqual(around(first), [0, 1, 2]);
	const last = franchise([
		entry('One'),
		entry('Two'),
		entry('Three'),
		entry('Four', { current: true })
	]);
	assert.deepEqual(around(last), [1, 2, 3]);
});

test('an extra is placed by the main entry before it, and is no part', () => {
	const f = franchise([
		entry('Dune'),
		entry('Dune: Part Two'),
		entry('Dune: Prophecy', { role: 'spin-off', current: true, form: 'series' }),
		entry('Dune: Part Three'),
		entry('Dune: Messiah')
	]);
	assert.deepEqual(around(f), [0, 1, 3]);
	assert.equal(partLine(f), null);
	assert.equal(extrasLine(f), '1 spin-off');
});

test('up next is the first main entry not watched; this title says you are here', () => {
	const f = franchise([
		entry('One', { watched: true }),
		entry('OVA', { role: 'special', form: 'ova' }),
		entry('Two'),
		entry('Three', { current: true })
	]);
	assert.equal(markOf(f, 0), 'watched');
	assert.equal(markOf(f, 1), null);
	assert.equal(markOf(f, 2), 'next');
	assert.equal(markOf(f, 3), 'here');
	assert.equal(extrasLine(f), '1 extra');
});

test('nothing is up next before anything is watched', () => {
	const f = franchise([entry('One'), entry('Two', { current: true })]);
	assert.equal(markOf(f, 0), null);
});

test('recaps are safe to skip and spin-offs come only when asked', () => {
	const f = franchise([
		entry('Season 1', { form: 'series' }),
		entry('Recap', { role: 'recap', form: 'special' }),
		entry('Junior High', { role: 'spin-off', form: 'series' }),
		entry('Season 2', { form: 'series', current: true })
	]);
	assert.deepEqual(rows(f, 'release', false), { list: [0, 3], skip: [1] });
	assert.deepEqual(rows(f, 'release', true), { list: [0, 2, 3], skip: [1] });
	assert.equal(extrasLine(f), '1 spin-off');
});

test('story order is used only when there is one', () => {
	const f = franchise([entry('Made first'), entry('Set first')], { story: [1, 0] });
	assert.deepEqual(rows(f, 'story', true).list, [1, 0]);
	const g = franchise([entry('A'), entry('B')]);
	assert.deepEqual(rows(g, 'story', true).list, [0, 1]);
});

test('a universe groups by year, undated last', () => {
	const f = franchise([
		entry('Iron Man', { year: 2008 }),
		entry('The Incredible Hulk', { year: 2008 }),
		entry('Iron Man 2', { year: 2010 }),
		entry('Untitled')
	]);
	assert.deepEqual(byYear(f, f.release), [
		{ year: '2008', items: [0, 1] },
		{ year: '2010', items: [2] },
		{ year: 'Date to be announced', items: [3] }
	]);
});

test('More like this leaves out the franchise, by any id it shares', () => {
	const f = franchise([
		entry('Dune', { tmdb_id: 438631 }),
		entry('Dune: Prophecy', { kind: 'tv', tmdb_id: 90228, id: 41 })
	]);
	const rec = (fields) => ({ kind: 'movie', tmdb_id: null, name: 'x', ...fields });
	assert.equal(inFranchise(f, rec({ tmdb_id: 438631 })), true);
	assert.equal(inFranchise(f, rec({ kind: 'tv', tmdb_id: 90228 })), true);
	assert.equal(inFranchise(f, rec({ kind: 'tv', tmdb_id: 438631 })), false);
	assert.equal(inFranchise(f, rec({ id: 41 })), true);
	assert.equal(inFranchise(null, rec({ tmdb_id: 438631 })), false);
});

test('an entry links to its page, never back to the one open', () => {
	assert.equal(entryHref(entry('Dune: Part Two', { id: 7 })), '/t/7');
	assert.equal(entryHref(entry('Arcane', { kind: 'tv', tmdb_id: 94605 })), '/title/tv/94605');
	assert.equal(
		entryHref(entry('Frieren', { kind: 'anime', anilist_id: 154587 })),
		'/title/anilist/154587'
	);
	assert.equal(entryHref(entry('Dune', { id: 3, current: true })), null);
	// A season AniList lists apart, of the show whose page this is.
	assert.equal(entryHref(entry('Season 2', { id: 3, this_title: true })), null);
});

test('one main entry is never "Part 1 of 1"; its extras fill the card', () => {
	const f = franchise([
		entry('ONE PIECE', { form: 'series', kind: 'tv', current: true }),
		entry('Recap', { role: 'recap', form: 'special' }),
		entry('ONE PIECE: The Movie', { role: 'spin-off' }),
		entry('Clockwork Island', { role: 'spin-off' }),
		entry('Chopper', { role: 'spin-off' })
	]);
	assert.equal(partLine(f), null);
	assert.deepEqual(standing(f), ['1 series', '3 spin-offs']);
	assert.deepEqual(cardEntries(f), [0, 2, 3]);
});

test('a chain says which part this is and how far you are', () => {
	const f = franchise([
		entry('Dune', { watched: true }),
		entry('Dune: Part Two', { current: true }),
		entry('Dune: Prophecy', { role: 'spin-off', form: 'series' })
	]);
	assert.deepEqual(standing(f), ['Part 2 of 2', '1 spin-off', "You've watched 1"]);
	assert.deepEqual(cardEntries(f), [0, 1, 2]);
});

test('a part names what goes before it and what comes next', () => {
	const f = franchise([
		entry('Dune', { watched: true }),
		entry('Dune: Part Two', { current: true }),
		entry('Dune: Part Three', { date: '2026-12-31' })
	]);
	const parts = partsAround(f);
	assert.deepEqual(parts, { before: 0, here: 1, next: 2 });
	assert.equal(
		partsAround(franchise([entry('Dune', { current: true }), entry('Dune: Part Two')])).before,
		null
	);
});

test('a title alone, an extra, or a season of itself has no parts strip', () => {
	assert.equal(partsAround(franchise([entry('Oppenheimer', { current: true })])), null);
	const extra = franchise([
		entry('One Piece'),
		entry('One Piece Film: Red', { role: 'spin-off', current: true })
	]);
	assert.equal(partsAround(extra), null);
	const seasons = franchise([
		entry('Season 1', { this_title: true }),
		entry('Season 2', { current: true })
	]);
	assert.equal(partsAround(seasons), null);
});

test('in a universe the strip follows the thread', () => {
	const f = franchise(
		[
			entry('Black Widow'),
			entry('Hawkeye', { current: true }),
			entry('Echo'),
			entry('Thunderbolts*')
		],
		{ shape: 'universe', thread: { watch_first: [0], continues_in: [2, 3], nearest: false } }
	);
	assert.deepEqual(partsAround(f), { before: 0, here: 1, next: 2 });
});

test('a part says its day while it is still to come, its year after', () => {
	const today = '2026-12-19';
	assert.equal(partWhen(entry('a', { date: '2026-12-31' }), today), '31 Dec · 12 days');
	assert.equal(partWhen(entry('a', { date: '2026-12-19' }), today), 'Today');
	assert.equal(partWhen(entry('a', { date: '2026-12-20' }), today), 'Tomorrow');
	assert.equal(partWhen(entry('a', { date: '2024-03-01', year: 2024 }), today), '2024');
	assert.equal(partWhen(entry('a', { date: '2028-07-04' }), today), '4 Jul 2028');
	assert.equal(partWhen(entry('a', { year: 2027 }), today), '2027');
	assert.equal(partWhen(entry('a'), today), 'Date to be announced');
});
