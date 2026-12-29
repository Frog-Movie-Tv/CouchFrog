// Where the cards of Home's carousel stand. Run with `npm test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
	archPoint,
	away,
	cardPoint,
	cardWidth,
	inView,
	landed,
	onCard,
	OPENING_S,
	TALL,
	wrap
} from '../src/lib/carousel.ts';

test('the strip is a ring, and the shortest way round is taken', () => {
	assert.equal(wrap(-1, 8), 7);
	assert.equal(wrap(8.25, 8), 0.25);
	assert.equal(away(7, 0, 8), -1);
	assert.equal(away(1, 7.5, 8), 1.5);
});

test('every card stands straight and upright, on one line', () => {
	for (const d of [-3, -1, 0, 0.4, 2]) {
		const at = (sx, sy) => cardPoint(d, sx, sy, 300);
		const [[left, top], [right, level]] = [at(-0.5, -0.5), at(0.5, -0.5)];
		assert.equal(top, level);
		assert.equal(at(-0.5, 0.5)[0], left);
		assert.equal(at(0.5, 0.5)[1], -top);
		assert.ok(right < cardPoint(d + 1, -0.5, 0, 300)[0], 'never over its neighbour');
	}
});

test('a card never outgrows the room it has', () => {
	assert.equal(cardWidth(1440, 1000), 1440 * 0.2);
	assert.ok(cardWidth(1920, 336) * TALL <= 300);
	assert.ok(cardWidth(390, 0) > 0);
});

test('a title alone is drawn once, a few go round the whole width', () => {
	assert.deepEqual(inView(0, 1, 300, 1440), [[0, -0]]);
	const three = inView(0, 3, 300, 1440);
	assert.ok(three.length > 3);
	assert.ok(three.every(([card]) => card >= 0 && card < 3));
});

test('the pointer finds the card under it', () => {
	assert.ok(onCard(0, 0, 0, 300));
	assert.ok(!onCard(0, 0, 1, 300));
	assert.ok(onCard(0, 200, 0, 300));
	const [x, y] = cardPoint(1, 0.3, 0.3, 300);
	assert.ok(onCard(x, y, 1, 300));
	assert.ok(!onCard(0, 400, 0, 300));
});

test('the opening ends with every card on the strip', () => {
	for (const d of [-4, 0, 4]) {
		assert.equal(landed(d, 0), 0);
		assert.equal(landed(d, OPENING_S), 1);
		assert.ok(archPoint(d, 0, 0, 1, 1440, 900).every(Number.isFinite));
	}
});
