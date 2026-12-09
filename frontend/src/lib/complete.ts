import { api } from './api';
import { toasts } from './toast.svelte';
import type { LibraryItem } from './types';
import { NOW } from './when.svelte';

/**
 * A show marked Completed is a show watched: every aired episode of every
 * season is ticked today, as the diary then shows; specials stay as they
 * were. The same wherever a show becomes Completed: its page, or added from
 * Search. Answers the show as it is afterwards, or null when nothing was
 * ticked.
 */
export async function completeShow(titleId: number): Promise<LibraryItem | null> {
	try {
		const { item } = await api.setShowWatched(titleId, true, NOW);
		toasts.push(`Marked ${item.watched_episodes} episodes watched`);
		return item;
	} catch (e) {
		toasts.error(e);
		return null;
	}
}
