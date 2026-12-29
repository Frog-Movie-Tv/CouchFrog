import { goto } from '$app/navigation';
import { addAs, notOut, oneTap, statusEntries, statusesFor } from './add';
import { api, frogId } from './api';
import { reachable } from './people.svelte';
import { pageAsk } from './page-ask.svelte';
import { recommendTitle } from './recommend';
import { watchShowWith } from './together';
import { episodeCode } from './format';
import type { MenuEntry, MenuItem, MenuSource } from './menu.svelte';
import { titleHref, type TitleRef } from './titles';
import { session } from './session.svelte';
import { signIn } from './sign-in.svelte';
import { toasts } from './toast.svelte';
import {
	byPage,
	isReading,
	STATUS_ICON,
	statusLabel,
	stepWord,
	type Kind,
	type NextEpisode,
	type Shelf,
	type Status,
	type VolumeAt
} from './types';
import { NOW } from './when.svelte';

/*
 * What a right-click offers, on a title and on a shelf.
 *
 * Built here once so a title offers the same things wherever its card is:
 * Library, a shelf, Home's rows and Search. Each page says only where the
 * card is (`TitleMenuContext`) and what to read again afterwards. Everything
 * destructive goes through a toast that can take it back, as it does
 * everywhere else in Frog.
 */

/** A title as its card knows it: enough to say what can be done with it. */
export interface MenuTitle extends TitleRef {
	name: string;
	kind: Kind;
	/** Where it stands in your library; null when it is not there. */
	status: Status | null;
	favourite?: boolean;
	/** When it comes out, as far as the card knows: a day, else a year. */
	release_date?: string | null;
	year?: number | null;
	/** A book's chapters when somebody counted them, else it goes by its pages. */
	episode_count?: number | null;
	pages?: number | null;
	/** How far into a manga's volumes, which is what a tick moves where its
	 *  chapters are not known. */
	volume?: VolumeAt;
}

/** The next volume of a manga ticked by hand, a volume at a time. */
export function nextVolume(t: { volume?: VolumeAt }): number | null {
	const v = t.volume;
	return v?.by_hand && (!v.of || v.number < v.of) ? v.number + 1 : null;
}

/** Out yet: by its day, else by a year still to come; with neither, it is. */
function isOut(t: MenuTitle): boolean {
	if (t.release_date) return !notOut(t.release_date);
	return !(t.year && t.year > new Date().getFullYear());
}

export interface TitleMenuContext {
	/** On a shelf's own page: the shelf the title is on, and how that page takes it off. */
	shelf?: Pick<Shelf, 'id' | 'name' | 'kind'> & { remove?: () => void | Promise<void> };
	/** A card that is mid-way: what comes next, and how far it has got. */
	progress?: { next: NextEpisode | null; watched: number };
	/** Something changed: whatever shows the title reads it again. */
	onchanged?: () => void | Promise<void>;
}

export function titleMenu(title: MenuTitle, ctx: TitleMenuContext = {}): MenuSource {
	return { title: title.name, items: () => titleEntries(title, ctx) };
}

function titleEntries(t: MenuTitle, ctx: TitleMenuContext): MenuEntry[] {
	const reading = isReading(t.kind);
	const changed = () => ctx.onchanged?.();
	const href = titleHref(t);
	const held = t.status !== null;
	const entries: MenuEntry[] = [];

	if (href) entries.push({ label: 'Open', icon: 'external', run: () => goto(href) });

	const next = nextEntry(t, ctx.progress, changed);
	if (next) entries.push(next);

	const out = isOut(t);
	if (!held && !out) {
		// Not out yet: the Watchlist is the one place it can go.
		entries.push({
			label: `Add to ${statusLabel('planned', t.kind)}`,
			icon: 'plus',
			run: () => add(t, 'planned', changed)
		});
	} else if (!held) {
		// One tap when Settings names a status; otherwise the statuses, as Move to has them.
		const tap = oneTap();
		entries.push(
			tap
				? { label: 'Add to library', icon: 'plus', run: () => add(t, tap, changed) }
				: {
						label: 'Add to library',
						icon: 'plus',
						children: () =>
							statusEntries(t.kind, (s) => void add(t, s, changed), { focus: 'planned' })
					}
		);
		entries.push({
			label: reading ? "I'm reading it" : "I'm watching it",
			icon: STATUS_ICON.watching,
			run: () => add(t, 'watching', changed)
		});
	} else {
		entries.push({
			label: 'Move to',
			icon: 'move',
			children: () =>
				statusesFor(out, t.status).map((s) => ({
					label: statusLabel(s, t.kind),
					checked: s === t.status,
					run: () => setStatus(t, s, changed)
				}))
		});
		entries.push({
			label: t.favourite ? 'Remove from favourites' : 'Favourite',
			icon: 'heart',
			run: () => setFavourite(t, !t.favourite, changed)
		});
	}

	entries.push({
		label: 'Add to collection',
		icon: 'layers',
		children: () => shelfChoices(t, changed)
	});
	// Nobody to recommend to, nothing offered.
	if (reachable.recommend !== false) {
		entries.push({ label: 'Recommend…', icon: 'share', run: () => void recommendTitle(t) });
	}
	// A show being watched with someone names them on every episode ticked.
	if (held && t.kind === 'tv' && t.id && reachable.together) {
		const id = t.id;
		entries.push({
			label: 'Watching with…',
			icon: 'users',
			// Not waited for: a menu stays over the page until its action
			// ends, and this one ends when the people picker closes.
			run: () =>
				void (async () => {
					const { with: now } = await api.togetherOf(id);
					if (await watchShowWith({ id, name: t.name }, now)) await changed();
				})().catch((e) => toasts.error(e))
		});
	}

	if ((ctx.shelf && ctx.shelf.kind !== 'smart') || held) entries.push('rule');
	if (ctx.shelf && ctx.shelf.kind !== 'smart') {
		const shelf = ctx.shelf;
		entries.push({
			label: `Remove from ${shelf.name}`,
			icon: 'x',
			danger: true,
			run: () => (shelf.remove ? shelf.remove() : removeFromShelf(t, shelf, changed))
		});
	}
	if (held) {
		entries.push({
			label: 'Remove from library',
			icon: 'trash',
			danger: true,
			run: () => removeFromLibrary(t, changed)
		});
	}

	if (href) {
		entries.push('rule');
		entries.push({ label: 'Copy link', icon: 'link', run: () => copyLink(href) });
	}
	return entries;
}

