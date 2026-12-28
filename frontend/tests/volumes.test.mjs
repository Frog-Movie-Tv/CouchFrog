// A manga's volumes, as ticks and as words. Run with `npm test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { activityAmount, activityLine } from '../src/lib/activity.ts';
import { editionNamed, tickable, volumeRead, volumesNamed } from '../src/lib/volumes.ts';

const book = (first, last) => ({ position: 2, name: 'Monster, Vol. 2', chapters: [first, last] });

test('a volume is read once its last chapter is', () => {
	const at = (chapter, completed = false) => ({ chapter, completed });
	assert.equal(volumeRead(book(9, 16), at(15)), false);
	assert.equal(volumeRead(book(9, 16), at(16)), true);
	assert.equal(volumeRead(book(9, 16), at(0, true)), true);
	assert.equal(volumeRead({ position: 2, name: 'Monster' }, at(99, true)), false);
});

test('one whose chapters nobody has listed is read by hand', () => {
	const berserk = (position) => ({ position, name: 'Berserk' });
	const at = { chapter: 0, completed: false, volume: { number: 3, of: 0, by_hand: true } };
	assert.equal(volumeRead(berserk(3), at, true), true);
	assert.equal(volumeRead(berserk(4), at, true), false);
	assert.equal(volumeRead(berserk(4), { ...at, completed: true }, true), true);
	// Counted from chapters, a volume says nothing of a printing by hand.
	assert.equal(volumeRead(berserk(3), { ...at, volume: { number: 3, of: 0 } }, true), false);
	assert.equal(tickable(berserk(3)), false);
	assert.equal(tickable(berserk(0), true), false);
	assert.equal(tickable(berserk(2.5), true), false);
});

test('volumes finished in a day are named', () => {
	assert.equal(volumesNamed([3]), 'Volume 3');
	assert.equal(volumesNamed([3, 4]), 'Volumes 3 and 4');
	assert.equal(volumesNamed([3, 4, 5, 6]), 'Volumes 3–6');
	assert.equal(volumesNamed([1, 2, 3, 5]), 'Volumes 1–3, 5');
	const item = {
		title: { id: 2, kind: 'manga', name: 'Berserk', poster_path: null },
		did: 'watched',
		episodes: 9,
		season: null,
		episode: null
	};
	assert.equal(activityLine({ ...item, volumes: [3] }), 'finished volume 3 of Berserk');
	assert.equal(activityAmount({ ...item, volumes: [3] }), 'Volume 3');
	assert.equal(
		activityLine({ ...item, volumes: [2], edition: 'Berserk Deluxe Edition' }),
		'finished volume 2 of Berserk Deluxe Edition'
	);
	assert.equal(activityLine(item), 'read 9 chapters of Berserk');
	assert.equal(
		activityLine({ ...item, did: 'finished', volumes: [3] }),
		'completed the manga Berserk'
	);
});

test('a printing goes by its own name', () => {
	assert.equal(editionNamed('Naruto (3-in-1 Edition)', 'Naruto'), '3-in-1 Edition');
	assert.equal(editionNamed('One Piece 3-in-1 Omnibus', 'One Piece'), '3-in-1 Omnibus');
	assert.equal(editionNamed('Hellsing Deluxe', 'HELLSING'), 'Deluxe');
	assert.equal(
		editionNamed('Stone Ocean Deluxe', "JoJo's Bizarre Adventure"),
		'Stone Ocean Deluxe'
	);
	assert.equal(editionNamed('Naruto', 'Naruto'), 'Naruto');
});
