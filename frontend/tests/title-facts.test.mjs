// A title page's Information: which lines show, and in what words.
// Run with `npm test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
	codeName,
	factRows,
	isbnWritten,
	money,
	released,
	studiosBesides
} from '../src/lib/title-facts.ts';

const none = {
	original_name: null,
	original_language: null,
	countries: [],
	networks: [],
	budget: null,
	revenue: null,
	format: null,
	source: null,
	season: null
};

const film = { kind: 'movie', release_date: '2021-10-22', last_air_date: null, tmdb_status: null };

test('a title with nothing known says only when it came out', () => {
	const rows = factRows(film, none);
	assert.deepEqual(
		rows.map(([label]) => label),
		['Released']
	);
	assert.match(rows[0][1], /2021/);
});

test('no date and no facts is no lines at all', () => {
	assert.deepEqual(factRows({ ...film, release_date: null }, none), []);
	assert.deepEqual(factRows({ ...film, release_date: null }, null), []);
});

test('a show that ended says the years it ran, a running one when it began', () => {
	const show = { kind: 'tv', release_date: '2008-01-20', last_air_date: '2013-09-29' };
	assert.equal(released({ ...show, tmdb_status: 'Ended' })?.[0], 'Aired');
	assert.match(released({ ...show, tmdb_status: 'Ended' })?.[1] ?? '', /2008.* to .*2013/);
	assert.equal(released({ ...show, tmdb_status: 'Returning Series' })?.[0], 'First aired');
});

test('reading is published, not released', () => {
	const book = { kind: 'book', release_date: '2021-05-04', last_air_date: null, tmdb_status: null };
	assert.equal(released(book)?.[0], 'Published');
});

test('lines come in reading order, with one or many said right', () => {
	const rows = factRows(
		{ kind: 'tv', release_date: '2019-04-06', last_air_date: null, tmdb_status: 'Ended' },
		{
			...none,
			original_name: '鬼滅の刃',
			original_language: 'ja',
			countries: ['JP', 'US'],
			networks: [{ id: 1, name: 'Fuji TV', logo_path: null }],
			format: 'TV short',
			source: 'Manga',
			season: 'Spring 2019'
		},
		'S02E05 · in 3 days'
	);
	assert.deepEqual(
		rows.map(([label]) => label),
		[
			'Next episode',
			'Original title',
			'First aired',
			'Premiered',
			'Format',
			'Source',
			'Network',
			'Language',
			'Countries'
		]
	);
	assert.equal(rows.at(-2)?.[1], 'Japanese');
	assert.equal(rows.at(-1)?.[1], 'Japan, United States');
});

test('money reads as people say it', () => {
	assert.equal(money(165_000_000), '$165M');
	assert.equal(money(2_923_706_026), '$2.9B');
	const rows = factRows(film, { ...none, budget: 165_000_000, revenue: 402_000_000 });
	assert.deepEqual(rows.slice(1), [
		['Budget', '$165M'],
		['Box office', '$402M']
	]);
});

test('a code nobody knows stays as it is', () => {
	assert.equal(codeName('region', 'BE'), 'Belgium');
	assert.equal(codeName('language', 'nl'), 'Dutch');
	assert.equal(codeName('region', 'not a code'), 'not a code');
});

test('a book says who published it and its number', () => {
	const book = { kind: 'book', release_date: '2021', last_air_date: null, tmdb_status: 'Ended' };
	const rows = factRows(book, {
		...none,
		publisher: 'Ballantine Books',
		isbn: '9780593135204',
		editions: 41
	});
	assert.deepEqual(rows.slice(1), [
		['Publisher', 'Ballantine Books'],
		['Editions', '41'],
		['ISBN', '978-0593135204']
	]);
	assert.deepEqual(rows[0], ['Published', '2021']);
	assert.deepEqual(released({ ...book, release_date: '2021-01-01' }), ['Published', '2021']);
	// Anything that is not thirteen digits is shown as it came.
	assert.equal(isbnWritten('080442957X'), '080442957X');
});

test('the hero chip says where a title stands now', async () => {
	const { releaseChip, nowhereLine } = await import('../src/lib/title-facts.ts');
	const film = (release_date) => ({
		kind: 'movie',
		release_date,
		last_air_date: null,
		tmdb_status: null
	});
	const today = '2026-12-13';
	assert.equal(releaseChip(film('2026-12-18'), today, false, false), 'Coming soon');
	assert.equal(releaseChip(film('2026-11-20'), today, false, false), 'In cinemas');
	assert.equal(releaseChip(film('2026-11-20'), today, true, false), null);
	assert.equal(releaseChip(film('2019-05-01'), today, false, false), null);
	const show = (fields) => ({
		kind: 'tv',
		release_date: '2020-01-01',
		last_air_date: null,
		tmdb_status: 'Returning Series',
		...fields
	});
	assert.equal(releaseChip(show({ tmdb_status: 'Ended' }), today, false, false), 'Ended');
	assert.equal(releaseChip(show({ tmdb_status: 'Canceled' }), today, false, true), 'Ended');
	assert.equal(releaseChip(show({}), today, false, true), 'Airing');
	assert.equal(releaseChip(show({ last_air_date: '2026-12-06' }), today, false, false), 'Airing');
	assert.equal(releaseChip(show({ last_air_date: '2025-03-01' }), today, false, false), null);
	assert.equal(releaseChip({ ...film('2020-01-01'), kind: 'manga' }, today, false, false), null);
	assert.equal(nowhereLine(film('2026-11-20'), today), 'In cinemas');
	assert.equal(nowhereLine(film('2027-03-01'), today), 'Not streaming yet');
});

test('a studio that is also the network is named once, under Information', () => {
	const studios = [
		{ id: 1, name: 'Netflix' },
		{ id: 2, name: 'Upside Down Pictures' },
		{ id: 3, name: 'HBO Films' }
	];
	const networks = [{ name: 'netflix' }, { name: 'HBO' }];
	assert.deepEqual(
		studiosBesides(studios, networks).map((s) => s.id),
		[2, 3]
	);
	assert.equal(studiosBesides(studios, []).length, 3);
});
