<script lang="ts">
	import { InOrder } from '#lib/in-order';
	import { addAs, chooseStatus, notOut, statusesFor } from '#lib/add';
	import Icon from './Icon.svelte';
	import { api } from '#lib/api';
	import { completeShow } from '#lib/complete';
	import { settings } from '#lib/settings.svelte';
	import { toasts } from '#lib/toast.svelte';
	import type { Kind, LibraryItem, Status } from '#lib/types';
	import { isReading, STATUS_ICON, statusLabel } from '#lib/types';
	import Rating from './Rating.svelte';
	import Select from './Select.svelte';
	import { showFrom, type MenuEntry } from '#lib/menu.svelte';
	import type { Snippet } from 'svelte';

	interface Props {
		item: LibraryItem;
		onchange: (item: LibraryItem) => void;
		/** Episodes were ticked as well, so lists of them need reloading. */
		onepisodes?: (item: LibraryItem) => void;
		/**
		 * What else the "…" button offers, built as it opens. Remove from
		 * library always comes last, apart from the rest.
		 */
		more?: () => MenuEntry[];
		/** Drawn just before the "…": the page's own buttons. */
		children?: Snippet;
	}

	let { item, onchange, onepisodes, more, children }: Props = $props();

	/** The rest, behind one button: the page's own choices, then Remove. */
	function openMore(e: MouseEvent) {
		const extra = more?.() ?? [];
		showFrom(
			e.currentTarget as HTMLElement,
			{
				title: item.name,
				items: () => [
					...extra,
					...(extra.length ? (['rule'] as MenuEntry[]) : []),
					item.entry?.private
						? { label: 'Show to others', icon: 'eye', run: () => void save({ private: false }) }
						: {
								label: 'Keep private',
								icon: 'eye-off',
								run: () => void save({ private: true })
							},
					{ label: 'Remove from library', icon: 'trash', danger: true, run: remove }
				]
			},
			e
		);
	}

	/** The + adds straight to this status, or asks when null. */
	const tap = $derived(settings.current.addStatus === 'ask' ? null : settings.current.addStatus);

	let saving = $state(false);
	const kind = $derived(item.kind as Kind);
	/** Out already: before then it can only wait on the Watchlist. */
	const out = $derived(!notOut(item.release_date));
	const tracked = $derived(item.entry !== null);

	/*
	 * Saves go out one after another, in the order they were made, and the
	 * page shows only the newest answer: two quick ratings used to race, and
	 * the screen could settle on the one the server did not keep.
	 */
	const queue = new InOrder();
	/** A rating chosen and not yet saved, shown at once rather than after the round trip. */
	let pending = $state<{ rating: number | null } | null>(null);
	/** The last answer the server gave, for when a newer save fails. */
	let confirmed: LibraryItem | null = null;
	const rating = $derived(pending ? pending.rating : (item.entry?.rating ?? null));

	async function save(patch: {
		status?: Status;
		rating?: number | null;
		favourite?: boolean;
		notes?: string | null;
		progress?: number;
		private?: boolean;
	}): Promise<LibraryItem | null> {
		saving = true;
		if ('rating' in patch) pending = { rating: patch.rating ?? null };
		const id = item.id;
		const { ticket, done } = queue.run(() => api.track(id, patch));
		try {
			const { item: updated } = await done;
			confirmed = updated;
			if (queue.newest(ticket)) {
				pending = null;
				onchange(updated);
			}
			return updated;
		} catch (e) {
			if (queue.newest(ticket)) {
				pending = null;
				// An earlier save in the row went through: show what it left.
				if (confirmed && confirmed.id === id) onchange(confirmed);
			}
			toasts.error(e);
			return null;
		} finally {
			if (queue.newest(ticket)) saving = false;
		}
	}

	/**
	 * Completed means seen: a show marked finished with episodes still open
	 * would count for nothing in the diary, stats or watch time. Tick every
	 * aired one, today, as the diary then shows. Adding a show with
	 * Completed as the default status goes the same way.
	 */
	async function setStatus(status: Status) {
		// A manga finished is read to its last chapter, where that is known.
		const unread = isReading(kind) && status === 'completed' && item.total_episodes > 0;
		const saved = await save(unread ? { status, progress: item.total_episodes } : { status });
		if (!saved) return;
		// The answer, not the item from before: a show just added has only now
		// had its episodes listed.
		const open = saved.total_episodes - saved.watched_episodes;
		if (status !== 'completed' || kind !== 'tv' || open <= 0) return;
		saving = true;
		try {
			const updated = await completeShow(saved.id);
			if (updated) (onepisodes ?? onchange)(updated);
		} finally {
			saving = false;
		}
	}

	/** Into the library: asks for the status unless Settings names one. */
	async function add(e: MouseEvent) {
		const from = e.currentTarget as HTMLElement;
		const status = !out
			? 'planned'
			: (tap ?? (await chooseStatus({ name: item.name, kind }, from, { event: e })));
		if (!status) return;
		saving = true;
		try {
			const reload = async () => onchange((await api.title(item.id)).item);
			const done = await addAs({ id: item.id, name: item.name, kind }, status, reload);
			if (!done) return;
			const now = (await api.title(done.id)).item;
			// A show added as Completed had its episodes ticked as well.
			(status === 'completed' && kind === 'tv' ? (onepisodes ?? onchange) : onchange)(now);
		} catch (err) {
			toasts.error(err);
		} finally {
			saving = false;
		}
	}

	async function remove() {
		// The server says what it took away, so taking it back is exact: every
		// field comes home, the day it was added and a counted progress too.
		const { id, name } = item;
		saving = true;
		try {
			const { before } = await api.bulk({ action: 'remove', title_ids: [id] });
			onchange({ ...item, entry: null });

			toasts.undoable(`Removed ${name}`, async () => {
				try {
					await api.bulk({ action: 'restore', entries: before });
					onchange((await api.title(id)).item);
				} catch (e) {
					toasts.error(e);
				}
			});
		} catch (e) {
			toasts.error(e);
		} finally {
			saving = false;
		}
	}
