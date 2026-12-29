// Shelves and spines: widths, heights, the orders, what is said of a shelf.
// Run with `npm test`.
import assert from 'node:assert/strict';
import test from 'node:test';
import {
	nextOnShelf,
	partOf,
	readWidth,
	rowsOf,
	shelfNote,
	sortItems,
	spineHeight,
	tallyOf,
	THICK
} from '../src/lib/books.ts';

test('a spine height is one per kind of title and stays below a poster', () => {
	assert.equal(spineHeight('movie'), spineHeight('movie'));
	assert.notEqual(spineHeight('movie'), spineHeight('tv'));
	for (const kind of ['movie', 'tv', 'manga', 'book', 'other']) {
		const h = spineHeight(kind);
		assert.ok(h >= 0.8 && h < 1, String(h));
	}
});

const items = [
	{ id: 1, name: 'Heat', release_date: '1995-12-15' },
	{ id: 2, name: 'Clayface', release_date: '2026-09-11' },
	{ id: 3, name: 'Undated', release_date: null },
	{ id: 4, name: 'Inception', release_date: '2010-07-16' }
];
const lengths = {
	1: { left: 170, watched: false },
	2: { left: 109, watched: false },
	3: { left: 60, watched: false },
	4: { left: 0, watched: true }
};

test('a shelf sorts by year either way, undated last', () => {
	const ids = (list) => list.map((i) => i.id);
	assert.deepEqual(ids(sortItems(items, 'year', lengths)), [2, 4, 1, 3]);
	assert.deepEqual(ids(sortItems(items, 'year', lengths, true)), [1, 4, 2, 3]);
	assert.deepEqual(ids(sortItems(items, 'order', lengths)), [1, 2, 3, 4]);
});

test('shortest and longest go by time left, watched last', () => {
	const ids = (list) => list.map((i) => i.id);
	assert.deepEqual(ids(sortItems(items, 'short', lengths)), [3, 2, 1, 4]);
	assert.deepEqual(ids(sortItems(items, 'long', lengths)), [1, 2, 3, 4]);
});

test('a book is as thick as its pages, manga as its chapters', () => {
	const novella = readWidth(110, 0);
	const novel = readWidth(350, 0);
	const tome = readWidth(1200, 0);
	assert.ok(novella < novel && novel < tome);
	assert.ok(tome <= THICK);
	assert.ok(readWidth(null, 8) < readWidth(null, 200));
	assert.ok(readWidth(null, 1100) <= THICK);
	// Pages win over chapters, and neither known is an ordinary book.
	assert.equal(readWidth(350, 3), novel);
	assert.equal(readWidth(null, 0), 26);
});

test('spines fill a shelf in order, then the next', () => {
	const rows = rowsOf([30, 30, 30, 30, 100], (w) => w, 100, 5);
	assert.deepEqual(rows, [[30, 30, 30], [30], [100]]);
	assert.deepEqual(
		rowsOf([150], (w) => w, 100, 5),
		[[150]]
	);
	assert.deepEqual(
		rowsOf([], (w) => w, 100, 5),
		[]
	);
});

test('something read has no time to go by, and stands after what has', () => {
	const shelf = [
		{ id: 1, name: 'Berserk', release_date: null },
		{ id: 2, name: 'Heat', release_date: null },
		{ id: 3, name: 'Seen', release_date: null }
	];
	const time = {
		1: { left: 0, watched: false },
		2: { left: 170, watched: false },
		3: { left: 0, watched: true }
	};
	const ids = (by) => sortItems(shelf, by, time).map((i) => i.id);
	assert.deepEqual(ids('short'), [2, 1, 3]);
	assert.deepEqual(ids('long'), [2, 1, 3]);
});

test('a book not finished is as much next on a shelf as a film not seen', () => {
	const film = { kind: 'movie', year: '1995', minutes: 170, left: 0, watched: true };
	const read = { kind: 'manga', year: '1994', minutes: 0, left: 0, watched: true };
	const book = { kind: 'book', year: '1965', minutes: 0, left: 0, watched: false };
	assert.equal(nextOnShelf([film, read, book], 2026), book);
	assert.equal(nextOnShelf([film, read], 2026), null);
	const tally = tallyOf([film, read, book], 3, undefined, 2026);
	assert.equal(tally.seen, 2);
	assert.equal(shelfNote(3, tally, 0, false), '1 to go');
	assert.equal(shelfNote(2, tallyOf([film, read], 2, undefined, 2026), 0, false), 'all finished');
});

test('a mixed shelf tells its titles apart by kind', () => {
	const anime = new Set([2, 3]);
	const part = (id, kind, light_novel) => partOf({ id, kind, light_novel }, anime);
	assert.equal(part(1, 'movie'), 'film');
	assert.equal(part(2, 'movie'), 'anime');
	assert.equal(part(3, 'tv'), 'anime');
	assert.equal(part(4, 'tv'), 'show');
	assert.equal(part(5, 'manga'), 'manga');
	assert.equal(part(6, 'manga', true), 'book');
	assert.equal(part(7, 'comic'), 'comic');
});
