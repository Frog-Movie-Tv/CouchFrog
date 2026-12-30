import { browser } from '$app/env';
import { chooseZone } from './day';
import type { ScoreFormat } from './format';
import { accentFrom, inkFor, isHex } from './accent';
import { CLEAR, clearer, glowColour, moveTheme, rooms, type Glow } from './glow';
import { toasts } from './toast.svelte';
import type { Status } from './types';
import { NAME } from '#lib/brand';

export type ThemeName = 'glass' | 'glass-light' | 'pond' | 'ember' | 'aurora';
export type MascotName =
	'classic' | 'sleepy' | 'popcorn' | 'cinema' | 'starry' | 'bow' | 'delighted' | 'sprout';
export type CardStyle = 'poster' | 'landscape' | 'list' | 'compact';
export type HeroStyle = 'backdrop' | 'poster' | 'off';

/**
 * Every appearance is the same glass in its own colours (`app.css`). `tone`
 * says whether it is drawn light or dark, for the few places that change with
 * that: a pale poster colour, a logo's halo.
 */
export const THEMES: {
	id: ThemeName;
	label: string;
	hint: string;
	tone: 'dark' | 'light';
	swatches: string[];
}[] = [
	{
		id: 'glass',
		label: 'Glass',
		hint: 'The default',
		tone: 'dark',
		swatches: ['#05060b', '#2a3b6e', '#6cc46b']
	},
	{
		id: 'glass-light',
		label: 'Glass Light',
		hint: 'Frosted, in daylight',
		tone: 'light',
		swatches: ['#eef1f7', '#ffffff', '#2c7742']
	},
	{
		id: 'pond',
		label: 'Pond',
		hint: 'Deep water, lily-pad green',
		tone: 'dark',
		swatches: ['#03100d', '#1e3e36', '#5cc878']
	},
	{
		id: 'ember',
		label: 'Ember',
		hint: 'Warm, for late nights',
		tone: 'dark',
		swatches: ['#0d0709', '#3e282c', '#ffa95c']
	},
	{
		id: 'aurora',
		label: 'Aurora',
		hint: 'Northern lights, drifting',
		tone: 'dark',
		swatches: ['#03060d', '#222c3c', '#5fe0b8']
	}
];

export const MASCOTS: { id: MascotName; label: string; hint: string }[] = [
	{ id: 'classic', label: 'Classic', hint: 'Wide awake' },
	{ id: 'sleepy', label: 'Sleepy', hint: 'Just one more episode' },
	{ id: 'popcorn', label: 'Popcorn', hint: 'Settled in for a double bill' },
	{ id: 'cinema', label: '3D glasses', hint: 'Front row, centre' },
	{ id: 'starry', label: 'Starry-eyed', hint: 'Big eyes for big moments' },
	{ id: 'bow', label: 'Bow', hint: 'Dressed up for the premiere' },
	{ id: 'delighted', label: 'Delighted', hint: 'Best episode yet' },
	{ id: 'sprout', label: 'Sprout', hint: 'Freshly picked' }
];

export interface Settings {
	theme: ThemeName;
	/** The light behind the page in a colour of its own, on any theme. */
	glow?: Glow;
	/** The colour a `custom` glow is drawn from, as `#rrggbb`. */
	glowColour?: string;
	/** How see-through the panes are, 0 (the theme's own glass) to 100. */
	clear?: number;
	mascot: MascotName;

	scoreFormat: ScoreFormat;
	halfStars: boolean;

	cardStyle: CardStyle;
	posterSize: number;
	showBadge: boolean;
	showRating: boolean;
	showProgress: boolean;
	showYear: boolean;

	heroStyle: HeroStyle;
	followPoster: boolean;
	/** The light behind a title's page takes its poster's colours. */
	posterBackdrop?: boolean;

	spoilerProtection: boolean;
	/** Episodes as cards with their stills, or as a compact list. */
	episodeView?: 'grid' | 'list';

	/** What the + does: ask for a status, or add straight to this one. */
	addStatus: Status | 'ask';