/** The next episode watched, or the next chapter read, from the card: the
 *  menu's entry, and Home's round tick, which runs the same thing. */
export function nextEntry(
	t: MenuTitle,
	progress: TitleMenuContext['progress'],
	changed: () => unknown
): MenuItem | null {
	if (!progress || !t.id) return null;
	const id = t.id;
	if (byPage(t)) return pageEntry(t, id, progress.watched, changed);
	const volume = nextVolume(t);
	if (volume) {
		return {
			label: `Mark volume ${volume} read`,
			icon: 'check',
			run: async () => {
				try {
					const { before } = await api.tickVolume(id, null, volume, true);
					toasts.undoable(`Read up to the end of volume ${volume}`, async () => {
						await api.bulk({ action: 'unmark', entries: before });
						await changed();
					});
					await changed();
				} catch (e) {
					toasts.error(e);
				}
			}
		};
	}
	if (isReading(t.kind)) {
		const chapter = progress.watched + 1;
		const part = stepWord(t.kind);
		return {
			label: `Mark ${part} ${chapter} read`,
			icon: 'check',
			run: async () => {
				try {
					await api.track(id, { progress: chapter });
					toasts.undoable(`Marked ${part} ${chapter} read`, async () => {
						await api.track(id, { progress: chapter - 1 });
						await changed();
					});
					await changed();
				} catch (e) {
					toasts.error(e);
				}
			}
		};
	}
	const next = progress.next;
	if (t.kind !== 'tv' || !next || !next.aired) return null;
	const code = episodeCode(next.season_number, next.episode_number);
	return {
		label: `Mark ${code} watched`,
		icon: 'check',
		run: async () => {
			try {
				await api.setEpisodeWatched(id, next.season_number, next.episode_number, true);
				toasts.undoable(`Marked ${code} watched`, async () => {
					await api.setEpisodeWatched(id, next.season_number, next.episode_number, false);
					await changed();
				});
				await changed();
			} catch (e) {
				toasts.error(e);
			}
		}
	};
}

/** Where you are in a book read by the page: asked, since a sitting is many. */
function pageEntry(t: MenuTitle, id: number, at: number, changed: () => unknown): MenuItem {
	return {
		label: 'Update page',
		icon: 'check',
		run: async () => {
			const page = await pageAsk.ask(t.name, at, t.pages || null);
			if (page === null) return;
			try {
				await api.track(id, { progress: page });
				toasts.undoable(page === t.pages ? `Finished ${t.name}` : `On page ${page}`, async () => {
					await api.track(id, {
						progress: at,
						...(t.status && page === t.pages ? { status: t.status } : {})
					});
					await changed();
				});
				await changed();
			} catch (e) {
				toasts.error(e);
			}
		}
	};
}

/** Into your library, as Search's + does. */
async function add(t: MenuTitle, status: Status, changed: () => unknown) {
	await addAs(t, status, changed);
}

