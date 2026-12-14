import { api } from './api';
import type { WatchOrder } from './types';

/**
 * A title's watch order, asked once and kept for the visit: the card, the
 * dialog and `/t/{id}/order` share it. While the server is still working it
 * out the answer says `pending`, and this asks again for a few minutes.
 */
const kept = new Map<number, { at: number; order: WatchOrder }>();
/** Long enough that opening the order after the page asks nothing again. */
const KEEP_MS = 5 * 60_000;
/** About three minutes of asking: 2, 4, 8 seconds, then every 15. */
const MOST_TRIES = 14;

export function watchOrderOf(titleId: number, answer: (order: WatchOrder) => void): () => void {
	let gone = false;
	let tries = 0;
	let timer: ReturnType<typeof setTimeout> | undefined;
	const known = kept.get(titleId);
	if (known && Date.now() - known.at < KEEP_MS) {
		answer(known.order);
		return () => {};
	}
	const ask = (wait: number) => {
		void api
			.watchOrder(titleId)
			.then((order) => {
				if (gone) return;
				if (!order.pending) kept.set(titleId, { at: Date.now(), order });
				answer(order);
				// A first look can take the worker a minute or two (Wikidata is slow),
				// so it keeps asking, every 15 seconds once past the first few.
				if (order.pending && tries++ < MOST_TRIES) {
					timer = setTimeout(() => ask(Math.min(wait * 2, 15_000)), wait);
				}
			})
			.catch(() => {
				// A nicety: the page stands without it.
			});
	};
	ask(2000);
	return () => {
		gone = true;
		clearTimeout(timer);
	};
}

/** Forget a title's order, after something on the page changed what is watched. */
export function forgetWatchOrder(titleId: number) {
	kept.delete(titleId);
}

/** A title's order as its page brought it, so the card asks nothing more. */
export function keepWatchOrder(titleId: number, order: WatchOrder) {
	if (!order.pending) kept.set(titleId, { at: Date.now(), order });
}
