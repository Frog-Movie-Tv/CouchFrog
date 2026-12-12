// The first page draws its lower parts in turns (lib/pace.ts). These hold
// the order, that a part can leave the line, and that the end of the wait
// draws everything and lets nothing wait again.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { turns } from '#lib/pace';

/** A line whose turns are taken by hand. */
function line() {
	const steps = [];
	const drawn = [];
	const t = turns((step) => steps.push(step));
	return { t, drawn, tick: () => steps.shift()?.(), draw: (name) => () => drawn.push(name) };
}

test('parts are drawn one per turn, in the order they came', () => {
	const { t, drawn, tick, draw } = line();
	t.take(draw('a'));
	t.take(draw('b'));
	t.take(draw('c'));
	assert.deepEqual(drawn, []);
	tick();
	assert.deepEqual(drawn, ['a']);
	tick();
	tick();
	assert.deepEqual(drawn, ['a', 'b', 'c']);
});

test('a part that came later still gets its turn', () => {
	const { t, drawn, tick, draw } = line();
	t.take(draw('a'));
	tick();
	tick();
	t.take(draw('b'));
	tick();
	assert.deepEqual(drawn, ['a', 'b']);
});

test('a part that left the line is never drawn', () => {
	const { t, drawn, tick, draw } = line();
	t.take(draw('a'));
	const leave = t.take(draw('b'));
	t.take(draw('c'));
	leave();
	tick();
	tick();
	tick();
	assert.deepEqual(drawn, ['a', 'c']);
});

test('a held line draws nothing until it is released, then one per turn', () => {
	const steps = [];
	const drawn = [];
	const t = turns((step) => steps.push(step), true);
	t.take(() => drawn.push('a'));
	const leave = t.take(() => drawn.push('b'));
	t.take(() => drawn.push('c'));
	assert.equal(steps.length, 0, 'nothing is scheduled while it is held');
	leave();
	t.release();
	steps.shift()();
	assert.deepEqual(drawn, ['a']);
	steps.shift()();
	assert.deepEqual(drawn, ['a', 'c']);
	// What comes after the release gets its turn like any other.
	steps.shift()?.();
	t.take(() => drawn.push('d'));
	steps.shift()();
	assert.deepEqual(drawn, ['a', 'c', 'd']);
});

test('the end of the wait draws what is left, and what comes after draws at once', () => {
	const { t, drawn, tick, draw } = line();
	t.take(draw('a'));
	t.take(draw('b'));
	tick();
	t.end();
	assert.deepEqual(drawn, ['a', 'b']);
	assert.equal(t.waiting, false);
	t.take(draw('c'));
	assert.deepEqual(drawn, ['a', 'b', 'c']);
	tick();
	assert.deepEqual(drawn, ['a', 'b', 'c']);
});
