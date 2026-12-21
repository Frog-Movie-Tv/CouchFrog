/*
 * What the watch order card and view draw, from what `/api/t/{id}/watch-order`
 * answers. Pure, so `tests/watch-order.test.mjs` runs it without a page.
 */
import { sameTitle, type TitleRef } from './titles';
import type { Franchise, Kind, OrderEntry, OrderForm, SearchItem, SourceMaterial } from './types';

/** The word under an entry on the card: yours, in that order. */
export type Mark = 'here' | 'watched' | 'next' | null;

export const FORM_LABEL: Record<OrderForm, string> = {
	film: 'Film',
	series: 'Series',
	ova: 'OVA',
	ona: 'ONA',
	special: 'Special'
};

export const MARK_LABEL: Record<Exclude<Mark, null>, string> = {
	here: "You're here",
	watched: 'Watched',
	next: 'Up next'
};

/** Which order the view is in. */
export type Way = 'release' | 'story';

export function markOf(f: Franchise, i: number, way: Way = 'release'): Mark {
	const e = f.entries[i];
	if (e.current) return 'here';
	if (e.watched) return 'watched';
	if (f.up_next[way] === i) return 'next';
	return null;
}

/** The main line in release order. */
function mainLine(f: Franchise): number[] {
	return f.release.filter((i) => f.entries[i].role === 'main');
}

/** Where this title sits on the main line; an extra counts from the main entry before it. */
function anchor(f: Franchise, line: number[]): number {
	const here = line.findIndex((i) => f.entries[i].current);
	if (here >= 0) return here;
	const current = f.release.findIndex((i) => f.entries[i].current);
	if (current < 0) return 0;
	let before = 0;
	for (const [n, i] of line.entries()) {
		if (f.release.indexOf(i) < current) before = n;
	}
	return before;
}

/**
 * Up to three main entries around this title: the one before, this one and
 * the next, slid along at either end so three show while there are three.
 */
export function around(f: Franchise, most = 3): number[] {
	const line = mainLine(f);
	if (line.length <= most) return line;
	const at = anchor(f, line);
	const start = Math.max(0, Math.min(at - 1, line.length - most));
	return line.slice(start, start + most);
}

/** "Part 2 of 5", for a title on the main line. Never "of 1". */
export function partLine(f: Franchise): string | null {
	if (f.mains < 2) return null;
	const here = f.entries.find((e) => e.current && e.role === 'main' && e.number !== null);
	return here ? `Part ${here.number} of ${f.mains}` : null;
}

/** What stands either side of this title: indexes into `entries`. */
export interface Parts {
	before: number | null;
	here: number;
	next: number | null;
}

/**
 * The part before this title and the part after it, for the strip under a
 * title's name. On a chain they are its neighbours on the main line in
 * release order (Dune, then Part Two, then Part Three); in a universe, the
 * thread's nearest: the last thing to see first and the first it continues
 * in. Null when the title stands alone (nothing before and nothing after),
 * or is not on the main line itself: an extra's neighbours are the card's
 * to show.
 */
export function partsAround(f: Franchise): Parts | null {
	const here = f.entries.findIndex((e) => e.current);
	if (here < 0) return null;
	let before: number | null;
	let next: number | null;
	if (f.shape === 'universe') {
		if (!f.thread) return null;
		before = f.thread.watch_first.at(-1) ?? null;
		next = f.thread.continues_in[0] ?? null;
	} else {
		if (f.entries[here].role !== 'main') return null;
		const line = mainLine(f);
		const at = line.indexOf(here);
		if (at < 0) return null;
		before = at > 0 ? line[at - 1] : null;
		next = at + 1 < line.length ? line[at + 1] : null;
	}
	// A season of this very title is no other part.
	if (before !== null && f.entries[before].this_title) before = null;
	if (next !== null && f.entries[next].this_title) next = null;
	if (before === null && next === null) return null;
	return { before, here, next };
}

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/**
 * When a part came or comes out, as the strip says it: "31 Dec · 12 days"
 * for one still to come this year or next, "Today", "Tomorrow", its year
 * once it is out, and "Date to be announced" without a day. `today` is the
 * viewer's day (YYYY-MM-DD).
 */
export function partWhen(e: OrderEntry, today: string): string {
	if (!e.date || !/^\d{4}-\d{2}-\d{2}/.test(e.date)) {
		return e.year ? String(e.year) : 'Date to be announced';
	}
	const day = e.date.slice(0, 10);
	if (day < today) return day.slice(0, 4);
	const left = Math.round(
		(Date.parse(`${day}T00:00:00Z`) - Date.parse(`${today}T00:00:00Z`)) / 86_400_000
	);
	if (left === 0) return 'Today';
	if (left === 1) return 'Tomorrow';
	const short = `${Number(day.slice(8, 10))} ${MONTHS[Number(day.slice(5, 7)) - 1]}`;
	// Further off than a year, the year says more than a count of days.
	if (left > 365) return `${short} ${day.slice(0, 4)}`;
	return `${short} · ${left} days`;
}

const NOUN: Record<OrderForm, string> = {
	film: 'film',
	series: 'series',
	ova: 'OVA',
	ona: 'ONA',
	special: 'special'
};

