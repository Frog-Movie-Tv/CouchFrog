/** A phone: forms and large panels are sheets from the bottom there (see
 *  each one's CSS). Small choices (a menu, a list, a score, a day, a shelf)
 *  open beside what was pressed on a phone too, since 2026-12-20. */
export const SHEET_QUERY = '(max-width: 600px)';

/**
 * The part of the screen a pop-up may use: under the top bar and over the
 * phone's tab bar, less `pad`, with the on-screen keyboard taken off the
 * foot. Both bars are fixed and frosted, and a menu drawn over one read as
 * part of it.
 */
export function screenRoom(pad = 8): { head: number; foot: number } {
	const view = window.visualViewport?.height ?? window.innerHeight;
	// Drawn at all (`offsetParent` is null for a fixed bar, so it cannot say).
	const drawn = (el: HTMLElement | null): el is HTMLElement =>
		!!el && el.getClientRects().length > 0;
	const tabs = document.querySelector<HTMLElement>("nav.tabs[aria-label='Sections']");
	const bar = document.querySelector<HTMLElement>('header.bar');
	const tabTop = drawn(tabs) ? tabs.getBoundingClientRect().top : view;
	const barFoot = drawn(bar) ? bar.getBoundingClientRect().bottom : 0;
	return { head: Math.max(0, barFoot) + pad, foot: Math.min(view, tabTop) - pad };
}

/**
 * Keeps a menu inside the window: moved sideways when it would run off an
 * edge, and opened above its button when there is no room below. Use on the
 * element that drops down, as `use:onScreen`; `use:onScreen={false}` for one
 * that stays a dropdown on a phone as well.
 */
export function onScreen(node: HTMLElement, sheet = true) {
	const fit = () => {
		node.style.translate = '';
		node.style.top = '';
		node.style.bottom = '';
		// Drawn as a sheet on a phone: nothing to nudge.
		if (sheet && window.matchMedia(SHEET_QUERY).matches) return;
		const pad = 8;
		const r = node.getBoundingClientRect();
		let dx = 0;
		if (r.right > window.innerWidth - pad) dx = window.innerWidth - pad - r.right;
		if (r.left + dx < pad) dx = pad - r.left;
		if (dx) node.style.translate = `${Math.round(dx)}px 0`;
		const roomAbove = r.top - r.height - (node.offsetParent?.getBoundingClientRect().height ?? 0);
		if (r.bottom > window.innerHeight - pad && roomAbove > pad) {
			node.style.top = 'auto';
			node.style.bottom = 'calc(100% + 6px)';
		}
	};
	const frame = requestAnimationFrame(fit);
	window.addEventListener('resize', fit);
	return {
		destroy() {
			cancelAnimationFrame(frame);
			window.removeEventListener('resize', fit);
		}
	};
}

/**
 * Places a `position: fixed` element under its button, right edges lined up,
 * inside the window, and above the button when there is no room below. When
 * it fits on neither side it takes the roomier one and shrinks to it, so a
 * long list scrolls inside the window instead of running off it. It follows
 * the button through scrolling, and is never narrower than the button. For a
 * panel moved out of its container with `portal`, since a pane with
 * `overflow: hidden` cuts off anything drawn inside it. On a phone as well
 * (a shelf picker and a day picker were sheets there until 2026-12-20),
 * between the top bar and the tab bar; `{ anchor, sheet: true }` leaves a
 * panel to its sheet CSS on a phone instead.
 */