	landingPage: string;
	homeRows: string[];
	/** Row ids this layout has been offered, so a new row appears once. */
	homeRowsSeen?: string[];
	/** Shown the welcome once. Absent on every account from before it. */
	onboarded?: boolean;

	clock24: boolean;
	/** The IANA zone days and times are shown in; empty follows the device. */
	timeZone?: string;
	/** The country Where to watch answers for ("FR"); empty follows where they are. */
	region?: string;

	/** Smaller artwork everywhere, for mobile data. */
	dataSaver: boolean;
	/** Every page, in the order the navigation shows them. */
	navOrder: string[];
	/** Pages left out of the desktop menu bar. */
	navHidden: string[];
	/** Up to four pages in the phone tab bar; the rest live under More. */
	navTabs: string[];
	/** Which release the "what's new" dot was last cleared for. */
	lastSeenVersion: string;

	/** A status called something else, everywhere it is named. */
	statusNames?: Partial<Record<Status, string>>;
	/** A status in another colour, a #rrggbb, on every theme. */
	statusColors?: Partial<Record<Status, string>>;
	/** The letter after G that goes to a page, by its address. */
	goKeys?: Record<string, string>;
	/** A title's trailer plays without sound behind its page. */
	trailerAutoplay?: boolean;
}

/** The letter after G for each page, until changed in Settings. */
export const GO_KEYS: Record<string, string> = {
	'/': 'h',
	'/library': 'l',
	'/search': 's',
	'/stats': 't',
	'/settings': 'c'
};

export const DEFAULTS: Settings = {
	theme: 'glass',
	mascot: 'classic',

	scoreFormat: 'pt10dec',
	halfStars: true,

	cardStyle: 'poster',
	posterSize: 132,
	showBadge: true,
	showRating: true,
	showProgress: true,
	showYear: true,

	heroStyle: 'backdrop',
	followPoster: true,

	spoilerProtection: false,

	addStatus: 'ask',

	landingPage: '/',
	// The same rows as `HOME_LAYOUT`, so a new account opens on it.
	homeRows: ['continue', 'thisweek', 'shelves', 'reading', 'activity', 'because'],

	clock24: true,

	dataSaver: false,
	navOrder: ['/', '/library', '/search', '/calendar', '/activity', '/stats', '/settings'],
	navHidden: [],
	navTabs: ['/', '/search', '/library', '/calendar'],
	lastSeenVersion: ''
};

export const NAV_PAGES: { href: string; label: string; icon: string; fixed?: boolean }[] = [
	{ href: '/', label: 'Home', icon: 'home', fixed: true },
	// Shelves are the Library's third half (`LibrarySwitch`), not a place of
	// their own in the menu since 2026-12-20.
	{ href: '/library', label: 'Library', icon: 'books' },
	{ href: '/search', label: 'Search', icon: 'search' },
	{ href: '/calendar', label: 'Calendar', icon: 'calendar' },
	{ href: '/activity', label: 'Activity', icon: 'users' },
	{ href: '/stats', label: 'Stats', icon: 'chart' },
	{ href: '/settings', label: 'Settings', icon: 'settings', fixed: true }
];

/** Most pages a phone tab bar holds before the More tab. */
export const MAX_TABS = 4;

/**
 * Home as a new account has it: what to watch next and what airs this week
 * first, then the shelves and the rest.
 */
export const HOME_LAYOUT = ['continue', 'thisweek', 'shelves', 'reading', 'activity', 'because'];

export const HOME_ROWS: { id: string; label: string; hint: string }[] = [
	{ id: 'continue', label: 'Up next', hint: 'Films and shows you are part-way through' },
	{ id: 'thisweek', label: 'Coming up', hint: 'Episodes due in the next seven days' },
	{ id: 'shelves', label: 'Collections', hint: 'Every collection, one tap away' },
	{ id: 'reading', label: 'Continue reading', hint: 'Manga and books you are part-way through' },
	{ id: 'activity', label: 'Activity', hint: `What everyone on ${NAME} has been watching` },
	{ id: 'because', label: 'Because you watched', hint: 'More like what you rated highly' },
	{ id: 'recent', label: 'Recently added', hint: 'The newest films and shows in your library' },
	{ id: 'favourites', label: 'Favourites', hint: 'Everything you hearted' }
];

