// How Home's rows share a line. Run with `npm test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { linesOf } from '../src/lib/home-rows.ts';

const rows = (counts) => Object.entries(counts).map(([id, count]) => ({ id, count }));
const names = (lines) => lines.map((line) => line.map((cell) => cell.row).join('+'));
const near = (a, b) => assert.ok(Math.abs(a - b) < 0.001, `${a} is not ${b}`);

test('full rows each have a line of their own', () => {
	const lines = linesOf(rows({ continue: 4, thisweek: 9, shelves: 5, because: 20 }));
	assert.deepEqual(names(lines), ['continue', 'thisweek', 'shelves', 'because']);
	assert.deepEqual(
		lines.map(([cell]) => [cell.part, cell.cards]),
		[
			[1, 4],
			[1, 6],
			[1, 5],
			[1, 4]
		]
	);
});

test('two short rows stand side by side and fill the line', () => {
	const [line, ...others] = linesOf(rows({ continue: 1, shelves: 3, activity: 5, because: 20 }));
	assert.deepEqual(names([line, ...others]), ['continue+shelves', 'activity+because']);
	near(line[0].part + line[1].part, 1);
	near(line[0].cards, 1);
	near(line[1].cards, 3);
	// Activity has half, and the long row scrolls in the other.
	near(others[0][0].part, 0.5);
	near(others[0][1].cards, 2);
});

test('a long row takes what a short one leaves, and scrolls', () => {
	const [line] = linesOf(rows({ continue: 1, thisweek: 12 }));
	near(line[1].part, 0.75);
	near(line[1].cards, 4.5);
});

test('Reading and Activity share a line, whichever comes first', () => {
	for (const [reading, activity] of [
		[1, 5],
		[30, 5]
	]) {
		const line = linesOf(rows({ reading, activity }))[0];
		assert.deepEqual(names([line]), ['reading+activity']);
		near(line[0].part + line[1].part, 1);
	}
	const line = linesOf(rows({ activity: 5, reading: 30 }))[0];
	assert.deepEqual(names([line]), ['activity+reading']);
	near(line[1].cards, 3);
});

test('a row alone grows only so far, and no line is a list of headings', () => {
	const [[alone]] = linesOf(rows({ continue: 1 }));
	near(alone.part, 0.25 * 1.35);
	near(alone.cards, 1);
	const lines = linesOf(rows({ continue: 1, thisweek: 1, reading: 1, recent: 1 }));
	assert.deepEqual(names(lines), ['continue+thisweek+reading', 'recent']);
	assert.deepEqual(linesOf([]), []);
});
