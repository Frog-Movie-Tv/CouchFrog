/**
 * Shelves drawn as a bookcase: how thick each title's spine is, how many stand
 * face out, the orders a shelf's titles can be put in, and when a
 * watchlist is done. Pure, so `tests/books.test.mjs` runs it without a browser.
 */
import { runtime } from './duration';

/** The thinnest spine, for anything 45 minutes or shorter. */
export const THIN = 13;
/** The thickest, for two hundred hours and more. */
export const THICK = 42;
const SHORT = 45;
const LONG = 12000;

/**
 * A spine's width in pixels from the title's whole length. Logarithmic, so a
 * short series still reads thicker than a long film without One Piece taking
 * the shelf; the curve spreads films apart, where most of a shelf sits. A
 * title with no known length stands at a film's width.
 */
export function spineWidth(minutes: number): number {
	if (!minutes || minutes <= 0) return 20;
	const at = Math.log(Math.max(minutes, SHORT) / SHORT) / Math.log(LONG / SHORT);
	return Math.round(THIN + (THICK - THIN) * Math.min(1, at) ** 0.7);
}

/** How tall a spine stands, as part of a poster's height. One height per
 *  kind of title, so a shelf of films reads as a set rather than at random,
 *  and a mixed shelf still tells a show from a film by its height. */
export function spineHeight(kind: string): number {
	return SPINE_HEIGHT[kind] ?? 0.88;
}

const SPINE_HEIGHT: Record<string, number> = {
	movie: 0.84,
	tv: 0.92,
	manga: 0.86,
	book: 0.88
};

/** The thinnest spine on the Bookshelf, where nothing is as slight as a short film. */
const PAMPHLET = 18;

/**
 * A spine's width for something read: a book by its pages, manga by its
 * chapters, both on a log scale so a doorstop or a long-running series reads
 * thick without taking the shelf. Neither known stands at an ordinary novel's.
 */
export function readWidth(pages: number | null | undefined, chapters: number): number {
	const [n, short, long] = pages && pages > 0 ? [pages, 80, 1500] : [chapters, 5, 1200];
	if (!n || n <= 0) return 26;
	const at = Math.log(Math.max(n, short) / short) / Math.log(long / short);
	return Math.round(PAMPHLET + (THICK - PAMPHLET) * Math.min(1, at) ** 0.8);
}

/**
 * Titles in their order onto shelves `room` pixels wide, `gap` between
 * spines. A spine wider than a whole shelf still gets one to itself.
 */
export function rowsOf<T>(items: T[], width: (t: T) => number, room: number, gap: number): T[][] {
	const rows: T[][] = [];
	let row: T[] = [];
	let used = 0;
	for (const item of items) {
		const w = width(item);
		if (row.length && used + gap + w > room) {
			rows.push(row);
			row = [];
			used = 0;
		}
		used += (row.length ? gap : 0) + w;
		row.push(item);
	}
	if (row.length) rows.push(row);
	return rows;
}

export interface Standing<T> {
	/** Face out, first in the shelf's order. */
	faces: T[];
	/** By their spines, after. */
	spines: T[];
	/** What does not fit, lying in a pile. */
	rest: number;
}

/**
 * What stands on a shelf `width` pixels wide: up to three-fifths of it face
 * out (never fewer than three), spines in what is left, and the rest counted.
 * `room` is kept free at the end for the pile and the empty spine after it.
 */
export function stand<T extends { minutes: number }>(
	books: T[],
	total: number,
	width: number,
	face: number,
	gap: number,
	room = 120
): Standing<T> {
	const space = Math.max(0, width - room);
	const fit = Math.max(3, Math.floor((space * 0.6 + gap) / (face + gap)));
	const faces = books.slice(0, Math.min(books.length, fit));
	let free = space - faces.length * (face + gap);
	const spines: T[] = [];
	for (const book of books.slice(faces.length)) {
		const w = spineWidth(book.minutes) + 3;
		if (free < w) break;
		free -= w;
		spines.push(book);
	}
	return { faces, spines, rest: Math.max(0, total - faces.length - spines.length) };
}

export type ShelfFilter = 'all' | 'watchlist' | 'manual' | 'smart';

interface ShelfLike {
	kind: 'manual' | 'smart' | 'watchlist';
}

export function shown(shelf: ShelfLike, filter: ShelfFilter): boolean {
	return filter === 'all' || shelf.kind === filter;
}

export type ItemSort = 'order' | 'year' | 'name' | 'short' | 'long';

interface ItemLike {
	id: number;
	name: string;
	release_date: string | null;
}

interface LengthLike {
	left: number;
	watched: boolean;
}

/**
 * A shelf's titles in the order asked for. Year goes newest first unless
 * `oldest`; undated titles go last either way. Shortest and longest go by
 * what is left to watch, with anything watched at the end.
 */
