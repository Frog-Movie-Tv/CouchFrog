// One list out of several sources' answers: best first, and still once a
// list is on screen.

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { NAMED, partOrder, ranked, settle } from '../src/lib/search-merge.ts';

const at = (key, rank) => ({ key, rank });

test('the best answer comes first, whoever gave it', () => {
	const films = [at('film:dune-2021', 1261), at('film:dune-part-two', 547)];
	const books = [at('book:dune', 1250), at('book:dune-messiah', 540)];
	assert.deepEqual(
		ranked([...films, ...books]).map((f) => f.key),
		['film:dune-2021', 'book:dune', 'film:dune-part-two', 'book:dune-messiah']
	);
});

test('equal ranks keep the order the sources gave', () => {
	const found = [at('a', 0), at('b', 0), at('c', 0)];
	assert.deepEqual(
		ranked(found).map((f) => f.key),
		['a', 'b', 'c']
	);
});

test('a title two sources both answer is listed once, at its best', () => {
	const found = [at('anime:frieren', 900), at('x', 950), at('anime:frieren', 1200)];
	assert.deepEqual(ranked(found), [at('anime:frieren', 1200), at('x', 950)]);
});

test('nothing on screen yet: the list is simply the best first', () => {
	assert.deepEqual(settle([], [at('b', 10), at('a', 20)]), ['a', 'b']);
	// A list for other words is nothing to keep still either.
	assert.deepEqual(settle(['old', 'older'], [at('b', 10), at('a', 20)]), ['a', 'b']);
});

test('a late answer goes under what is on screen', () => {
	const shown = ['film:1', 'film:2'];
	const found = [at('film:1', 500), at('film:2', 300), at('book:1', 450), at('book:2', 600)];
	assert.deepEqual(settle(shown, found), ['film:1', 'film:2', 'book:2', 'book:1']);
});

test('the title that was named takes its place even when it comes late', () => {
	const shown = ['film:phm', 'film:hail', 'film:mary'];
	const found = [
		at('film:phm', NAMED + 60),
		at('film:hail', 320),
		at('film:mary', 300),
		at('book:phm', NAMED + 250),
		at('book:summary', 140)
	];
	assert.deepEqual(settle(shown, found), [
		'book:phm',
		'film:phm',
		'film:hail',
		'film:mary',
		'book:summary'
	]);
	// A named title that ranks under another named one goes after it.
	const lower = found.map((f) => (f.key === 'book:phm' ? at('book:phm', NAMED + 10) : f));
	assert.deepEqual(settle(shown, lower).slice(0, 2), ['film:phm', 'book:phm']);
});

test('what a filter took away leaves, and the rest stays put', () => {
	const shown = ['a', 'b', 'c'];
	assert.deepEqual(settle(shown, [at('c', 1), at('a', 5)]), ['a', 'c']);
});

test('settling twice changes nothing', () => {
	const found = [at('a', 5), at('b', NAMED + 5), at('c', 1)];
	const once = settle(['a'], found);
	assert.deepEqual(settle(once, found), once);
});

test('while sources still answer, only the first rows stand and the rest is ranked', () => {
	const shown = ['f1', 'f2', 'f3', 'f4'];
	const found = [
		at('f1', 900),
		at('f2', 800),
		at('f3', 300),
		at('f4', 100),
		at('book', 500),
		at('manga', 50)
	];
	// Two cards stand; under them the late book ranks over what was there.
	assert.deepEqual(settle(shown, found, 2), ['f1', 'f2', 'book', 'f3', 'f4', 'manga']);
	// Once someone may have scrolled, everything stands and late ones follow.
	assert.deepEqual(settle(shown, found), ['f1', 'f2', 'f3', 'f4', 'book', 'manga']);
});

test('a named title that comes late joins the rows that stand', () => {
	const shown = ['f1', 'f2', 'f3'];
	const found = [at('f1', NAMED + 200), at('f2', 400), at('f3', 300), at('book', NAMED + 100)];
	assert.deepEqual(settle(shown, found, 2), ['f1', 'book', 'f2', 'f3']);
});

const part = (id, best) => ({ id, best });

test('films and shows come first when nothing was named', () => {
	const parts = [part('watch', 640), part('books', 910), part('manga', 300)];
	assert.deepEqual(partOrder([], parts), ['watch', 'books', 'manga']);
});

test('a part with nothing to show is left out', () => {
	const parts = [part('watch', null), part('books', 400), part('manga', null)];
	assert.deepEqual(partOrder([], parts), ['books']);
});

test('the part that holds the named title comes first', () => {
	const parts = [part('watch', 420), part('books', NAMED + 60), part('manga', null)];
	assert.deepEqual(partOrder([], parts), ['books', 'watch']);
});

test('two named parts stand by rank, and equal ones in their usual order', () => {
	const dune = [part('watch', NAMED + 261), part('books', NAMED + 250), part('manga', 80)];
	assert.deepEqual(partOrder([], dune), ['watch', 'books', 'manga']);
	const onePiece = [part('watch', NAMED + 90), part('books', 10), part('manga', NAMED + 200)];
	assert.deepEqual(partOrder([], onePiece), ['manga', 'watch', 'books']);
	const level = [part('watch', NAMED), part('books', NAMED), part('manga', NAMED)];
	assert.deepEqual(partOrder([], level), ['watch', 'books', 'manga']);
});

test('once the page stands, a late part goes under what is shown', () => {
	const parts = [part('watch', 420), part('books', NAMED + 60), part('manga', 90)];
	// While the answers still come in, the named book takes the top.
	assert.deepEqual(partOrder(['watch'], parts), ['books', 'watch', 'manga']);
	// After that nothing on screen moves.
	assert.deepEqual(partOrder(['watch'], parts, true), ['watch', 'books', 'manga']);
	// A part that lost its answers leaves, and the rest keep their order.
	const fewer = [part('watch', null), part('books', NAMED + 60), part('manga', 90)];
	assert.deepEqual(partOrder(['watch', 'manga', 'books'], fewer, true), ['manga', 'books']);
});
