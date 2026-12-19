/** Phones draw menus as sheets from the bottom instead; see each menu's CSS. */
export const SHEET_QUERY = '(max-width: 600px)';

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
 * `overflow: hidden` cuts off anything drawn inside it; on a phone it is left
 * to its sheet CSS.
 */
export function anchorTo(node: HTMLElement, anchor: HTMLElement | undefined) {
	const pad = 8;
	const gap = 8;
	const place = () => {
		node.style.maxHeight = '';
		if (!anchor || window.matchMedia(SHEET_QUERY).matches) {
			node.style.left = '';
			node.style.top = '';
			node.style.minWidth = '';
			return;
		}
		const a = anchor.getBoundingClientRect();
		node.style.minWidth = `${Math.round(a.width)}px`;
		const r = node.getBoundingClientRect();
		const left = Math.min(
			Math.max(pad, a.right - r.width),
			Math.max(pad, window.innerWidth - pad - r.width)
		);
		const below = window.innerHeight - pad - (a.bottom + gap);
		const above = a.top - gap - pad;
		let height = r.height;
		let top = a.bottom + gap;
		if (height > below) {
			if (height <= above) {
				top = a.top - gap - height;
			} else if (above > below) {
				height = above;
				top = pad;
			} else {
				height = below;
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
		update(next: HTMLElement | undefined) {
			anchor = next;
			place();
		},
		destroy() {
			cancelAnimationFrame(frame);
			window.removeEventListener('resize', place);
			window.removeEventListener('scroll', place, true);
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
		const view = window.visualViewport?.height ?? window.innerHeight;
		const tabs = document.querySelector<HTMLElement>("nav.tabs[aria-label='Sections']");
		// Drawn at all (`offsetParent` is null for a fixed bar, so it cannot say).
		const drawn = (el: HTMLElement | null): el is HTMLElement =>
			!!el && el.getClientRects().length > 0;
		const tabTop = drawn(tabs) ? tabs.getBoundingClientRect().top : view;
		const foot = Math.min(view, tabTop) - pad;
		const bar = document.querySelector<HTMLElement>('header.bar');
		const barFoot = drawn(bar) ? bar.getBoundingClientRect().bottom : 0;
		const head = Math.max(0, barFoot) + pad;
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
		const width = node.getBoundingClientRect().width;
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
