import { announcements } from './announcement.svelte';
import { afterEarning, api } from './api';
import type { FreshBadge } from './types';

/*
 * The bell's number: how many notifications this account has not seen. Read
 * when the app opens, whenever the window comes back into focus, and every
 * few minutes while it is open. No socket: a Frog is a handful of people,
 * and a few minutes late is soon enough for anything it says.
 */

/** How often an open window asks again. */
const EVERY_MS = 3 * 60 * 1000;

class Inbox {
	unread = $state(0);
	/** The newest badge to celebrate (`BadgeCard`), as the server last said. */
	badge = $state<FreshBadge | null>(null);
	private timer: ReturnType<typeof setInterval> | null = null;

	async refresh() {
		try {
			const answer = await api.unread();
			this.unread = answer.unread;
			this.badge = answer.badge ?? null;
			announcements.set(answer.announcement ?? null);
		} catch {
			// Offline or signed out: the number stays as it was.
		}
	}

	/** Start keeping the number fresh; returns how to stop. */
	watch(): () => void {
		void this.refresh();
		afterEarning.run = () => this.soon();
		const onFocus = () => void this.refresh();
		window.addEventListener('focus', onFocus);
		this.timer = setInterval(() => {
			if (document.visibilityState === 'visible') void this.refresh();
		}, EVERY_MS);
		return () => {
			window.removeEventListener('focus', onFocus);
			if (this.timer) clearInterval(this.timer);
			this.timer = null;
			afterEarning.run = null;
		};
	}

	/**
	 * Ask again soon: a tick can give a badge, which the worker hands out
	 * within its minute.
	 */
	soon() {
		if (this.waiting) clearTimeout(this.waiting);
		this.waiting = setTimeout(() => void this.refresh(), 75_000);
	}
	private waiting: ReturnType<typeof setTimeout> | null = null;

	/** The page said how many are left. */
	set(n: number) {
		this.unread = n;
	}
}

export const inbox = new Inbox();