const KEY = 'frog.settings.v2';
/** How the page last looked here, for `app.html` to draw before the scripts
 *  run. It outlives a sign-out: the light or dark of it stays. */
const LOOK = 'frog.look';
/** Set while light or dark here was picked by a visitor, with the switch:
 *  the account they then make starts from it. What an earlier account left
 *  behind says nothing about the next one. */
const PICKED = 'frog.look.picked';
/** The properties of a look: what `apply` writes that a first frame shows. */
const LOOKS = /^--(room|bg|accent|status)-?/;
/** How clear the top bar may be made, of Transparency's 100. */
const BAR_CLEAR_MOST = 40;

/** The rows every layout saved before `homeRowsSeen` existed already knew. */
const FIRST_ROWS = ['continue', 'upnext', 'thisweek', 'recent', 'favourites'];

/**
 * The order an account from before the shelves had been given for it: they
 * went on top by themselves. Nobody chose it, so it becomes Home's own order,
 * once: `ORDERED` among the rows seen says that is done, and someone who
 * arranges their rows this way afterwards keeps them.
 */
const GIVEN = ['shelves', 'continue', 'reading', 'thisweek', 'activity', 'because'].join();
const ORDERED = 'ordered';

/**
 * Give a saved layout the rows added since it was saved, once, each after the
 * row it follows on Home as it comes. A row turned off afterwards stays off.
 */
function introduceRows(s: Settings): Settings {
	const seen = s.homeRowsSeen ?? FIRST_ROWS;
	const all = HOME_ROWS.map((r) => r.id);
	// Shelves have the one row; a layout may still name single ones.
	let rows = [...new Set(s.homeRows)].filter((id) => !id.startsWith('shelf:'));
	if (!seen.includes(ORDERED) && rows.join() === GIVEN) rows = [...HOME_LAYOUT];
	for (const id of all) {
		if (seen.includes(id) || rows.includes(id)) continue;
		const before = all.slice(0, all.indexOf(id)).filter((r) => rows.includes(r));
		rows.splice(rows.indexOf(before.at(-1) ?? '') + 1, 0, id);
	}
	return { ...s, homeRows: rows, homeRowsSeen: [...all, ORDERED] };
}

/**
 * Settings Frog no longer has. Saved ones still load, these are left out,
 * and the next save leaves them behind for good: the theme editor's own
 * colours went, so whoever used them sees the theme they were built on, and
 * the type and motion choices went, so the page is drawn as designed (the
 * system's reduced motion is still followed).
 */
const RETIRED = ['customTheme', 'savedThemes', 'font', 'textScale', 'animations'];

/** Saved settings without the ones Frog no longer has. */
export function current(saved: unknown): Partial<Settings> {
	if (!saved || typeof saved !== 'object' || Array.isArray(saved)) return {};
	const kept = moveTheme({ ...(saved as Record<string, unknown>) });
	for (const key of RETIRED) delete kept[key];
	// Adding used to go straight to "Default status". Anyone who chose a
	// status other than the Watchlist meant it and keeps one tap; the
	// Watchlist was everyone's default, so those accounts are asked instead.
	// Airing is the Calendar's Airing view, and the Diary the Activity
	// page's. The menu's place that held either is Activity's; a tab or a
	// landing page goes where the page went; hiding either hid nothing else.
	const moved: Record<string, Record<string, string | null>> = {
		navOrder: { '/airing': '/activity', '/diary': '/activity' },
		navHidden: { '/airing': null, '/diary': null },
		navTabs: { '/airing': '/calendar', '/diary': '/activity' }
	};
	for (const [key, to] of Object.entries(moved)) {
		const list = kept[key];
		if (Array.isArray(list) && list.some((href) => href in to)) {
			kept[key] = list
				.map((href) => (href in to ? to[href] : href))
				.filter((href, i, all): href is string => !!href && all.indexOf(href) === i);
		}
	}
	// The phone's tabs stand in the order they are listed since 2026-12-20,
	// Search beside Home where a thumb rests. A list still as it was by
	// default takes the new order; one somebody chose is theirs.
	const tabs = kept.navTabs;
	if (Array.isArray(tabs) && tabs.join() === '/,/library,/search,/calendar') {
		kept.navTabs = ['/', '/search', '/library', '/calendar'];
	}
	// Shelves left the menu for the Library's switch.
	if (Array.isArray(kept.navTabs)) {
		kept.navTabs = kept.navTabs.filter((href) => href !== '/shelves');
	}
	if (kept.landingPage === '/airing') kept.landingPage = '/calendar';
	if (kept.landingPage === '/diary') kept.landingPage = '/activity';
	if ('defaultStatus' in kept) {
		const was = kept.defaultStatus;
		if (!('addStatus' in kept)) kept.addStatus = was && was !== 'planned' ? was : 'ask';
		delete kept.defaultStatus;
	}
	return kept as Partial<Settings>;
}

