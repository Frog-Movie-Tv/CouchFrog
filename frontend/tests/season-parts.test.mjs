import assert from 'node:assert/strict';
import { test } from 'node:test';
import { episodeNamed, partLabel, splitRows, tabLabel } from '../src/lib/season-parts.ts';

const cells = (n) =>
	Array.from({ length: n }, (_, i) => ({
		episode: i + 1,
		score: i < 12 ? 8 : 6,
		aired: i < 24,
		watched: i < 13
	}));
const season = (n, count) => ({
	season: n,
	episodes: cells(count),
	aired: 24,
	watched: 13,
	average: 7
});

test('a part is named without the show it belongs to', () => {
	const show = "Frieren: Beyond Journey's End";
	assert.equal(
		partLabel('Frieren: Beyond Journey’s End Season 2', show, 'Season 1', 1),
		'Season 2'
	);
	assert.equal(partLabel('Frieren: Beyond Journey’s End', show, 'Season 1', 0), 'Season 1');
	assert.equal(partLabel(undefined, show, 'Season 1', 1), 'Part 2');
});

test('a season kept as one is rated as its parts', () => {
	const parts = [
		{ season: 1, first_episode: 1, last_episode: 12 },
		{ season: 1, first_episode: 13, last_episode: 24 },
		{ season: 1, first_episode: 25, last_episode: 25 }
	];
	const rows = splitRows([season(1, 25)], parts);
	assert.deepEqual(
		rows.map((r) => [r.short, r.episodes.length, r.aired, r.watched, r.average]),
		[
			['S1', 12, 12, 12, 8],
			['S2', 12, 12, 1, 6],
			['S3', 1, 0, 0, 6]
		]
	);
	// Beside seasons of its own a part keeps its season's number.
	const beside = splitRows(
		[season(1, 12), season(2, 24)],
		[
			{ season: 2, first_episode: 1, last_episode: 12 },
			{ season: 2, first_episode: 13, last_episode: 24 }
		]
	);
	assert.deepEqual(
		beside.map((r) => r.short),
		['S1', 'S2.1', 'S2.2']
	);
});

test('a tab has room for a short name', () => {
	const arc = 'The Tri-Magicathlon Divine Visionary Final Exam Arc';
	assert.equal(tabLabel(arc, 3, ['Season 1', 'Season 2']), 'Season 3');
	assert.equal(tabLabel(arc, 2, ['Season 1', 'Season 2']), arc);
	assert.equal(tabLabel('Season 3: The Culling Game Part 1', 3, ['Season 2']), 'Season 3');
	assert.equal(tabLabel('Season 2', 2, []), 'Season 2');
});

test('a stand-in episode name follows the number its tab gives it', () => {
	assert.equal(episodeNamed('Episode 25', 25, 1), 'Episode 1');
	assert.equal(episodeNamed('Episode 9 Returns', 25, 1), 'Episode 9 Returns');
});
