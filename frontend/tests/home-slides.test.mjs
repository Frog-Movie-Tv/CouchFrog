// What goes round in Home's carousel. Run with `npm test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { keepOrder, MAX_SLIDES, slidesOf } from '../src/lib/home-slides.ts';

const item = (id) => ({ id });
const none = { events: [], next: [], soon: [], recommended: [], featured: [] };
const keys = (slides) => slides.map((s) => s.key);

test('kinds take turns, and a title goes round once', () => {
	const slides = slidesOf({
		events: [{ slug: 'dune', title: item(1) }],
		next: [{ item: item(2) }, { item: item(3) }],
		soon: [{ item: item(1) }, { item: item(4) }],
		recommended: [{ id: 9, item: item(5) }],
		featured: [{ item: item(6), rank: 1 }]
	});
	assert.deepEqual(keys(slides), [
		'event:dune',
		'next:2',
		'soon:4',
		'rec:9',
		'featured:6',
		'next:3'
	]);
});

test('a long list stops at the most there may be, and nothing is nothing', () => {
	const next = Array.from({ length: 20 }, (_, i) => ({ item: item(i) }));
	assert.equal(slidesOf({ ...none, next }).length, MAX_SLIDES);
	assert.deepEqual(slidesOf(none), []);
});

test('reading Home again leaves the others where they are', () => {
	const slides = (...ids) => slidesOf({ ...none, next: ids.map((id) => ({ item: item(id) })) });
	assert.deepEqual(keys(keepOrder(slides(1, 2, 3), slides(3, 1, 2))), [
		'next:1',
		'next:2',
		'next:3'
	]);
	// Answered: gone, and what is new stands in its place.
	assert.deepEqual(keys(keepOrder(slides(1, 2, 3), slides(4, 3, 1))), [
		'next:1',
		'next:4',
		'next:3'
	]);
	assert.deepEqual(keys(keepOrder(slides(1, 2, 3), slides(3, 1))), ['next:1', 'next:3']);
	assert.deepEqual(keys(keepOrder([], slides(1, 2))), ['next:1', 'next:2']);
});
