// How Home's rows share a line. Run with `npm test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { cardOf, columnsOf, linesOf } from '../src/lib/home-rows.ts';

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
			[1, 6]
		]
	);
});

test('a line left mostly empty takes the scrolling row beside it, in whole cards', () => {
	// One cover between two full rows had most of a line to itself.
	const after = linesOf(rows({ shelves: 5, thisweek: 1, because: 14 }));
	assert.deepEqual(names(after), ['shelves', 'thisweek+because']);
	near(after[1][0].cards, 1);
	near(after[1][1].cards, 5);
	near(after[1][0].part + after[1][1].part, 1);
	// With none after it, the one before.
	const before = linesOf(rows({ because: 14, thisweek: 1, shelves: 5 }));
	assert.deepEqual(names(before), ['because+thisweek', 'shelves']);
	// Four across leaves three, and the cards grow to the line's end.
	const [[one, three]] = linesOf(rows({ thisweek: 1, continue: 9 }));
	near(three.cards, 3);
	near(one.part + three.part, 1);
	// A row that fills its line by growing keeps it, and so does a full one.
	assert.deepEqual(names(linesOf(rows({ continue: 3, because: 14 }))), ['continue', 'because']);
	assert.deepEqual(names(linesOf(rows({ thisweek: 1, shelves: 5 }))), ['thisweek', 'shelves']);
	// Each scrolling row fills one line only.
	assert.deepEqual(names(linesOf(rows({ thisweek: 1, because: 14, recent: 1 }))), [
		'thisweek+because',
		'recent'
	]);
});

test('lying pictures and covers on one line are one height', () => {
	// Three lying pictures stood beside a cover half again as tall.
	const [line] = linesOf(rows({ continue: 6, reading: 1 }));
	assert.deepEqual(names([line]), ['continue+reading']);
	assert.deepEqual(
		line.map((cell) => [cell.cards, cell.unit]),
		[
			[3, 2.4],
			[1, 1]
		]
	);
	// A cover u wide, a lying picture 2.4 of that: 3 × 2.4 + 1 covers fill it.
	const columns = columnsOf(line);
	assert.match(
		columns,
		/^calc\(3 \* \(2\.4 \* min\(.+ \/ 8\.2, .+ \/ 7\.\d+, .+\) \+ var\(--gap\)\)\) max\(calc\(1 \* \(1 \* min/
	);
	// A cover alone keeps room for its row's name, and is no wider for it.
	assert.match(columns, /, calc\(var\(--head\) \+ var\(--gap\)\)\)$/);
	assert.match(cardOf(line, line[1]), /^calc\(1 \* min\(\(100cqw - /);
	assert.match(cardOf(line, line[0]), /^calc\(2\.4 \* min\(\(100cqw - /);
	assert.equal(
		cardOf(...linesOf(rows({ thisweek: 1, because: 14 })).map((l) => [l, l[0]])[0]),
		undefined
	);
	// One lying picture takes five covers beside it, not six small ones.
	const [[lying, covers]] = linesOf(rows({ continue: 1, because: 14 }));
	assert.deepEqual([lying.cards, covers.cards], [1, 5]);
	// Activity has what such pictures leave.
	const beside = linesOf(rows({ activity: 5, continue: 1, thisweek: 1 }))[0];
	assert.match(columnsOf(beside), /^minmax\(0, 1fr\) calc\(1 \* \(2\.4 \* \(/);
	// A line of one shape is shares, as it was, and a fan stands beside fans only.
	assert.equal(
		columnsOf(linesOf(rows({ thisweek: 1, because: 14 }))[0]),
		'0.16666666666666666fr 0.8333333333333334fr'
	);
	assert.deepEqual(names(linesOf(rows({ thisweek: 1, shelves: 9 }))), ['thisweek', 'shelves']);
	assert.deepEqual(names(linesOf(rows({ shelves: 2, continue: 9 }))), ['shelves', 'continue']);
});

test('two short rows stand side by side and fill the line', () => {
	const [line, ...others] = linesOf(rows({ continue: 1, shelves: 3, activity: 5, because: 20 }));
	assert.deepEqual(names([line, ...others]), ['continue+shelves', 'activity', 'because']);
	near(line[0].part + line[1].part, 1);
	near(line[0].cards, 1);
	near(line[1].cards, 3);
	// Activity alone has the page's width.
	near(others[0][0].part, 1);
});

test('a row that scrolls keeps its line beside Activity and beside a row that fills its own', () => {
	assert.deepEqual(names(linesOf(rows({ activity: 5, continue: 5 }))), ['activity', 'continue']);
	assert.deepEqual(names(linesOf(rows({ shelves: 4, continue: 9 }))), ['shelves', 'continue']);
	assert.deepEqual(names(linesOf(rows({ shelves: 2, continue: 4 }))), ['shelves', 'continue']);
});

test('Activity stands beside a row that fits, whichever comes first', () => {
	for (const order of [
		{ activity: 5, continue: 2 },
		{ continue: 2, activity: 5 }
	]) {
		const [line] = linesOf(rows(order));
		assert.equal(line.length, 2);
		near(line[0].part + line[1].part, 1);
		near(line.find((cell) => cell.row === 'continue').cards, 2);
		// The pictures grow, and Activity keeps the least it needs.
		near(line.find((cell) => cell.row === 'activity').part, 0.4);
	}
	// One cover grows only so far; Activity has the rest of the line.
	const [[words, cover]] = linesOf(rows({ activity: 5, thisweek: 1 }));
	near(cover.part, (1 / 6) * 1.35);
	near(words.part + cover.part, 1);
});

test('every part is a real share of the line, in any order', () => {
	// Activity, a short row and a full one once made a part below nothing,
	// and the whole line fell apart.
	const ids = ['activity', 'thisweek', 'continue', 'shelves', 'reading', 'because'];
	for (let turn = 0; turn < ids.length; turn++) {
		const order = [...ids.slice(turn), ...ids.slice(0, turn)];
		for (const count of [1, 3, 12]) {
			for (const line of linesOf(order.map((id, i) => ({ id, count: i % 2 ? count : 1 })))) {
				const total = line.reduce((sum, cell) => sum + cell.part, 0);
				assert.ok(total < 1.001, `${order} at ${count}: a line of ${total}`);
				for (const cell of line) {
					const least = cell.row === 'activity' ? 0.399 : 0.1;
					assert.ok(cell.part > least, `${cell.row} has ${cell.part}`);
				}
			}
		}
	}
});

test('a row alone grows only so far, and no line is a list of headings', () => {
	const [[alone]] = linesOf(rows({ continue: 1 }));
	near(alone.part, 0.25 * 1.35);
	near(alone.cards, 1);
	const lines = linesOf(rows({ continue: 1, thisweek: 1, reading: 1, recent: 1 }));
	assert.deepEqual(names(lines), ['continue+thisweek+reading', 'recent']);
	assert.deepEqual(linesOf([]), []);
});
