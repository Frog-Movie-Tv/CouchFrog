/**
 * What someone searched for and opened lately, on this device, for the
 * command palette to offer before anything is typed. Kept per account, so
 * the next person to sign in on the same browser never sees it.
 */

/** A title opened from a search or the palette. */
export interface RecentTitle {
	href: string;
	name: string;
	/** What it is, said small beside it ("Film · 2014"). */
	hint?: string;
	poster?: string | null;
}

interface Recent {
	titles: RecentTitle[];
	searches: string[];
}

const KEEP_TITLES = 6;
const KEEP_SEARCHES = 5;

const key = (account: string) => `frog.recent.${account.toLowerCase()}`;

export function recent(account: string | null | undefined): Recent {
	if (!account) return { titles: [], searches: [] };
	try {
		const raw = JSON.parse(localStorage.getItem(key(account)) ?? '{}') as Partial<Recent>;
		return {
			titles: Array.isArray(raw.titles) ? raw.titles.filter((t) => t?.href && t?.name) : [],
			searches: Array.isArray(raw.searches) ? raw.searches.filter((s) => typeof s === 'string') : []
		};
	} catch {
		return { titles: [], searches: [] };
	}
}

function save(account: string, value: Recent) {
	try {
		localStorage.setItem(key(account), JSON.stringify(value));
	} catch {
		// Private browsing or a full store: the palette just has no history.
	}
}

/** Put a title first, once, and keep the newest few. */
export function rememberTitle(account: string | null | undefined, title: RecentTitle) {
	if (!account) return;
	const now = recent(account);
	save(account, {
		...now,
		titles: [title, ...now.titles.filter((t) => t.href !== title.href)].slice(0, KEEP_TITLES)
	});
}

/** Put a search first, once whatever its case, and keep the newest few. */
export function rememberSearch(account: string | null | undefined, term: string) {
	const q = term.trim();
	if (!account || q.length < 2) return;
	const now = recent(account);
	const same = (s: string) => s.toLowerCase() === q.toLowerCase();
	save(account, {
		...now,
		searches: [q, ...now.searches.filter((s) => !same(s))].slice(0, KEEP_SEARCHES)
	});
}

/** Forget everything kept for this account on this device. */
export function forgetRecent(account: string | null | undefined) {
	if (!account) return;
	try {
		localStorage.removeItem(key(account));
	} catch {
		// Nothing was kept.
	}
}
