// The words and numbers of an event: the countdown, the lines, which one Home
// shows and whether the confetti plays. Run with `npm test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
	chosen,
	clockParts,
	inDays,
	label,
	listLine,
	opening,
	shouldCelebrate
} from '../src/lib/events.ts';

test('the clock counts down and never below zero', () => {
	assert.deepEqual(clockParts(((2 * 24 + 3) * 3600 + 4 * 60 + 5) * 1000 + 999), {
		days: 2,
		hours: 3,
		minutes: 4,
		seconds: 5
	});
	assert.deepEqual(clockParts(-5000), { days: 0, hours: 0, minutes: 0, seconds: 0 });
});

test('the label says where and when, then that it is out', () => {
	assert.equal(
		label({ opens: 'cinemas', day: '2026-12-16' }, false),
		'Event · In cinemas 16 December'
	);
	assert.equal(
		label({ opens: 'season', day: '2026-12-16' }, false),
		'Event · New season 16 December'
	);
	assert.equal(label({ opens: 'cinemas', day: '2026-12-16' }, true), 'Out now · In cinemas');
});

test('the hero says only where and when before zero', () => {
	assert.equal(opening({ opens: 'cinemas', day: '2026-12-16' }), 'In cinemas 16 December');
	assert.equal(opening({ opens: 'streaming', day: '2027-01-02' }), 'Streaming 2 January');
});

test('the confetti plays once, after zero, before the event is over', () => {
	const zero = Date.parse('2026-12-16T00:00:00Z');
	const e = (fields) => ({
		zero: '2026-12-16T00:00:00Z',
		ends_at: '2026-12-23T00:00:00Z',
		seen: false,
		hidden: false,
		...fields
	});
	assert.equal(shouldCelebrate(e({}), zero - 1), false, 'not before zero');
	assert.equal(shouldCelebrate(e({}), zero), true);
	assert.equal(shouldCelebrate(e({ seen: true }), zero + 1000), false, 'once');
	assert.equal(shouldCelebrate(e({ hidden: true }), zero + 1000), false, 'not when hidden');
	assert.equal(shouldCelebrate(e({}), Date.parse('2026-12-23T00:00:00Z')), false, 'not once over');
});

test('Home shows the event chosen, else the nearest', () => {
	const events = [{ slug: 'doomsday' }, { slug: 'severance' }];
	assert.equal(chosen(events, null)?.slug, 'doomsday');
	assert.equal(chosen(events, 'severance')?.slug, 'severance');
	assert.equal(chosen(events, 'gone')?.slug, 'doomsday', 'a choice no longer on Home');
	assert.equal(chosen([], 'severance'), undefined);
});

test('days are counted the way people say them', () => {
	const zero = '2026-12-16T00:00:00Z';
	const at = (iso) => Date.parse(iso);
	assert.equal(inDays(zero, at('2026-12-16T00:00:00Z')), 'Today');
	assert.equal(inDays(zero, at('2026-12-15T08:00:00Z')), 'Tomorrow');
	assert.equal(inDays(zero, at('2026-12-13T00:00:00Z')), 'In 3 days');
});

test('the Events list says when, and then since when', () => {
	const e = (fields) => ({
		opens: 'cinemas',
		day: '2026-12-16',
		zero: '2026-12-16T00:00:00Z',
		shows_from: '2026-11-01T00:00:00Z',
		...fields
	});
	const now = Date.parse('2026-12-13T00:00:00Z');
	assert.equal(listLine(e({ phase: 'live' }), now), 'In 3 days · In cinemas 16 December');
	assert.equal(listLine(e({ phase: 'premiered' }), now), 'Out since 16 December');
	assert.equal(listLine(e({ phase: 'past' }), now), 'Opened 16 December');
	assert.match(listLine(e({ phase: 'scheduled' }), now), /^Shows on Home from 1 November$/);
});