export function anchorTo(
	node: HTMLElement,
	given: HTMLElement | undefined | { anchor: HTMLElement | undefined; sheet?: boolean }
) {
	const pad = 8;
	const gap = 8;
	const read = (g: typeof given) =>
		g && 'anchor' in g ? g : { anchor: g as HTMLElement | undefined, sheet: false };
	let { anchor, sheet } = read(given);
	// A button that is not drawn has no place of its own: a phone keeps a
	// title's shelf button behind its "…" menu, and the list then opens
	// beside the row pressed there. Read once, so a press inside the list
	// never moves it.
	const pressedAt = lastPress();
	const place = () => {
		node.style.maxHeight = '';
		const own = anchor?.getBoundingClientRect();
		const a = own && (own.width || own.height) ? own : pressedAt;
		if (!a || (sheet && window.matchMedia(SHEET_QUERY).matches)) {
			node.style.left = '';
			node.style.top = '';
			node.style.minWidth = '';
			return;
		}
		node.style.minWidth = `${Math.round(Math.min(a.width, window.innerWidth - 2 * pad))}px`;
		// Its laid-out size: a pop-up grows in as it opens, and measured
		// mid-growth it read narrower and stood past the screen's edge.
		const r = { width: node.offsetWidth, height: node.offsetHeight };
		const left = Math.min(
			Math.max(pad, a.right - r.width),
			Math.max(pad, window.innerWidth - pad - r.width)
		);
		const { head, foot } = screenRoom(pad);
		const below = foot - (a.bottom + gap);
		const above = a.top - gap - head;
		let height = r.height;
		let top = a.bottom + gap;
		if (height > below) {
			if (height <= above) {
				top = a.top - gap - height;
			} else if (above > below) {
				height = Math.max(above, 120);
				top = head;
			} else {
				height = Math.max(below, 120);
			}
			if (height < r.height) node.style.maxHeight = `${Math.floor(height)}px`;
		}
		node.style.left = `${Math.round(left)}px`;
		node.style.top = `${Math.round(top)}px`;
	};
	place();
	const frame = requestAnimationFrame(place);
	window.addEventListener('resize', place);
	window.addEventListener('scroll', place, true);
	return {
		update(next: typeof given) {
			({ anchor, sheet } = read(next));
			place();
		},
		destroy() {
			cancelAnimationFrame(frame);
			window.removeEventListener('resize', place);
			window.removeEventListener('scroll', place, true);
		}
	};
}

/*
 * What was pressed last, for a question that opens with no button of its
 * own to stand beside ("When did you watch this?" comes from a tick, a
 * menu's row, a card's button). Kept as the box it had when pressed: a
 * menu's row is gone by the time its question opens.
 */
let pressed: { box: DOMRect; at: number } | null = null;
if (typeof window !== 'undefined') {
	const note = (e: Event) => {
		const hit = e.target instanceof Element ? e.target : null;
		const el = hit?.closest('button, a, [role^="menuitem"], [role="button"], label') ?? hit;
		if (el) pressed = { box: el.getBoundingClientRect(), at: performance.now() };
	};
	window.addEventListener('pointerdown', note, { capture: true, passive: true });
	// A key press on a focused button is a press as well.
	window.addEventListener(
		'keydown',
		(e) => {
			if (e.key === 'Enter' || e.key === ' ') note(e);
		},
		{ capture: true, passive: true }
	);
}

/** How long a press still says where a question belongs. */
const PRESS_LASTS_MS = 4000;

/** The box of what was pressed just now, or nothing after a while. */
function lastPress(): DOMRect | null {
	return pressed && performance.now() - pressed.at < PRESS_LASTS_MS ? pressed.box : null;
}

/**
 * Places a `position: fixed` card beside what was pressed just before it
 * opened: under it, left edges lined up, above it when there is no room
 * below, and always between the top bar and the phone's tab bar. With no
 * recent press it is left where its CSS puts it (the middle of the screen).
 * It stays where it opened: the page under it cannot scroll, and what was
 * pressed may be gone.
 */