export function sortItems<T extends ItemLike>(
	items: T[],
	by: ItemSort,
	lengths: Record<string, LengthLike>,
	oldest = false
): T[] {
	const list = [...items];
	const left = (i: T) => lengths[String(i.id)]?.left ?? 0;
	const done = (i: T) => Number(lengths[String(i.id)]?.watched ?? false);
	const year = (i: T) => (i.release_date ? Number(i.release_date.slice(0, 4)) : NaN);
	if (by === 'year')
		list.sort((a, b) => {
			const ya = year(a),
				yb = year(b);
			if (Number.isNaN(ya) || Number.isNaN(yb))
				return Number(Number.isNaN(ya)) - Number(Number.isNaN(yb));
			return oldest ? ya - yb : yb - ya;
		});
	if (by === 'name') list.sort((a, b) => a.name.localeCompare(b.name));
	if (by === 'short') list.sort((a, b) => done(a) - done(b) || left(a) - left(b));
	if (by === 'long') list.sort((a, b) => done(a) - done(b) || left(b) - left(a));
	return list;
}

/** The day a watchlist is done at `hours` a day, starting today. */
export function doneBy(minutesLeft: number, hours: number, today: Date): Date {
	const days = Math.ceil(minutesLeft / (hours * 60));
	const day = new Date(today);
	day.setDate(day.getDate() + days);
	return day;
}

/** A title standing on a shelf, as far as the Shelves page is told. */
export interface Stood {
	kind: string;
	/** The year it came out, as four digits. */
	year: string | null;
	/** Its whole length in minutes, and what is left of it to watch. */
	minutes: number;
	left: number;
	/** Seen, when the answer says so itself. */
	watched?: boolean;
}

/** Something watched, not read: only these have a length and a "seen". */
const watchable = (kind: string) => kind === 'movie' || kind === 'tv';

/**
 * Whether a title standing on a shelf has been seen. The Shelves page is told
 * a length and what is left, so: something with a length and nothing left.
 * A show with nothing left that is not out yet has nothing out, not nothing
 * to see, and the year is all there is to tell that by.
 */
export function seenOnShelf(book: Stood, thisYear: number): boolean {
	if (typeof book.watched === 'boolean') return book.watched;
	if (!watchable(book.kind) || book.minutes <= 0 || book.left > 0) return false;
	if (book.kind !== 'tv') return true;
	return !!book.year && Number(book.year) <= thisYear;
}

/** The first title on a shelf with something left to watch that is out. */
export function nextOnShelf<T extends Stood>(books: T[], thisYear: number): T | null {
	return books.find((b) => b.left > 0 && (!b.year || Number(b.year) <= thisYear)) ?? null;
}

export interface ShelfTally {
	/** How many are seen; null when not every title is known, or some are read. */
	seen: number | null;
	/** How much of the shelf is watched, 0 to 1; null when nothing says. */
	share: number | null;
}

/**
 * What can be said of a whole shelf from the titles the Shelves page is sent:
 * it gets the first 48, so a count of seen titles is only said for a shelf
 * that is all there, and only of films and shows.
 */
export function tallyOf(
	books: Stood[],
	count: number,
	minutes: { total: number; left: number } | undefined,
	thisYear: number
): ShelfTally {
	const whole = count > 0 && books.length >= count && books.every((b) => watchable(b.kind));
	const seen = whole ? books.filter((b) => seenOnShelf(b, thisYear)).length : null;
	const share =
		seen !== null
			? seen / count
			: minutes && minutes.total > 0
				? 1 - minutes.left / minutes.total
				: null;
	return { seen, share };
}

/** "31h", or "1h 43m" under ten hours, where the minutes still say something. */
export function timeLeft(minutes: number): string {
	return minutes >= 600 ? `${Math.round(minutes / 60)}h` : runtime(minutes);
}

/**
 * What a shelf says of itself after its count: how many are left when it is
 * nearly done, how many are seen on a smart shelf (its titles come and go by
 * its rules, so hours left say little), else the time left to watch. Empty
 * when the answer holds none of it.
 */
export function shelfNote(
	count: number,
	tally: ShelfTally,
	minutesLeft: number,
	smart: boolean
): string {
	const seen = tally.seen;
	if (seen !== null) {
		const unseen = count - seen;
		if (unseen === 0) return 'all seen';
		if (unseen <= 3) return `${unseen} left to see`;
		if (smart && seen > 0) return `${seen} seen`;
	}
	if (minutesLeft > 0) return `${timeLeft(minutesLeft)} left`;
	return seen ? `${seen} seen` : '';
}

/**
 * The covers that stand face out where `fit` places are free, and how many
 * titles the last place stands for when the shelf holds more than fit.
 */
export function faceOut<T>(covers: T[], total: number, fit: number): { covers: T[]; rest: number } {
	const places = Math.max(1, fit);
	const shown = covers.slice(0, total > places ? places - 1 : places);
	return { covers: shown, rest: Math.max(0, total - shown.length) };
}

/**
 * How many different titles stand on these shelves, a title on two of them
 * counted once. Null when a shelf holds more than the page was sent, since
 * the rest of it cannot be told apart from what is already counted.
 */
export function titlesOn(shelves: { count: number; books?: { id: number }[] }[]): number | null {
	const ids = new Set<number>();
	for (const shelf of shelves) {
		const books = shelf.books ?? [];
		if (books.length < shelf.count) return null;
		for (const book of books) ids.add(book.id);
	}
	return ids.size;
}
