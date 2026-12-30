import { browser } from '$app/env';
import { api, ApiError } from './api';
import { forgetRecent } from './recent';
import { settings } from './settings.svelte';
import type { AuthStatus } from './types';

const REMEMBERED = 'frog.session.v1';

/**
 * One source of truth for "who am I and is this instance set up yet". The
 * layout blocks rendering on the first load of this, which is what keeps a
 * signed-out visitor from ever seeing library chrome.
 *
 * Offline, the status request cannot reach the server, and treating that as
 * "signed out" sent every page to the sign-in screen, which made offline
 * mode useless. So the last confirmed status is remembered, and used only
 * when the server cannot answer: no network, or a server error while it
 * restarts or updates (a 502 from the proxy signed everyone out). A real
 * answer from the server always wins, and signing out forgets it.
 *
 * Someone this browser remembers as signed in also starts from that, so
 * their pages draw and ask for their data at once and not a round trip
 * later. The server is still asked, and its answer replaces the remembered
 * one; a session that ran out in the meantime goes to sign-in then.
 */
class Session {
	status = $state<AuthStatus | null>(null);
	ready = $state(false);
	offline = $state(false);
	/**
	 * The server has answered this time the app was opened. Until then a
	 * remembered account is only what this browser last knew: enough to
	 * draw from, not enough to send someone away from the sign-in page,
	 * which is where they are when that session has run out.
	 */
	confirmed = $state(false);

	constructor() {
		const remembered = this.recall();
		if (remembered?.authenticated) {
			this.status = remembered;
			this.ready = true;
		}
	}

	async refresh(): Promise<AuthStatus | null> {
		try {
			const answer = await api.status();
			// The offline copy belongs to whoever was signed in. A session that
			// ran out, or was ended from another device, never passed through
			// logout(), and its library stayed on a shared computer.
			const someoneElse = this.status?.username && this.status.username !== answer.username;
			if (browser && (!answer.authenticated || someoneElse))
				navigator.serviceWorker?.controller?.postMessage('frog:signed-out');
			// The same account as remembered: written field by field, so only
			// what changed draws again. A new object would send every page
			// that reads the session back for its data a second time.
			if (this.status && this.status.username === answer.username)
				Object.assign(this.status, answer);
			else this.status = answer;
			this.offline = false;
			this.remember(this.status);
		} catch (e) {
			const unreachable = e instanceof ApiError && (e.status === 0 || e.status >= 500);
			this.offline = unreachable;
			this.status = unreachable ? this.recall() : null;
		} finally {
			this.ready = true;
			this.confirmed = true;
		}
		return this.status;
	}

	get authenticated() {
		return this.status?.authenticated === true;
	}

	get needsSetup() {
		return this.status?.needs_setup === true;
	}

	async logout() {
		await settings.flush();
		// What they searched for and opened stays with them, not the browser.
		if (browser) forgetRecent(this.status?.username);
		this.forget();
		// Take the offline copy of the library with us.
		if (browser) navigator.serviceWorker?.controller?.postMessage('frog:signed-out');
		try {
			await api.logout();
		} finally {
			await this.refresh();
			settings.forget();
		}
	}

	private remember(status: AuthStatus | null) {
		if (!browser) return;
		try {
			if (status?.authenticated) localStorage.setItem(REMEMBERED, JSON.stringify(status));
			else localStorage.removeItem(REMEMBERED);
		} catch {
			// Private mode: offline just will not survive a reload.
		}
	}

	private recall(): AuthStatus | null {
		if (!browser) return null;
		try {
			const raw = localStorage.getItem(REMEMBERED);
			return raw ? (JSON.parse(raw) as AuthStatus) : null;
		} catch {
			return null;
		}
	}

	private forget() {
		if (!browser) return;
		try {
			localStorage.removeItem(REMEMBERED);
			// Preferences belong to the account, not the device.
			localStorage.removeItem('frog.settings.v2');
		} catch {
			// Nothing to forget.
		}
	}
}

export const session = new Session();