function readLocal(): Partial<Settings> {
	if (!browser) return {};
	try {
		return current(JSON.parse(localStorage.getItem(KEY) ?? '{}'));
	} catch {
		return {};
	}
}

/** The plain light or dark theme this browser last showed, for whoever is
 *  not signed in. */
function deviceTheme(): ThemeName {
	if (!browser) return DEFAULTS.theme;
	try {
		const look = JSON.parse(localStorage.getItem(LOOK) ?? '{}') as { tone?: string };
		return look.tone === 'light' ? 'glass-light' : DEFAULTS.theme;
	} catch {
		return DEFAULTS.theme;
	}
}

/** What an account that has saved nothing yet starts from: the tone it picked
 *  on the way in, else the default. */
function firstTheme(): ThemeName {
	try {
		return localStorage.getItem(PICKED) ? deviceTheme() : DEFAULTS.theme;
	} catch {
		return DEFAULTS.theme;
	}
}

function rememberLook(root: HTMLElement, theme: ThemeName, tone: 'light' | 'dark') {
	const page = getComputedStyle(root).getPropertyValue('--bg').trim();
	// The browser's own bar, and a phone's status bar, match the page.
	const bar = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
	if (bar && page) bar.content = page;
	const style: Record<string, string> = {};
	for (const name of root.style)
		if (LOOKS.test(name)) style[name] = root.style.getPropertyValue(name);
	try {
		localStorage.setItem(LOOK, JSON.stringify({ theme, tone, page, style }));
	} catch {
		// Private mode: the next first frame is the default theme's.
	}
}

/**
 * Preferences live on the server so a phone and a laptop agree, with a local
 * copy kept purely so the first paint after a reload is not the default theme
 * flashing before the fetch lands.
 */
class SettingsStore {
	current = $state<Settings>(introduceRows({ ...DEFAULTS, theme: deviceTheme(), ...readLocal() }));
	loaded = $state(false);

	private timer: ReturnType<typeof setTimeout> | null = null;
	private dirty = false;
	private flushInstalled = false;
	/** What changed here while the server copy was on its way, which the
	 *  server copy must not undo when it lands (the welcome's "done", a theme
	 *  picked in the first second). Null when no load is waiting. */
	private changedDuringLoad: Partial<Settings> | null = null;
	/** A save was refused: said once, until one goes through. */
	private failing = false;

	set<K extends keyof Settings>(key: K, value: Settings[K]) {
		this.current = { ...this.current, [key]: value };
		if (this.changedDuringLoad) this.changedDuringLoad[key] = value;
		this.afterChange();
	}

	patch(values: Partial<Settings>) {
		this.current = { ...this.current, ...values };
		if (this.changedDuringLoad) Object.assign(this.changedDuringLoad, values);
		this.afterChange();
	}

	replace(values: Settings) {
		this.current = { ...DEFAULTS, ...current(values) };
		if (this.changedDuringLoad) this.changedDuringLoad = { ...this.current };
		this.afterChange();
	}

	reset() {
		this.current = { ...DEFAULTS };
		if (this.changedDuringLoad) this.changedDuringLoad = { ...this.current };
		this.afterChange();
	}

