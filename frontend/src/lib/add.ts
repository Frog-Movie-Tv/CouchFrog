import { api, frogId } from './api';
import { completeShow } from './complete';
import { menu, showFrom, type MenuEntry, type MenuSource } from './menu.svelte';
import { settings } from './settings.svelte';
import type { TitleRef } from './titles';
import { toasts } from './toast.svelte';
import { bookshelf } from './bookshelf.svelte';
import { localDay } from './day';
import { STATUS_ICON, statusLabel, type Kind, type Status } from './types';
import { NOW, whenWatched } from './when.svelte';

/*
 * Putting a title into the library, wherever its + is: Search, a title's
 * page, the right-click menu. The + asks for a status unless Settings says
 * which one it means (`addStatus`), and asking is the same small menu that a
 * right-click opens, a sheet on a phone, with the likely choice focused so
 * + then Enter is all it takes.
 */

/** A title that can be added: enough to find it and to name it. */
export interface Addable extends TitleRef {
	name: string;
	kind: Kind;
}

/** The order a picker offers statuses in: where most things start, first. */
export const ADD_ORDER: Status[] = ['planned', 'watching', 'completed', 'paused', 'dropped'];

/** The status the + means without asking, or null when it asks. */
export function oneTap(): Status | null {
	const s = settings.current.addStatus;
	return s && s !== 'ask' ? s : null;
}

/** The choice a picker focuses: the one-tap status when there is one, else the Watchlist. */
function likely(): Status {
	return oneTap() ?? 'planned';
}

/** Not out yet: its first day is still to come, where you are. */
export function notOut(releaseDate: string | null | undefined): boolean {
	return !!releaseDate && releaseDate.slice(0, 10) > localDay();
}

/** The statuses a title can have now: only the Watchlist before it is out. */
export function statusesFor(out: boolean, current?: Status | null): Status[] {
	return out ? ADD_ORDER : ADD_ORDER.filter((s) => s === 'planned' || s === current);
}

/** One status picker's rows: the statuses in a title's own words, each with its icon. */
export function statusEntries(
	kind: Kind,
	pick: (s: Status) => void,
	opts: { current?: Status | null; focus?: Status | null; keys?: boolean; out?: boolean } = {}
): MenuEntry[] {
	return statusesFor(opts.out ?? true, opts.current).map((s, i) => ({
		label: statusLabel(s, kind),
		icon: STATUS_ICON[s],
		tone: `var(--status-${s})`,
		checked: opts.current === undefined ? undefined : s === opts.current,
		focus: s === (opts.focus ?? opts.current),
		key: opts.keys ? String(i + 1) : undefined,
		run: () => pick(s)
	}));
}

/**
 * Ask for a status in a small menu under `from` (a button) or at a point.
 * Settles with the choice, or null when it was closed without one.
 */
export function chooseStatus(
	t: { name: string; kind: Kind },
	from: HTMLElement | { x: number; y: number },
	opts: {
		event?: MouseEvent | PointerEvent;
		current?: Status | null;
		title?: string;
		/** False for a title not out yet: only the Watchlist is offered. */
		out?: boolean;
	} = {}
): Promise<Status | null> {
	return new Promise((resolve) => {
		let settled = false;
		const settle = (s: Status | null) => {
			if (settled) return;
			settled = true;
			resolve(s);
		};
		const source: MenuSource = {
			title: opts.title ?? t.name,
			items: () =>
				statusEntries(t.kind, settle, {
					current: opts.current,
					focus: opts.out === false ? 'planned' : (opts.current ?? likely()),
					out: opts.out
				}),
			onclose: () => settle(null)
		};
		if (from instanceof HTMLElement) showFrom(from, source, opts.event);
		else {
			const touch =
				!!opts.event && 'pointerType' in opts.event && opts.event.pointerType === 'touch';
			menu.show(source, from, touch);
		}
	});
}

/** What the + gave: the status, then Frog's id once it is in. */
export interface AddResult {
	id: number;
	status: Status;
}

/**
 * The + itself: asks (or not, per Settings), adds, and says so with Undo.
 * Null when nothing was added: the menu or the "when" question was closed.
 */
export async function addFrom(
	t: Addable,
	from: HTMLElement | { x: number; y: number },
	event?: MouseEvent | PointerEvent,
	changed?: () => unknown
): Promise<AddResult | null> {
	const status = oneTap() ?? (await chooseStatus(t, from, { event }));
	if (!status) return null;
	return addAs(t, status, changed);
}

/**
 * Into the library with this status. Completed means seen, so it asks when,
 * as moving a title there does; a show then ticks every aired episode.
 */
