// The words of a card on Home. Run with `npm test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { activityAmount, activityLine } from '../src/lib/activity.ts';

const item = (fields) => ({
	title: { id: 1, kind: 'tv', name: 'Dark', poster_path: null },
	did: 'watched',
	episodes: 0,
	season: null,
	episode: null,
	...fields
});

test('a finished show says so', () => {
	assert.equal(activityLine(item({ did: 'finished', episodes: 6 })), 'finished Dark');
});

test("a season's last episode completes the season", () => {
	assert.equal(
		activityLine(item({ episodes: 3, finished_season: 2 })),
		'completed season 2 of Dark'
	);
	assert.equal(activityAmount(item({ episodes: 3, finished_season: 2 })), 'Season 2');
});

test('a card says how much beside the name', () => {
	assert.equal(activityAmount(item({ episodes: 6 })), '6 episodes');
	assert.equal(activityAmount(item({ episodes: 1, season: 2, episode: 3 })), 'S2 E3');
	assert.equal(activityAmount(item({ title: { kind: 'movie', name: 'Heat' } })), 'Film');
	assert.equal(
		activityAmount(item({ title: { kind: 'manga', name: 'Berserk' }, episodes: 12 })),
		'12 chapters'
	);
	assert.equal(activityAmount(item({ did: 'planned', title: { kind: 'book' } })), null);
});

test('a binge is a count', () => {
	assert.equal(activityLine(item({ episodes: 6 })), 'watched 6 episodes of Dark');
});

test('one episode names itself', () => {
	assert.equal(activityLine(item({ episodes: 1, season: 2, episode: 3 })), 'watched S2 E3 of Dark');
});

test('a film is just its name', () => {
	assert.equal(activityLine(item({ title: { name: 'Heat' } })), 'watched Heat');
	assert.equal(activityLine(item({ did: 'rewatched', title: { name: 'Heat' } })), 'rewatched Heat');
});

test('a rewatch keeps the count', () => {
	assert.equal(
		activityLine(item({ did: 'rewatched', episodes: 3 })),
		'rewatched 3 episodes of Dark'
	);
});

test('a manga is read, by the chapter', () => {
	const berserk = { id: 2, kind: 'manga', name: 'Berserk', poster_path: null };
	assert.equal(activityLine(item({ title: berserk, episodes: 4 })), 'read 4 chapters of Berserk');
	assert.equal(
		activityLine(item({ title: berserk, episodes: 1, episode: 132 })),
		'read chapter 132 of Berserk'
	);
	assert.equal(
		activityLine(item({ title: berserk, episodes: 4, range: [45, 48] })),
		'read chapters 45–48 of Berserk'
	);
	assert.equal(
		activityLine(item({ title: berserk, volumes: [6] })),
		'finished volume 6 of Berserk'
	);
	assert.equal(
		activityLine(item({ title: berserk, did: 'finished' })),
		'completed the manga Berserk'
	);
	assert.equal(activityAmount(item({ title: berserk, did: 'finished' })), 'Completed');
	assert.equal(
		activityLine(item({ title: { ...berserk, light_novel: true }, did: 'finished' })),
		'completed the light novel Berserk'
	);
});

test('a book added with nothing read says what it is to them', () => {
	const dune = { id: 3, kind: 'book', name: 'Dune', poster_path: null };
	assert.equal(activityLine(item({ title: dune, did: 'started' })), 'started reading Dune');
	assert.equal(activityLine(item({ title: dune, did: 'planned' })), 'wants to read Dune');
});
