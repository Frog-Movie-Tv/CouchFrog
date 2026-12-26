import { session } from './session.svelte';
import type { Announcement } from './types';

/*
 * The line an administrator puts over every page (`Announcement.svelte`).
 * It comes with the session's status when the app opens, and with the
 * bell's number while a window stays open. Closing one is remembered on
 * this browser by its number, so the next one shows again.
 */

const KEY = 'frog.announcement.closed';

class Announcements {
	private closed = $state(
		typeof localStorage === 'undefined' ? 0 : Number(localStorage.getItem(KEY) ?? 0)
	);

	/** The one that is up, closed here or not. */
	get current(): Announcement | null {
		const up = session.status?.announcement ?? null;
		return up && (!up.ends_at || Date.parse(up.ends_at) > Date.now()) ? up : null;
	}

	/** The one to draw. */
	get showing(): Announcement | null {
		return this.current && this.current.id !== this.closed ? this.current : null;
	}

	/** What the server last said is up. */
	set(up: Announcement | null) {
		if (session.status) session.status.announcement = up;
	}

	close() {
		if (!this.current) return;
		this.closed = this.current.id;
		try {
			localStorage.setItem(KEY, String(this.closed));
		} catch {
			// Private mode: closed for this visit only.
		}
	}
}

export const announcements = new Announcements();