export async function addAs(
	t: Addable,
	status: Status,
	changed?: () => unknown
): Promise<AddResult | null> {
	try {
		const id = await frogId(t);
		if (status === 'completed' && t.kind === 'tv') {
			// A show asks its own question, specials and all, once it is in.
			await api.bulk({ action: 'add', status: 'planned', title_ids: [id] });
			const done = await completeShow(id);
			if (!done) {
				await api.bulk({ action: 'remove', title_ids: [id] });
				return null;
			}
			await api.track(id, { status: 'completed' });
		} else if (status === 'completed') {
			await api.bulk({ action: 'add', status, title_ids: [id], ...NOW });
		} else {
			await api.bulk({ action: 'add', status, title_ids: [id] });
		}
		// A first book brings the bookshelf into the menu.
		if (t.kind === 'book') bookshelf.changed();
		toasts.undoable(
			status === 'completed' && t.kind === 'movie'
				? `Watched ${t.name} today`
				: `Added ${t.name} to ${statusLabel(status, t.kind)}`,
			async () => {
				await api.bulk({ action: 'remove', title_ids: [id] });
				if (t.kind === 'book') bookshelf.changed();
				await changed?.();
			},
			status === 'completed' && t.kind === 'movie' ? otherDay(id, t.name, changed) : undefined
		);
		await changed?.();
		return { id, status };
	} catch (e) {
		toasts.error(e);
		return null;
	}
}

/** A title picked from a provider's list: by Frog's id when it has one, else by TMDB's. */
export interface Pickable {
	id?: number | null;
	kind: Kind;
	tmdb_id?: number | null;
	name: string;
}

/** As many as one request may add; a whole studio goes in a few. */
const AT_ONCE = 100;

/**
 * Many titles into the library with one status, as one action: Completed
 * asks when once, for all of them, and Undo takes every one back out.
 */
export async function addMany(titles: Pickable[], status: Status, changed?: () => unknown) {
	const answer = status === 'completed' ? NOW : undefined;
	const added: number[] = [];
	let skipped = 0;
	let notOut = 0;
	try {
		for (let i = 0; i < titles.length; i += AT_ONCE) {
			const batch = titles.slice(i, i + AT_ONCE);
			const title_ids = batch.filter((t) => t.id).map((t) => t.id as number);
			const refs = batch
				.filter((t) => !t.id && t.tmdb_id && (t.kind === 'movie' || t.kind === 'tv'))
				.map((t) => ({ kind: t.kind as 'movie' | 'tv', tmdb_id: t.tmdb_id as number }));
			const r = await api.bulk({ action: 'add', status, title_ids, refs, ...(answer ?? {}) });
			added.push(...r.added);
			skipped += r.skipped;
			notOut += r.not_out;
		}
	} catch (e) {
		toasts.error(e);
	}
	if (added.length) {
		const what = added.length === 1 ? titles[0].name : `${added.length} titles`;
		const notes = [
			skipped ? `${skipped} ${skipped === 1 ? 'was' : 'were'} already in your library` : '',
			notOut ? `${notOut} not out yet` : ''
		].filter(Boolean);
		toasts.undoable(
			`Added ${what} to ${statusLabel(status)}${notes.length ? `. ${notes.join(', ')}.` : ''}`,
			async () => {
				for (let i = 0; i < added.length; i += AT_ONCE) {
					await api.bulk({ action: 'remove', title_ids: added.slice(i, i + AT_ONCE) });
				}
				await changed?.();
			}
		);
	} else if (skipped) {
		toasts.push('Already in your library');
	}
	await changed?.();
	return { added, skipped };
}

/**
 * A film marked seen goes in the diary as today and asks nothing; one seen
 * years ago is put right from the same toast.
 */
function otherDay(id: number, name: string, changed?: () => unknown) {
	const day = new Date().toISOString().slice(0, 10);
	return {
		label: 'Not today',
		run: async () => {
			const answer = await whenWatched.ask(name, 'When did you watch it?', {
				allowToday: false,
				film: true,
				confirm: 'Save'
			});
			if (!answer) return;
			try {
				await api.redateDiary(id, day, answer);
				await changed?.();
			} catch (e) {
				toasts.error(e);
			}
		}
	};
}

/**
 * "I've seen it": a film marked watched as its own page does, today.
 * Not in the library yet, it goes in as Completed; in it, the watch is added
 * and Undo takes exactly that back.
 */
export async function seenIt(
	t: Addable & { id: number },
	inLibrary: boolean,
	changed?: () => unknown
): Promise<boolean> {
	if (!inLibrary) return !!(await addAs(t, 'completed', changed));
	try {
		const { before } = await api.bulk({ action: 'watched', title_ids: [t.id], ...NOW });
		toasts.undoable(
			`Watched ${t.name} today`,
			async () => {
				await api.bulk({ action: 'unmark', entries: before });
				await changed?.();
			},
			t.kind === 'movie' ? otherDay(t.id, t.name, changed) : undefined
		);
		await changed?.();
		return true;
	} catch (e) {
		toasts.error(e);
		return false;
	}
}
