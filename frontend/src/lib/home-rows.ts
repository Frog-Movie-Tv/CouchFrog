/**
 * How Home's rows share the page's width on a computer. A row with a few
 * titles would leave most of its line empty, so the next one stands beside
 * it, and cards grow a little to fill what is still left. Pure, for the test
 * (`tests/home-rows.test.mjs`); a phone gives every row a line of its own.
 */

/** How many cards of a row fill the page. */
const ACROSS: Record<string, number> = { continue: 4, because: 4, shelves: 5 };
export const across = (row: string) => ACROSS[row] ?? 6;

/** The least of a line another row is worth starting in. */
const LEAST = 0.4;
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
	const lines: { row: string; need: number }[][] = [];
	let used = 1;
	rows.forEach((row, i) => {
		const line = lines.at(-1);
		// Activity is words, and fits any width. It never has a line to itself
		// while a row follows it, and Reading before it leaves it half.
		const halved =
			(line?.length === 1 && line[0].row === 'activity') ||
			(row.id === 'reading' && rows[i + 1]?.id === 'activity');
		const need =
			row.id === 'activity' ? LEAST : Math.min(halved ? 0.5 : 1, row.count / across(row.id));
		if (line && line.length < MOST && used + Math.min(need, LEAST) < 1.001) {
			line.push({ row: row.id, need });
			used += need;
			return;
		}
		lines.push([{ row: row.id, need }]);
		used = need;
	});
	return lines.map((line) => {
		const total = line.reduce((sum, cell) => sum + cell.need, 0);
		// One takes what the others leave: Activity, or a row that scrolls.
		const words = line.findIndex((cell) => cell.row === 'activity');
		const rest = words >= 0 ? words : total > 1 ? line.length - 1 : -1;
		const grown = rest >= 0 ? 1 : Math.min(1 / total, GROWS);
		return line.map(({ row, need }, i) => {
			const part = i === rest ? 1 - (total - need) : need * grown;
			return { row, part, cards: (part / grown) * across(row) };
		});
	});
}