export function besidePress(node: HTMLElement) {
	const from = lastPress();
	if (!from) return {};
	const pad = 8;
	const gap = 8;
	const place = () => {
		const { head, foot } = screenRoom(pad);
		node.style.inset = 'auto';
		node.style.margin = '0';
		node.style.maxHeight = `${Math.floor(foot - head)}px`;
		const r = { width: node.offsetWidth, height: node.offsetHeight };
		const left = Math.min(Math.max(pad, from.left), Math.max(pad, innerWidth - pad - r.width));
		let top = from.bottom + gap;
		if (top + r.height > foot) top = from.top - gap - r.height;
		top = Math.min(Math.max(head, top), Math.max(head, foot - r.height));
		node.style.left = `${Math.round(left)}px`;
		node.style.top = `${Math.round(top)}px`;
	};
	place();
	// Its own height changes (a day picker opens inside it): keep it on screen.
	const watch = new ResizeObserver(place);
	watch.observe(node);
	window.addEventListener('resize', place);
	return {
		destroy() {
			watch.disconnect();
			window.removeEventListener('resize', place);
		}
	};
}

/**
 * Places a `position: fixed` menu under its field, left edges lined up, on a
 * phone as on a computer (never a sheet from the foot of the screen). It is
 * as tall as its rows up to `tallest`, and never runs off the screen: past
 * the room under the field it opens above when there is more room there,
 * and otherwise shrinks to the room it has and scrolls inside. The top bar
 * and the phone's tab bar count as the screen's edges. It follows the field
 * through scrolling and closes (`away`) as soon as the field goes under
 * either bar: a menu that followed it drew over the bar.
 */
export function dropFrom(
	node: HTMLElement,
	{
		anchor,
		tallest = 440,
		away
	}: { anchor: HTMLElement | undefined; tallest?: number; away?: () => void }
) {
	const pad = 8;
	const gap = 6;
	const place = () => {
		if (!anchor) return;
		const a = anchor.getBoundingClientRect();
		const { head, foot } = screenRoom(pad);
		if (a.top < head - pad || a.bottom > foot + pad) {
			away?.();
			return;
		}
		node.style.minWidth = `${Math.round(a.width)}px`;
		node.style.maxWidth = `${Math.round(window.innerWidth - 2 * pad)}px`;
		// The whole list's height, however much of it is shown now.
		const natural = Math.min(node.scrollHeight + 2, tallest);
		const below = foot - (a.bottom + gap);
		const above = a.top - gap - head;
		const up = natural > below && above > below;
		const height = Math.min(natural, up ? above : below);
		const width = node.offsetWidth;
		const left = Math.min(Math.max(pad, a.left), window.innerWidth - pad - width);
		node.style.maxHeight = `${Math.floor(height)}px`;
		node.style.left = `${Math.round(Math.max(pad, left))}px`;
		node.style.top = `${Math.round(up ? a.top - gap - height : a.bottom + gap)}px`;
		node.dataset.up = up ? 'true' : 'false';
	};
	// The menu's own scrolling moves nothing.
	const onScroll = (e: Event) => {
		if (!node.contains(e.target as Node)) place();
	};
	place();
	const frame = requestAnimationFrame(place);
	window.addEventListener('resize', place);
	window.addEventListener('scroll', onScroll, true);
	window.visualViewport?.addEventListener('resize', place);
	return {
		update(next: { anchor: HTMLElement | undefined; tallest?: number; away?: () => void }) {
			anchor = next.anchor;
			tallest = next.tallest ?? 440;
			away = next.away;
			place();
		},
		destroy() {
			cancelAnimationFrame(frame);
			window.removeEventListener('resize', place);
			window.removeEventListener('scroll', onScroll, true);
			window.visualViewport?.removeEventListener('resize', place);
		}
	};
}

/**
 * Whether a click landed in something a control opened (a dropdown, a date,
 * a score, a colour, `data-popup` on its layer). Those live at the end of the
 * page, outside whatever opened them, so a sheet, a menu or a picker that
 * closes on a click elsewhere asks this first: choosing a genre in the
 * filters' dropdown must not close the filters.
 */
export function inPopup(target: EventTarget | null): boolean {
	return target instanceof Element && !!target.closest('[data-popup]');
}
