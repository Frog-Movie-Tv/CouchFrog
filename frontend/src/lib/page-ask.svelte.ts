/** What the pop-up asks about: a book, the page it is at and its length. */
interface Pending {
	name: string;
	at: number;
	total: number | null;
	resolve: (page: number | null) => void;
}

/**
 * Asks "What page are you on?" and resolves with the page, or `null` when it
 * was cancelled. One pop-up, mounted once in the layout, as `whenWatched` is.
 */
class PageAsk {
	pending = $state<Pending | null>(null);

	ask(name: string, at: number, total: number | null): Promise<number | null> {
		// A second request replaces the first rather than stacking pop-ups.
		this.pending?.resolve(null);
		return new Promise((resolve) => {
			this.pending = { name, at, total, resolve };
		});
	}

	answer(page: number | null) {
		this.pending?.resolve(page);
		this.pending = null;
	}
}

export const pageAsk = new PageAsk();