/**
 * Where a title stands, as the card's heading says it: "Part 2 of 5 ·
 * 1 spin-off", "1 series · 42 extras" when the main line is one entry
 * (One Piece), "75 titles" in a universe; then how far you are.
 */
export function standing(f: Franchise): string[] {
	const bits: string[] = [];
	if (f.shape === 'universe') {
		bits.push(`${f.mains} titles`);
	} else {
		const main = f.entries.find((e) => e.role === 'main');
		if (f.mains === 1 && main) bits.push(`1 ${NOUN[main.form]}`);
		else bits.push(partLine(f) ?? `${f.mains} in order`);
		const extras = extrasLine(f);
		if (extras) bits.push(extras);
	}
	if (f.watched_mains) bits.push(`You've watched ${f.watched_mains}`);
	return bits;
}

/**
 * The card's few entries: the main line around this title, and while the
 * line is shorter than the row, what hangs off it nearest after (One
 * Piece's films beside its one series). Recaps never.
 */
export function cardEntries(f: Franchise, most = 3): number[] {
	const shown = around(f, most);
	if (shown.length >= most) return shown;
	const last = Math.max(...shown.map((i) => f.release.indexOf(i)), -1);
	const extras = f.release.filter(
		(i) => !shown.includes(i) && f.entries[i].role !== 'main' && f.entries[i].role !== 'recap'
	);
	extras.sort(
		(a, b) =>
			Number(f.release.indexOf(a) < last) - Number(f.release.indexOf(b) < last) ||
			f.release.indexOf(a) - f.release.indexOf(b)
	);
	return [...shown, ...extras.slice(0, most - shown.length)].sort(
		(a, b) => f.release.indexOf(a) - f.release.indexOf(b)
	);
}

/** "3 spin-offs", or "4 extras" once there are OVAs and specials too. Recaps are not counted. */
export function extrasLine(f: Franchise): string | null {
	const extras = f.entries.filter((e) => e.role !== 'main' && e.role !== 'recap');
	if (!extras.length) return null;
	const n = extras.length;
	if (extras.every((e) => e.role === 'spin-off')) return `${n} spin-off${n === 1 ? '' : 's'}`;
	return `${n} extra${n === 1 ? '' : 's'}`;
}

/** How far the main line is watched, 0 to 1. */
export function progress(f: Franchise): number {
	return f.mains ? Math.min(1, f.watched_mains / f.mains) : 0;
}

/** The one line under the card for what hangs off the main line and what it came from. */
/** A franchise's source as a reference to link, by its manga or book id. */
export function sourceRef(s: SourceMaterial): TitleRef & { name: string; year: number | null } {
	const kind: Kind = s.anilist_id ? 'manga' : 'book';
	return {
		id: s.id ?? undefined,
		kind,
		anilist_id: s.anilist_id,
		openlibrary_id: s.openlibrary_id,
		name: s.name,
		year: s.year
	};
}

/** Whether a title is one of a franchise's entries. */
export function inOrder(f: Franchise | null | undefined, t: TitleRef): boolean {
	if (!f) return false;
	return f.entries.some((e) =>
		sameTitle(
			{
				id: e.id ?? undefined,
				kind: e.kind as Kind,
				tmdb_id: e.tmdb_id ?? undefined,
				anilist_id: e.anilist_id ?? undefined
			},
			t
		)
	);
}

/** Each row the full view lists, in the order chosen; recaps go to their own group. */
export function rows(
	f: Franchise,
	way: Way,
	spinOffs: boolean
): { list: number[]; skip: number[] } {
	const order = way === 'story' && f.story ? f.story : f.release;
	const list: number[] = [];
	const skip: number[] = [];
	for (const i of order) {
		const e = f.entries[i];
		if (e.role === 'recap') skip.push(i);
		else if (e.role === 'main' || spinOffs || e.current) list.push(i);
	}
	return { list, skip };
}

/** A universe's full order in groups by year, each with its indexes; undated last. */
export function byYear(f: Franchise, list: number[]): { year: string; items: number[] }[] {
	const groups: { year: string; items: number[] }[] = [];
	for (const i of list) {
		const y = f.entries[i].year ? String(f.entries[i].year) : 'Date to be announced';
		const last = groups.at(-1);
		if (last?.year === y) last.items.push(i);
		else groups.push({ year: y, items: [i] });
	}
	return groups;
}

/** Whether a recommendation is part of this franchise, which More like this leaves out. */
export function inFranchise(f: Franchise | null | undefined, item: SearchItem): boolean {
	if (!f) return false;
	return f.entries.some((e) => sameEntry(e, item));
}

function sameEntry(e: OrderEntry, item: SearchItem): boolean {
	if (e.id && item.id) return e.id === item.id;
	if (e.tmdb_id && item.tmdb_id) return e.kind === item.kind && e.tmdb_id === item.tmdb_id;
	return !!e.anilist_id && e.anilist_id === item.anilist_id;
}

/** A link to an entry's page: Frog's when it is kept, else the provider's address, which opens it. */
export function entryHref(e: OrderEntry): string | null {
	if (e.current || e.this_title) return null;
	if (e.id) return `/t/${e.id}`;
	if (e.tmdb_id && (e.kind === 'movie' || e.kind === 'tv')) return `/title/${e.kind}/${e.tmdb_id}`;
	if (e.anilist_id) return `/title/anilist/${e.anilist_id}`;
	return null;
}
