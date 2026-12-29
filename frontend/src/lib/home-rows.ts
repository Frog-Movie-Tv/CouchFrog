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
			const shown = long ? Math.floor((1 - total) * across(long.row) + 0.001) : 0;
			if (!long || shown < 2) continue;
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
		return line.map(({ row, need }) => ({
			row,
			part: row === 'activity' ? 1 - pictures * grown : need * grown,
			cards: need * across(row)
		}));
	});
}
