/**
 * Your own library, filtered, sorted and counted in the browser. The page
 * reads its half once and every chip, sort and typed name after that is
 * answered here at once, with no round trip. The rules are the server's
 * (`store::LibraryFilter`, `store::order_clause`), so a link opened fresh
 * shows what the same filters showed here.
 */
import type { Kind, LibraryItem, Status } from './types';

export type LibrarySort = 'added' | 'updated' | 'name' | 'rating' | 'release' | 'last_watched';

export interface LibraryFilters {
	status?: Status;
	kind?: Kind;
	genre?: string;
	/** A name as typed. */
	q?: string;
	favourite?: boolean;
	rewatched?: boolean;
	/** Only shows with episodes out this week and not watched. */
	fresh?: boolean;
	sort?: LibrarySort;
	order?: 'asc' | 'desc';
}

export interface Narrowed {
	items: LibraryItem[];
	/** What each status would show with the other filters as they are. */
	counts: Partial<Record<Status, number>>;
	/** Every genre in the half, whatever is filtered. */
	genres: string[];
	/** What each kind and each genre would show with the other filters as they are. */
	kindCounts: Record<string, number>;
	genreCounts: Record<string, number>;
	/** How many of what the status shows have new episodes: the New chip. */
	fresh: number;
	/** How many have new episodes under any status: whether New is offered. */
	freshAll: number;
}

/** Letters the server's `text::fold` writes out rather than strips. */
const SPELLED: Record<string, string> = {
	ø: 'o',
	æ: 'ae',
	œ: 'oe',
	ß: 'ss',
	ẞ: 'ss',
	đ: 'd',
	ð: 'd',
	ł: 'l',
	þ: 'th',
	ı: 'i'
};

/** Case and accents folded out, as `text::fold` does on the server. */
export function fold(text: string): string {
	return [...text.normalize('NFKD').replace(/\p{M}/gu, '')]
		.map((c) => SPELLED[c] ?? SPELLED[c.toLowerCase()] ?? c.toLowerCase())
		.join('');
}

/** The folded name and original name, or the name alone for an item without one. */
const searchable = (item: LibraryItem) => item.search_name ?? fold(item.name);

/** The name order SQLite's NOCASE gives: ASCII letters fold, nothing else does. */
function nocase(a: string, b: string): number {
	const x = a.replace(/[A-Z]/g, (c) => c.toLowerCase());
	const y = b.replace(/[A-Z]/g, (c) => c.toLowerCase());
	return x < y ? -1 : x > y ? 1 : 0;
}

function sortValue(item: LibraryItem, sort: LibrarySort): string | number | null {
	const e = item.entry;
	switch (sort) {
		case 'name':
			return item.name;
		case 'rating':
			return e?.rating ?? null;
		case 'release':
			return item.release_date ?? '';
		case 'updated':
			return e?.updated_at ?? null;
		case 'last_watched':
			return item.last_watched_at;
		default:
			return e?.added_at ?? null;
	}
}

/** The kind a title is found under: a light novel, a manga to AniList,
 *  stands with books. */
const standsAs = (item: LibraryItem): Kind => (item.light_novel ? 'book' : item.kind);

/**
 * Everything but the status, which the counts must not narrow by; `skip`
 * leaves out one more, for that filter's own counts.
 */
function passes(
	item: LibraryItem,
	f: LibraryFilters,
	term: string,
	skip?: 'kind' | 'genre'
): boolean {
	if (skip !== 'kind' && f.kind && standsAs(item) !== f.kind) return false;
	if (skip !== 'genre' && f.genre && !item.genres.includes(f.genre)) return false;
	if (term && !searchable(item).includes(term)) return false;
	if (f.favourite && !item.entry?.favourite) return false;
	if (f.rewatched && !(item.rewatches > 0)) return false;
	return true;
}

export function narrow(all: LibraryItem[], f: LibraryFilters): Narrowed {
	const term = fold((f.q ?? '').trim());
	const counts: Partial<Record<Status, number>> = {};
	const items: LibraryItem[] = [];
	const genres = new Set<string>();
	const kindCounts: Record<string, number> = {};
	const genreCounts: Record<string, number> = {};
	let fresh = 0;
	let freshAll = 0;
	for (const item of all) {
		for (const g of item.genres) genres.add(g);
		const status = item.entry?.status;
		const isNew = (item.new_episodes ?? 0) > 0;
		// A kind or genre counts what choosing it would show: the status, New
		// and every other filter as they are.
		if ((!f.status || status === f.status) && (!f.fresh || isNew)) {
			if (passes(item, f, term, 'kind'))
				kindCounts[standsAs(item)] = (kindCounts[standsAs(item)] ?? 0) + 1;
			if (passes(item, f, term, 'genre')) {
				genreCounts[''] = (genreCounts[''] ?? 0) + 1;
				for (const g of item.genres) genreCounts[g] = (genreCounts[g] ?? 0) + 1;
			}
		}
		if (!passes(item, f, term)) continue;
		// The New chip narrows like a filter, never the status counts.
		if (!f.fresh || isNew) {
			if (status) counts[status] = (counts[status] ?? 0) + 1;
		}
		if (isNew) freshAll++;
		if (f.status && status !== f.status) continue;
		if (isNew) fresh++;
		if (!f.fresh || isNew) items.push(item);
	}
	const sort = f.sort ?? 'added';
	const dir = f.order === 'asc' ? 1 : -1;
	items.sort((a, b) => {
		const x = sortValue(a, sort);
		const y = sortValue(b, sort);
		// Nothing to sort by goes last, whichever way.
		if ((x === null) !== (y === null)) return x === null ? 1 : -1;
		if (x !== null && y !== null && x !== y) {
			const by = typeof x === 'string' && sort === 'name' ? nocase(x, y as string) : x < y ? -1 : 1;
			if (by !== 0) return by * dir;
		}
		return nocase(a.name, b.name);
	});
	return {
		items,
		counts,
		genres: [...genres].sort((a, b) => nocase(a, b)),
		kindCounts,
		genreCounts,
		fresh,
		freshAll
	};
}