/** The same request Library's edit bar sends for one title, undo included. */
async function setStatus(t: MenuTitle, status: Status, changed: () => unknown) {
	if (!t.id || status === t.status) return;
	const ids = [t.id];
	try {
		if (status === 'completed') {
			const { marked, skipped, before } = await api.bulk({
				action: 'status',
				status,
				title_ids: ids,
				...NOW
			});
			const seen = isReading(t.kind) ? 'read' : 'watched';
			const said = skipped
				? `Marked ${t.name} ${seen}. ${skipped} not out yet.`
				: marked
					? `Marked ${t.name} ${seen}`
					: `Moved ${t.name} to ${statusLabel(status, t.kind)}`;
			toasts.undoable(said, async () => {
				await api.bulk({ action: 'unmark', entries: before });
				await changed();
			});
		} else {
			const { before } = await api.bulk({ action: 'status', status, title_ids: ids });
			toasts.undoable(`Moved ${t.name} to ${statusLabel(status, t.kind)}`, async () => {
				await api.bulk({ action: 'restore', entries: before });
				await changed();
			});
		}
		await changed();
	} catch (e) {
		toasts.error(e);
	}
}

async function setFavourite(t: MenuTitle, favourite: boolean, changed: () => unknown) {
	if (!t.id) return;
	try {
		const { before } = await api.bulk({ action: 'favourite', favourite, title_ids: [t.id] });
		toasts.undoable(
			favourite ? `Added ${t.name} to favourites` : `Took ${t.name} off favourites`,
			async () => {
				await api.bulk({ action: 'restore', entries: before });
				await changed();
			}
		);
		await changed();
	} catch (e) {
		toasts.error(e);
	}
}

/** Every shelf, ticked where the title already is; a tap puts it on or takes it off. */
async function shelfChoices(t: MenuTitle, changed: () => unknown): Promise<MenuEntry[]> {
	// Shelves are someone's own: a visitor signs in, then sees theirs.
	if (!session.authenticated) await signIn.ask();
	const id = await frogId(t);
	const { shelves } = await api.titleShelves(id);
	if (!shelves.length) return [{ label: 'No collections yet', disabled: true }];
	return shelves.map((s) => ({
		label: s.name,
		checked: s.on,
		run: async () => {
			try {
				if (s.on) await api.removeFromShelf(s.id, id);
				else await api.addToShelf(s.id, id);
				toasts.push(s.on ? `Removed from ${s.name}` : `Added to ${s.name}`);
				await changed();
			} catch (e) {
				toasts.error(e);
			}
		}
	}));
}

async function removeFromShelf(
	t: MenuTitle,
	shelf: Pick<Shelf, 'id' | 'name'>,
	changed: () => unknown
) {
	if (!t.id) return;
	const id = t.id;
	try {
		await api.removeFromShelf(shelf.id, id);
		toasts.undoable(`Removed ${t.name}`, async () => {
			await api.addToShelf(shelf.id, id);
			await changed();
		});
		await changed();
	} catch (e) {
		toasts.error(e);
	}
}

async function removeFromLibrary(t: MenuTitle, changed: () => unknown) {
	if (!t.id) return;
	try {
		const { before } = await api.bulk({ action: 'remove', title_ids: [t.id] });
		toasts.undoable(`Removed ${t.name}`, async () => {
			await api.bulk({ action: 'restore', entries: before });
			await changed();
		});
		await changed();
	} catch (e) {
		toasts.error(e);
	}
}

async function copyLink(href: string) {
	try {
		await navigator.clipboard.writeText(new URL(href, location.origin).toString());
		toasts.push('Link copied');
	} catch {
		toasts.push('Could not copy the link', 'error');
	}
}

/** What a shelf's card offers, on Shelves and on Home. */
export function shelfMenu(
	shelf: Pick<Shelf, 'id' | 'name' | 'kind'>,
	onchanged?: () => void | Promise<void>
): MenuSource {
	const href = `/shelves/${shelf.id}`;
	return {
		title: shelf.name,
		items: () => [
			{ label: 'Open', icon: 'external', run: () => goto(href) },
			shelf.kind === 'smart'
				? { label: 'Edit rules', icon: 'filter', run: () => goto(`${href}?edit=1`) }
				: { label: 'Add titles', icon: 'plus', run: () => goto(`${href}?add=1`) },
			{ label: 'Rename', icon: 'pencil', run: () => goto(`${href}?rename=1`) },
			'rule',
			{
				label: 'Delete collection',
				icon: 'trash',
				danger: true,
				run: async () => {
					try {
						const gone = await api.deleteShelf(shelf.id);
						toasts.undoable(`Deleted ${shelf.name}`, async () => {
							await api.createShelf(gone);
							await onchanged?.();
						});
						await onchanged?.();
					} catch (e) {
						toasts.error(e);
					}
				}
			},
			'rule',
			{ label: 'Copy link', icon: 'link', run: () => copyLink(href) }
		]
	};
}
