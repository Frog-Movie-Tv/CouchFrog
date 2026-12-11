/*
 * One list out of several sources' answers, without the list jumping.
 *
 * Search asks TMDB, AniList and Open Library apart, so a slow one never
 * holds the others, and the server marks every result on one scale
 * (`ranking::score`, the item's `rank`). The page shows them as one list,
 * best first. The answers do not arrive together, so there are two steps:
 * `ranked` puts what has arrived in order, and `settle` decides where a
 * late answer goes once a list is already on screen.
 *
 * Plain functions on keys and numbers, so the tests run them without a page.
 */

/** A rank from which a result is the title that was named (`ranking::points`). */
export const NAMED = 1000;

export interface Placed {
	key: string;
	rank: number;
}

/** Best first; equal ranks keep the order given; each key once, its best. */
export function ranked(found: Placed[]): Placed[] {
	const best: Record<string, number> = {};
	for (const f of found) {
		if (!(f.key in best) || f.rank > best[f.key]) best[f.key] = f.rank;
	}
	const once: Placed[] = [];
	const taken: Record<string, true> = {};
	for (const f of found) {
		if (taken[f.key]) continue;
		taken[f.key] = true;
		once.push({ key: f.key, rank: best[f.key] });
	}
	// Array.prototype.sort is stable, so ties stay as the sources gave them.
	return once.sort((a, b) => b.rank - a.rank);
}

/**
 * The order to show `found` in when `shown` is already on screen.
 *
 * The first `still` cards on screen keep their place: a card someone is
 * reaching for must not move. Under them nobody is looking yet, so there a
 * late answer is ranked in with the rest, best first. One exception at the
 * top: the title that was named (`NAMED`) takes the place its rank gives it,
 * because a search for a book by its name has to show that book first even
 * when Open Library answers last. Nothing on screen yet means nothing to
 * keep still, so the list is simply the best first.
 *
 * `still` is how much of the list stands: a couple of rows while the
 * sources are still answering, all of it (the default) once someone may have
 * scrolled, so a next page only ever adds to the end.
 */
export function settle(shown: string[], found: Placed[], still = Infinity): string[] {
	const now = ranked(found);
	const rankOf: Record<string, number> = {};
	for (const f of now) rankOf[f.key] = f.rank;
	const kept = shown.filter((key) => key in rankOf);
	if (!kept.length) return now.map((f) => f.key);

	const head = kept.slice(0, still);
	const standing: Record<string, true> = {};
	for (const key of head) standing[key] = true;
	const onScreen: Record<string, true> = {};
	for (const key of kept) onScreen[key] = true;

	const rest: string[] = [];
	for (const f of now) {
		if (standing[f.key]) continue;
		if (onScreen[f.key] || f.rank < NAMED) {
			rest.push(f.key);
			continue;
		}
		const before = head.findIndex((key) => rankOf[key] < f.rank);
		if (before === -1) head.push(f.key);
		else head.splice(before, 0, f.key);
	}
	// With everything standing, what was under the head keeps its order and
	// the late ones follow; otherwise `rest` is already best first.
	if (still >= kept.length) {
		const under = kept.slice(head.length);
		return [...head, ...under, ...rest.filter((key) => !onScreen[key])];
	}
	return [...head, ...rest];
}
