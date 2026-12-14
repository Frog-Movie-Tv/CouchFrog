/**
 * Putting the app on the home screen or the desktop. Chromium browsers offer
 * it through `beforeinstallprompt`, which has to be caught as the app starts;
 * everywhere else the guide says where the browser keeps it
 * (`install-way.ts`). Firefox on a computer cannot, and nothing shows. It
 * comes by itself from the third visit, and from Settings → Connections at
 * any time (`show`).
 */

import { due, installWay, type InstallWay } from './install-way';

const VISITS = 'frog.install.visits';
const DISMISSED = 'frog.install.dismissed';

interface PromptEvent extends Event {
	prompt(): Promise<void>;
	userChoice: Promise<{ outcome: 'accepted' | 'dismissed' }>;
}

function read(key: string): string | null {
	try {
		return localStorage.getItem(key);
	} catch {
		return null;
	}
}

function write(key: string, value: string) {
	try {
		localStorage.setItem(key, value);
	} catch {
		// Private mode: remembered for this visit only.
	}
}

class Install {
	prompt = $state<PromptEvent | null>(null);
	installed = $state(false);
	dismissed = $state(false);
	visits = $state(0);
	/** Asked for from Settings: shown whatever the visits say. */
	asked = $state(false);
	#started = false;

	/** Once, as the app starts: count the visit and listen for the offer. */
	start() {
		if (this.#started || typeof window === 'undefined') return;
		this.#started = true;
		this.dismissed = read(DISMISSED) === '1';
		this.visits = Number(read(VISITS) ?? 0) + 1;
		write(VISITS, String(this.visits));
		window.addEventListener('beforeinstallprompt', (e) => {
			// Held, so the guide offers it when it is due rather than the
			// browser's own bar at the first visit.
			e.preventDefault();
			this.prompt = e as PromptEvent;
		});
		window.addEventListener('appinstalled', () => {
			this.installed = true;
			this.prompt = null;
		});
	}

	get way(): InstallWay {
		if (typeof window === 'undefined' || this.installed) return null;
		const standalone =
			window.matchMedia?.('(display-mode: standalone)').matches ||
			(navigator as { standalone?: boolean }).standalone === true;
		return installWay({
			standalone,
			hasPrompt: !!this.prompt,
			userAgent: navigator.userAgent,
			platform: navigator.platform ?? '',
			maxTouchPoints: navigator.maxTouchPoints ?? 0
		});
	}

	get due(): boolean {
		if (this.way === null) return false;
		return this.asked || due(this.visits, this.dismissed);
	}

	/** Open the guide now, from Settings. */
	show() {
		this.asked = true;
	}

	async install() {
		const offer = this.prompt;
		if (!offer) return;
		this.prompt = null;
		await offer.prompt();
		const { outcome } = await offer.userChoice;
		if (outcome === 'accepted') this.installed = true;
		else this.dismiss();
	}

	dismiss() {
		const asked = this.asked;
		this.asked = false;
		if (asked) return;
		this.dismissed = true;
		write(DISMISSED, '1');
	}
}

export const install = new Install();
