<script lang="ts">
	import { InOrder } from '#lib/in-order';
	import { addAs, chooseStatus, notOut, seenIt, statusesFor } from '#lib/add';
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
		/**
		 * What comes next with it, as the filled button: "Seen it", "Mark
		 * S02E05 watched", "Mark chapter 13 read". Null when there is nothing to tick.
		 */
		next?: { label: string; run: () => unknown } | null;
		/**
		 * Which of the controls to draw: a computer's whole row, the two worded
		 * buttons a phone docks at its foot, or the rating alone, which a phone
		 * keeps on the line of scores.
		 */
		part?: 'row' | 'bar' | 'rating';
	}

	let { item, onchange, onepisodes, more, children, next = null, part = 'row' }: Props = $props();

	/**
	 * The rest, behind one button: the page's own choices, then what only a
	 * title in the library has, Remove last. A phone's "…" stands at the top
	 * of the page, away from these controls, so the page opens it from there.
	 */
	export function openMore(e: MouseEvent) {
		const extra = more?.() ?? [];
		const own: MenuEntry[] = [];
		if (item.entry) {
			// A phone draws no heart: it is a line of the menu there.
			if (part !== 'row') {
				own.push({
					label: 'Favourite',
					icon: 'heart',
					checked: !!item.entry.favourite,
					run: () => void save({ favourite: !item.entry?.favourite })
				});
			}
			own.push(
				item.entry.private
					? { label: 'Show to others', icon: 'eye', run: () => void save({ private: false }) }
					: { label: 'Keep private', icon: 'eye-off', run: () => void save({ private: true }) },
				{ label: 'Remove from library', icon: 'trash', danger: true, run: remove }
			);
		}
		showFrom(
			e.currentTarget as HTMLElement,
			{
				title: item.name,
				items: () => [
					...extra,
					...(extra.length && own.length ? (['rule'] as MenuEntry[]) : []),
					...own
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

	/** A film seen, from outside the library: it goes in as watched today. */
	async function seen() {
		saving = true;
		try {
			await seenIt({ id: item.id, name: item.name, kind }, false, async () =>
				onchange((await api.title(item.id)).item)
			);
		} finally {
			saving = false;
		}
	}

	/** The filled button's own step, one at a time. */
	async function runNext() {
		if (!next) return;
		saving = true;
		try {
			await next.run();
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

{#snippet status()}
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
{/snippet}

{#snippet nextButton()}
	{#if next}
		{@const said = next.label.match(/^(.+) (watched|read)$/)}
		<button
			class="btn primary large next"
			disabled={saving}
			onclick={runNext}
			aria-label={next.label}
		>
			<Icon name="check" size={20} />
			<!-- A narrow phone's bar keeps what is next and lets the tick say
			     the verb: "Mark S02E01", never "Mark S02E01 wat…". -->
			<span class="words"
				>{#if said}{said[1]}<span class="roomy">{` ${said[2]}`}</span>{:else}{next.label}{/if}</span
			>
		</button>
	{/if}
{/snippet}

{#snippet moreButton()}
	<button
		class="btn icon more"
		disabled={saving}
		title="More"
		aria-label="More actions"
		aria-haspopup="menu"
		onclick={openMore}
	>
		<Icon name="more" size={20} />
	</button>
{/snippet}

{#if part === 'rating'}
	{#if tracked}<Rating value={rating} onchange={(v) => save({ rating: v })} />{/if}
{:else}
	<div class="track" class:bar={part === 'bar'}>
		{#if !tracked}
			<button
				class="btn primary large add-first"
				disabled={saving}
				aria-haspopup={tap || !out ? undefined : 'menu'}
				aria-label={out ? 'Add to library' : undefined}
				onclick={add}
			>
				<Icon name="plus" size={20} />
				<!-- One flex item, so the button's gap never falls inside the words. -->
				{#if out}<span class="words">Add <span class="roomy">to library</span></span>{:else}<span
						class="words">Add to Watchlist</span
					>{/if}
			</button>
			{#if out && kind === 'movie'}
				<!-- A film is seen in one sitting: no start to mark, only the end. -->
				<button class="btn on large start" disabled={saving} onclick={seen}>
					<Icon name="check" size={20} />
					<span class="words">Seen it</span>
				</button>
			{:else if out}
				<!-- It says where you are with it, not that something plays. -->
				<button
					class="btn on large start"
					disabled={saving}
					aria-label={isReading(kind) ? "I'm reading it" : "I'm watching it"}
					onclick={() => save({ status: 'watching' })}
				>
					<Icon name={STATUS_ICON.watching} size={20} />
					<span class="words"
						>{isReading(kind) ? "I'm reading" : "I'm watching"}<span class="roomy">&#32;it</span
						></span
					>
				</button>
			{/if}
			{#if part === 'row'}
				{@render children?.()}
				{@render moreButton()}
			{/if}
		{:else if part === 'bar'}
			<!-- The status, then what to tick next, which takes the room. -->
			{@render status()}
			{@render nextButton()}
		{:else}
			{@render nextButton()}
			{@render status()}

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
				<Icon name="heart" filled={item.entry?.favourite} size={20} />
			</button>

			{@render children?.()}
			{@render moreButton()}
		{/if}
	</div>
{/if}

<style>
	.track {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
	}

	/* A heart that is on is red, whatever the accent. */
	.btn.icon.on {
		color: var(--bad);
		border-color: color-mix(in srgb, var(--bad) 50%, transparent);
		background: color-mix(in srgb, var(--bad) 8%, transparent);
	}

	/* The icons stay inside the button however little room it has; the
	   words give way instead. */
	.add-first,
	.start,
	.next {
		min-width: 0;
	}

	.add-first > :global(svg),
	.start > :global(svg),
	.next > :global(svg) {
		flex: none;
	}

	.words {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	/* A phone's bar: two buttons the width of the screen between them. The
	   filled one takes what the other leaves. */
	.bar {
		flex-wrap: nowrap;
		gap: 8px;
		container-type: inline-size;
	}

	/* A narrow phone keeps the words whole: "Add" and "I'm watching", never
	   "Add to li…". */
	@container (max-width: 400px) {
		.roomy {
			display: none;
		}
	}

	.bar > .primary,
	.bar > :global(.select:only-child) {
		flex: 1 1 0;
	}

	.bar > .start,
	.bar > :global(.select:not(:only-child)) {
		flex: none;
		max-width: 50%;
	}

	.bar > :global(.select) :global(.trigger) {
		width: 100%;
	}

	/* Not out yet: the Watchlist is the one thing to do. */
	.bar > .add-first:only-child {
		flex: 1;
	}
</style>