	/** Pull the server copy once a session is known to exist. */
	async load() {
		if (!browser) return;
		this.changedDuringLoad = {};
		try {
			const res = await fetch('/api/settings', { credentials: 'same-origin' });
			if (res.ok) {
				// An account that has never saved anything starts from the
				// defaults, not from whatever this device last showed: only
				// light or dark picked on the way in stays.
				const saved = current(await res.json());
				this.current = introduceRows({
					...DEFAULTS,
					theme: firstTheme(),
					...saved,
					...this.changedDuringLoad
				});
			}
		} catch {
			// Offline: the local copy is already applied.
		} finally {
			this.changedDuringLoad = null;
			this.loaded = true;
			this.cacheLocally();
			this.apply();
			this.installFlush();
		}
	}

	/** Save anything still waiting, while the session that owns it lasts. */
	async flush() {
		if (this.timer) clearTimeout(this.timer);
		this.timer = null;
		if (this.dirty) await this.save();
		this.dirty = false;
	}

	/**
	 * Forget this account's preferences once it has signed out, so the next
	 * account on this device loads its own rather than inheriting these and
	 * saving them over its own. Only after the session is gone: while it
	 * lasts, an unloaded store is fetched again.
	 */
	forget() {
		this.loaded = false;
		try {
			localStorage.removeItem(PICKED);
		} catch {
			// Private mode kept nothing.
		}
		this.current = introduceRows({ ...DEFAULTS, theme: deviceTheme() });
		this.apply();
	}

	/** Light or dark for a visitor: kept on this browser, saved nowhere else. */
	visitorTone(tone: 'light' | 'dark') {
		this.current = { ...this.current, theme: tone === 'light' ? 'glass-light' : 'glass' };
		this.cacheLocally();
		try {
			localStorage.setItem(PICKED, '1');
		} catch {
			// Private mode: it lasts as long as the page.
		}
		this.apply();
	}

	private afterChange() {
		this.cacheLocally();
		this.apply();
		this.scheduleSave();
	}

	private cacheLocally() {
		if (!browser) return;
		try {
			localStorage.setItem(KEY, JSON.stringify(this.current));
		} catch {
			// Private mode or a full quota: not worth surfacing.
		}
	}

	private scheduleSave() {
		if (!browser) return;
		if (this.timer) clearTimeout(this.timer);
		this.dirty = true;
		// Dragging a slider should not be one request per pixel, but a short
		// window keeps a quick reload from losing the change.
		this.timer = setTimeout(() => void this.save(), 250);
	}

	/**
	 * Flush on the way out. Without this, changing a setting and immediately
	 * reloading loses it: the page goes away mid-debounce, and the next load
	 * pulls the older server copy back over the top.
	 */
	private installFlush() {
		if (!browser || this.flushInstalled) return;
		this.flushInstalled = true;
		const flush = () => {
			if (!this.dirty) return;
			try {
				fetch('/api/settings', {
					method: 'PUT',
					credentials: 'same-origin',
					headers: { 'content-type': 'application/json' },
					body: JSON.stringify(this.current),
					keepalive: true
				});
				this.dirty = false;
			} catch {
				// Nothing useful to do while the page is being torn down.
			}
		};
		addEventListener('pagehide', flush);
		addEventListener('visibilitychange', () => {
			if (document.visibilityState === 'hidden') flush();
		});
	}

	async save() {
		if (!browser) return;
		let refused = false;
		try {
			const res = await fetch('/api/settings', {
				method: 'PUT',
				credentials: 'same-origin',
				headers: { 'content-type': 'application/json' },
				body: JSON.stringify(this.current)
			});
			// Signed out is not a failed save: the sign-in screen is coming.
			if (res.ok || res.status === 401) {
				this.dirty = false;
				this.failing = false;
				return;
			}
			// Held until the email is confirmed: kept, and saved as the hold
			// lifts (`ConfirmEmail.svelte`).
			if (res.status === 403) return;
			refused = true;
		} catch {
			// Offline: the local copy holds, and goes with the next change.
		}
		if (refused && !this.failing) {
			this.failing = true;
			toasts.push('Your settings could not be saved. Try again in a moment.', 'error');
		}
	}

