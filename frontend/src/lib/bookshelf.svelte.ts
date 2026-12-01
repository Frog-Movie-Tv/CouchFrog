import { api } from './api';
import type { Bookshelf } from './types';

/*
 * Whether the menu shows the Bookshelf: it does once the account has a book
 * on it, unless they hid it in Settings. Read when the app opens and again
 * whenever a book comes or goes (`changed`).
 */
class Shelf {
	state = $state<Bookshelf | null>(null);

	get shown(): boolean {
		return this.state?.shown ?? false;
	}

	async refresh() {
		try {
			this.state = await api.bookshelf();
		} catch {
			// Offline or signed out: it stays as it was.
		}
	}

	/** A book was added or removed, or the setting changed. */
	changed(next?: Bookshelf) {
		if (next) this.state = next;
		else void this.refresh();
	}
}

export const bookshelf = new Shelf();