</script>

<div class="track">
	{#if !tracked}
		<button
			class="btn primary add-first"
			disabled={saving}
			aria-haspopup={tap || !out ? undefined : 'menu'}
			aria-label={out ? 'Add to library' : undefined}
			onclick={add}
		>
			<Icon name="plus" size={16} />
			<!-- One flex item, so the button's gap never falls inside the words. -->
			{#if out}<span class="words">Add <span class="roomy">to library</span></span>{:else}<span
					class="words">Add to Watchlist</span
				>{/if}
			{#if !tap && out}<Icon name="chevron-down" size={14} />{/if}
		</button>
		{#if out}
			<button
				class="btn start"
				disabled={saving}
				aria-label={isReading(kind) ? 'Start reading' : 'Start watching'}
				onclick={() => save({ status: 'watching' })}
			>
				<Icon name={isReading(kind) ? 'book-open' : 'play'} size={16} />
				<span class="words">{isReading(kind) ? 'Start reading' : 'Start watching'}</span>
			</button>
		{/if}
	{:else}
		<Select
			label="Status"
			value={item.entry?.status ?? 'planned'}
			options={statusesFor(out, item.entry?.status).map((st) => ({
				value: st,
				label: statusLabel(st, kind),
				icon: STATUS_ICON[st],
				tone: `var(--status-${st})`
			}))}
			onchange={(v) => setStatus(v as Status)}
		/>

		<Rating value={rating} onchange={(v) => save({ rating: v })} />

		<button
			class="btn icon"
			class:on={item.entry?.favourite}
			disabled={saving}
			aria-pressed={item.entry?.favourite}
			title="Favourite"
			aria-label="Favourite"
			onclick={() => save({ favourite: !item.entry?.favourite })}
		>
			<Icon name="heart" filled={item.entry?.favourite} size={17} />
		</button>

		{@render children?.()}

		<button
			class="btn icon more"
			disabled={saving}
			title="More"
			aria-label="More actions"
			aria-haspopup="menu"
			onclick={openMore}
		>
			<Icon name="more" size={18} />
		</button>
	{/if}
</div>

<style>
	.track {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
	}

	.btn.icon {
		width: 42px;
		padding: 0;
	}

	.btn.icon.on {
		color: var(--bad);
		border-color: color-mix(in srgb, var(--bad) 50%, transparent);
	}

	/* The icons stay inside the button however little room it has; the
	   words give way instead. */
	.add-first,
	.start {
		min-width: 0;
	}

	.add-first > :global(svg),
	.start > :global(svg) {
		flex: none;
	}

	.words {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	/* A phone's row (the title page makes the track a container there) also
	   holds the shelf, the note and Share: Start goes down to its icon, and
	   then "Add" says it. */
	@container track (max-width: 330px) {
		.start {
			flex: none;
			width: 42px;
			padding: 0;
		}

		.start .words {
			display: none;
		}

		.add-first {
			flex: 1;
		}
	}

	@container track (max-width: 225px) {
		.roomy {
			display: none;
		}
	}
</style>
