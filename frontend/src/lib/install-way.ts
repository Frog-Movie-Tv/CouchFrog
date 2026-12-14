/**
 * Whether and how this browser can put the app on the home screen or the
 * desktop: pure, for `install.svelte.ts` and `tests/install.test.mjs`.
 *
 * - `prompt`: the browser offered to install (Chrome, Edge, Samsung
 *   Internet, Opera), so one button does it.
 * - `ios`: iPhone and iPad, any browser: Share → Add to Home Screen.
 * - `mac`: Safari on a Mac: File → Add to Dock.
 * - `android`: Firefox and other Android browsers without the offer: the
 *   browser's menu → Install or Add to Home screen.
 * - `menu`: a Chromium browser on a computer that has not offered yet (or
 *   was told no once): the install icon in the address bar.
 * - `null`: installed already, or a browser that cannot (Firefox on a
 *   computer).
 */
export type InstallWay = 'prompt' | 'ios' | 'mac' | 'android' | 'menu' | null;

export function installWay(o: {
	standalone: boolean;
	hasPrompt: boolean;
	userAgent: string;
	platform: string;
	maxTouchPoints: number;
}): InstallWay {
	if (o.standalone) return null;
	if (o.hasPrompt) return 'prompt';
	const ua = o.userAgent;
	const ios =
		/iphone|ipad|ipod/i.test(ua) ||
		/ipad/i.test(o.platform) ||
		(/^mac/i.test(o.platform) && o.maxTouchPoints > 1);
	if (ios) return 'ios';
	if (/android/i.test(ua)) return 'android';
	const firefox = /firefox|fxios/i.test(ua);
	const chromium = /chrome|chromium|crios|edg\//i.test(ua) && !firefox;
	const mac = /^mac/i.test(o.platform) || /macintosh/i.test(ua);
	if (mac && !chromium && !firefox && /safari/i.test(ua)) return 'mac';
	if (chromium) return 'menu';
	return null;
}

/** The guide waits for the third visit: a first look is not the moment. */
export const VISITS_BEFORE = 3;

/** Whether the guide is due, from what this browser remembers. */
export function due(visits: number, dismissed: boolean): boolean {
	return !dismissed && visits >= VISITS_BEFORE;
}

/**
 * Whether the guide may come by itself here. Only on Home, where nothing of
 * the page's own sits at the bottom of the screen (an edit bar, a sheet), so
 * it never covers what someone is in the middle of. And never as `menu`: a
 * Chromium computer that has not offered to install usually cannot, so its
 * steps wait for Settings → Connections.
 */
export function comesItself(way: InstallWay, path: string): boolean {
	return way !== null && way !== 'menu' && path === '/';
}