	/** Write every token the CSS reads onto the document element. */
	apply() {
		chooseZone(this.current.timeZone);
		if (!browser) return;
		const s = this.current;
		const root = document.documentElement;

		const tone = THEMES.find((t) => t.id === s.theme)?.tone ?? 'dark';
		root.dataset.theme = s.theme;
		root.dataset.tone = tone;
		root.dataset.card = s.cardStyle;

		const style = root.style;
		// A glow of its own, over the theme's three.
		const glows = rooms(s.glow, tone, s.glowColour);
		for (const [i, name] of ['--room-1', '--room-2', '--room-3'].entries()) {
			if (glows) style.setProperty(name, glows[i]);
			else style.removeProperty(name);
		}
		// Transparency: panes and bars as clear as chosen, from the theme's
		// own colours read with nothing inline. Menus stay solid (--bg-float).
		// The bar holds the page's links over any picture, so it clears only
		// so far: past 40, white words on it vanished over a bright backdrop.
		for (const name of ['--bg-elev', '--bg-elev-2', '--bg-bar']) {
			style.removeProperty(name);
			const clear = s.clear ?? CLEAR;
			const pane = clearer(
				getComputedStyle(root).getPropertyValue(name),
				name === '--bg-bar' ? Math.min(clear, BAR_CLEAR_MOST) : clear
			);
			if (pane) style.setProperty(name, pane);
		}
		// Not --poster-min itself: an inline value would beat the phone size.
		style.setProperty('--poster-size', `${s.posterSize}px`);

		// A glow of one's own colours the accent too: filled buttons, rings,
		// chips and where you are, matched to read on this theme's page.
		const ACCENT = ['--accent', '--accent-ink', '--accent-soft', '--accent-deepen'];
		for (const name of ACCENT) style.removeProperty(name);
		const lit = glowColour(s.glow, s.glowColour);
		if (lit) {
			const page = getComputedStyle(root).getPropertyValue('--bg').trim();
			const bg = isHex(page) ? page : tone === 'dark' ? '#05060b' : '#f4f4f8';
			const made = accentFrom(lit, tone, bg);
			style.setProperty('--accent', made.accent);
			style.setProperty('--accent-ink', made.ink);
			style.setProperty('--accent-soft', made.soft);
			style.setProperty('--accent-deepen', '0%');
		}

		// A status recoloured keeps its colour whatever the theme, with the
		// ink that reads on it for its label.
		for (const status of ['watching', 'completed', 'planned', 'paused', 'dropped'] as const) {
			const value = s.statusColors?.[status];
			if (value && isHex(value)) {
				style.setProperty(`--status-${status}`, value);
				style.setProperty(`--status-${status}-ink`, inkFor(value));
			} else {
				style.removeProperty(`--status-${status}`);
				style.removeProperty(`--status-${status}-ink`);
			}
		}

		rememberLook(root, s.theme, tone);
		applyFavicon(s.mascot);
	}
}

function applyFavicon(mascot: MascotName) {
	const href = `/mascots/${mascot}.svg`;
	let icon = document.querySelector<HTMLLinkElement>('link[rel="icon"]');
	if (!icon) {
		icon = document.createElement('link');
		icon.rel = 'icon';
		document.head.appendChild(icon);
	}
	if (icon.getAttribute('href') !== href) {
		icon.type = 'image/svg+xml';
		icon.href = href;
	}

	// The installed app keeps whatever icon it was installed with; swapping
	// the manifest only affects the next install.
	const manifest = document.querySelector<HTMLLinkElement>('link[rel="manifest"]');
	const target = mascot === 'classic' ? '/manifest.webmanifest' : `/manifest-${mascot}.webmanifest`;
	if (manifest && manifest.getAttribute('href') !== target) manifest.href = target;
}

export const settings = new SettingsStore();

/** Whether the theme in use is drawn light or dark. */
export const currentTone = (): 'light' | 'dark' =>
	THEMES.find((t) => t.id === settings.current.theme)?.tone ?? 'dark';
