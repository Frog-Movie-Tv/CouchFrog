/**
 * How Home's rows share the page's width on a computer. A row with a few
 * titles would leave most of its line empty, so the next one stands beside
 * it, and cards grow a little to fill what is still left. A row that scrolls
 * has the page's width, unless the line beside it would stand mostly empty:
 * then it fills that line, in whole cards. Pure, for the test
 * (`tests/home-rows.test.mjs`); a phone gives every row a line of its own.
 */

/** How many cards of a row fill the page. */
const ACROSS: Record<string, number> = { continue: 4, shelves: 5 };
export const across = (row: string) => ACROSS[row] ?? 6;

/** What Activity needs of a line: it is words, and fits any width over this. */
const WORDS = 0.4;
/** How much larger a card may get to fill its line. */
const GROWS = 1.35;
/** More rows than this on a line is a list of headings. */
const MOST = 3;

/** What a row's cards are: a picture lying down, a cover, a fan of covers. */
const shapeOf = (row: string) =>
	row === 'continue' ? 'lying' : row === 'shelves' ? 'fan' : row === 'activity' ? 'words' : 'cover';
/** A lying picture (16:10) this many covers (2:3) wide is as tall as one. */
const LYING = 2.4;
/** How many of each fill the page where both stand on one line, as tall as
 *  each other: between what each is with a line of its own. */
const MIXED = { lying: 3.45, cover: LYING * 3.45 };
/** On such a line a cover is never wider than the page shared by this many. */
const WIDEST = 7.5;

export interface Row {
	id: string;
	/** How many cards it has. */
	count: number;
}

export interface Cell {
	row: string;
	/** Its part of the line, of 1. */
	part: number;
	/** How many cards fill that part. */
	cards: number;
	/** On a line of lying pictures and covers: how many covers wide its cards
	 *  are, so that all of them are one height (`columnsOf`). */
	unit?: number;
}

export function linesOf(rows: Row[]): Cell[][] {
	const lines: { row: string; need: number; scrolls: boolean }[][] = [];
	let used = 1;
	for (const row of rows) {
		const line = lines.at(-1);
		const need = row.id === 'activity' ? WORDS : Math.min(1, row.count / across(row.id));
		const cell = { row: row.id, need, scrolls: row.count > across(row.id) };
		if (line && line.length < MOST && used + need < 1.001) {
			line.push(cell);
			used += need;
			continue;
		}
		lines.push([cell]);
		used = need;
	}
	// A line its cards cannot fill by growing (one cover between two full
	// rows) takes the scrolling row after it, else the one before, which
	// shows as many whole cards as the line has left.
	for (let i = 0; i < lines.length; i++) {
		const line = lines[i];
		const total = line.reduce((sum, cell) => sum + cell.need, 0);
		const words = line.some((cell) => cell.row === 'activity');
		if (words || total * GROWS >= 1 || line.length >= MOST) continue;
		for (const j of [i + 1, i - 1]) {
			const long = lines[j]?.length === 1 && lines[j][0].scrolls ? lines[j][0] : null;
			if (!long) continue;
			// A fan has a height of its own: it stands only beside fans.
			const shapes = new Set([...line, long].map((cell) => shapeOf(cell.row)));
			if (shapes.has('fan') && shapes.size > 1) continue;
			const wide = (row: string) =>
				shapes.size > 1 ? MIXED[shapeOf(row) as keyof typeof MIXED] : across(row);
			const taken = line.reduce(
				(sum, cell) => sum + (cell.need * across(cell.row)) / wide(cell.row),
				0
			);
			const shown = Math.floor((1 - taken) * wide(long.row) + 0.001);
			if (shown < 2) continue;
			const cell = { ...long, need: shown / across(long.row) };
			lines.splice(Math.min(i, j), 2, j > i ? [...line, cell] : [cell, ...line]);
			i = Math.min(i, j);
			break;
		}
	}
	return lines.map((line) => {
		// Activity takes what the pictures leave, and they grow only so far
		// that it keeps what it needs.
		const words = line.some((cell) => cell.row === 'activity');
		const pictures = line.reduce((sum, cell) => sum + (cell.row === 'activity' ? 0 : cell.need), 0);
		const grown = Math.min((words ? 1 - WORDS : 1) / pictures, GROWS);
		// Lying pictures and covers on one line are one height, or the room
		// under the lower ones stood empty.
		const shapes = new Set(line.map((cell) => shapeOf(cell.row)));
		const mixed = shapes.has('lying') && shapes.has('cover') && !shapes.has('fan');
		return line.map(({ row, need }) => ({
			row,
			part: row === 'activity' ? 1 - pictures * grown : need * grown,
			cards: need * across(row),
			...(mixed && row !== 'activity' ? { unit: shapeOf(row) === 'lying' ? LYING : 1 } : {})
		}));
	});
}

/**
 * A line's columns, as CSS. Shares of the line as a rule. Where lying
 * pictures and covers meet, each column is its cards at one height: a cover
 * `u` wide and a lying picture 2.4 of that, which fill the line up to a
 * largest size. Every column counts the gap after its last card as its own
 * (`HomeFeed`'s `.line-of`), which is what makes the sum come out. A cover
 * alone keeps room for its row's name (`--head`): it is narrower here than
 * "Continue reading", which stood on two lines and pushed the cover down.
 */
export function columnsOf(line: Cell[]): string {
	const u = unitOf(line, '100%');
	if (!u) return line.map((cell) => `${cell.part}fr`).join(' ');
	return line
		.map((cell) => {
			if (!cell.unit) return 'minmax(0, 1fr)';
			const column = `calc(${cell.cards} * (${cell.unit} * ${u} + var(--gap)))`;
			return alone(cell) ? `max(${column}, calc(var(--head) + var(--gap)))` : column;
		})
		.join(' ');
}

/** How wide a card is on such a line, said from inside the line (which is a
 *  container): a cover alone stands in a column wider than itself. */
export function cardOf(line: Cell[], cell: Cell): string | undefined {
	const u = cell.unit && unitOf(line, '100cqw');
	return u ? `calc(${cell.unit} * ${u})` : undefined;
}

const alone = (cell: Cell) => cell.unit === 1 && cell.cards <= 1;

/** A cover's width on a line of lying pictures and covers, `whole` being the
 *  line's own width as CSS says it there. */
function unitOf(line: Cell[], whole: string): string | null {
	const pictures = line.filter((cell) => cell.unit);
	if (!pictures.length) return null;
	const sum = (of: Cell[], what: (cell: Cell) => number) =>
		of.reduce((n, cell) => n + what(cell), 0);
	const between = `${line.length - 1} * (var(--between) - var(--gap))`;
	const fill = (of: Cell[], held: number) =>
		`(${whole} - ${between} - ${sum(of, (cell) => cell.cards)} * var(--gap) - ${held} * (var(--head) + var(--gap))) / ${sum(of, (cell) => cell.cards * cell.unit!)}`;
	const rest = pictures.filter((cell) => !alone(cell));
	const words = pictures.length < line.length;
	const widest = `(${whole} - var(--gap)) / ${words ? MIXED.cover : WIDEST}`;
	// Activity takes what is left, so beside it nothing has to fill.
	return words
		? `(${widest})`
		: `min(${fill(pictures, 0)}, ${fill(rest, pictures.length - rest.length)}, ${widest})`;
}
