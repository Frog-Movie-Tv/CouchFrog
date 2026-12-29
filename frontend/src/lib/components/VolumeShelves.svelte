<script lang="ts">
	import { untrack } from 'svelte';
	import { api, img } from '#lib/api';
	import { toasts } from '#lib/toast.svelte';
	import type { LibraryItem, Volume, VolumeSets } from '#lib/types';
	import { editionNamed, tickable, volumeRead, type PrintingPlace } from '#lib/volumes';
	import Poster from '#lib/components/Poster.svelte';
	import Rail from '#lib/components/Rail.svelte';
	import ReadCard from '#lib/components/ReadCard.svelte';
	import Select from '#lib/components/Select.svelte';

	/*
	 * A manga's collected volumes, one row per edition: the plain volumes,
	 * then a deluxe or omnibus run. AniList keeps a manga as one title, so
	 * its books come from Hardcover, asked apart from the page: the page
	 * never waits for them, and nothing shows when there are none. Novels
	 * made from the manga stand under them; they are in Books as well. A
	 * comic's collected editions are drawn the same way, over its issues.
	 *
	 * A volume is the manga, never a book of its own: pressing its cover
	 * reads up to the end of it (`volumes::tick` on the server, which puts
	 * the manga in the library and finishes it with its last volume), by the
	 * chapters it holds where they are known, else by hand. Only one edition
	 * is ticked: the plain volumes, or the one the reader says they read.
	 */
	interface Props {
		item: LibraryItem;
		onchange: (item: LibraryItem) => void;
		/** Where the reader is in a printing they follow, for the page's head. */
		onplace?: (place: PrintingPlace | null) => void;
	}

	let { item, onchange, onplace }: Props = $props();

	type Set = VolumeSets['sets'][number];

	/** When to ask again while the server is still looking. */
	const AGAIN = [2000, 4000, 8000, 16000, 30000];

	let found = $state<Set[]>([]);
	let novels = $state<Volume[]>([]);
	/** The edition followed: 0 for the plain volumes. */
	let edition = $state(0);
	let rows = $state<Record<number, HTMLElement | undefined>>({});

	$effect(() => {
		const id = item.id;
		let gone = false;
		let timer: ReturnType<typeof setTimeout> | undefined;
		untrack(() => {
			found = [];
			novels = [];
			edition = 0;
		});
		const ask = (tries: number) => {
			api
				.volumes(id)
				.then((res) => {
					if (gone) return;
					// The one being read stands first when the page opens.
					found = res.sets
						.filter((set) => set.books.length > 0)
						.sort((a, b) => Number(b.edition === res.edition) - Number(a.edition === res.edition));
					novels = res.novels ?? [];
					edition = res.edition ?? 0;
					if (res.pending && tries < AGAIN.length) {
						timer = setTimeout(() => ask(tries + 1), AGAIN[tries]);
					} else if (tries > 0 && untrack(() => item.entry)) {
						// Their covers were not known yet when the page was read.
						void again();
					}
				})
				.catch(() => {
					// An extra: the page is whole without it.
				});
		};
		ask(0);
		return () => {
			gone = true;
			clearTimeout(timer);
		};
	});

	const at = $derived({
		chapter: item.watched_episodes ?? 0,
		volume: item.volume,
		completed: item.entry?.status === 'completed'
	});
	/** The set whose books carry ticks, when any does: the one followed, or
	 *  the only one there is to follow. */
	const followed = $derived.by(() => {
		const can = found.filter((set) => set.ticks);
		return can.find((set) => set.edition === edition) ?? (can.length === 1 ? can[0] : undefined);
	});
	const isRead = (book: Volume) => volumeRead(book, at, followed?.by_hand);
	/** The followed books that can be ticked: a volume 0 is not counted. */
	const counted = $derived(
		followed?.books.filter((book) => tickable(book, followed.by_hand)) ?? []
	);
	const readCount = $derived(counted.filter(isRead).length);
	/** The first one not read yet, once one is. */
	const next = $derived(counted.find((book) => !isRead(book)));

	/** The one whose cover the library shows for the whole title. */
	const onShelf = $derived(
		item.entry
			? followed?.books.find((book) => book.cover && book.cover === item.poster_path)
			: null
	);

	$effect(() => {
		const set = item.entry && followed?.edition ? followed : null;
		const upTo = next;
		onplace?.(
			set
				? {
						name: editionNamed(set.name, item.name),
						read: readCount,
						of: counted.length,
						next: upTo?.position ?? null,
						press: upTo ? () => press(upTo) : null
					}
				: null
		);
	});

	/** The row that was already turned to where the reader is. */
	let turned = '';

	// The next volume stands near the row's start once it is drawn, so a
	// reader forty volumes in does not scroll past them all. Once per row: a
	// tick must not move what was just pressed.
	$effect(() => {
		const key = followed ? `${item.id}:${followed.edition}` : '';
		if (key === turned) return;
		const row = followed && rows[followed.edition]?.querySelector<HTMLElement>('.track');
		if (!row) return;
		turned = key;
		if (!next || untrack(() => readCount) < 3) return;
		const card = row.querySelector<HTMLElement>(`[data-place="${next.position}"]`);
		if (card) row.scrollLeft = Math.max(0, card.offsetLeft - row.offsetLeft - 40);
	});

	/** What can be followed: offered on the first row once there is a choice. */
	const choices = $derived(
		found
			.filter((set) => set.ticks)
			.map((set) => ({
				value: String(set.edition),
				label: set.edition === 0 ? 'Normal volumes' : editionNamed(set.name, item.name)
			}))
	);

	/** "Volume 3", or "Volumes 1-3" kept as the book's own name says it. */
	const place = (position: number | null) =>
		position === null
			? undefined
			: `Volume ${Number.isInteger(position) ? position : position.toFixed(1)}`;

	let busy = $state(false);

	/** The title as the server has it now, for the page. */
	async function again() {
		onchange((await api.title(item.id)).item);
	}

	async function press(book: Volume) {
		if (!followed || book.position === null || busy) return;
		const set = followed;
		const read = !isRead(book);
		const added = !item.entry;
		const name = place(book.position) ?? book.name;
		busy = true;
		try {
			const { item: updated, before } = await api.tickVolume(
				item.id,
				set.edition,
				book.position,
				read
			);
			edition = set.edition;
			onchange(updated);
			const said =
				updated.entry?.status === 'completed' && read
					? `Finished ${item.name}`
					: read
						? `Read up to the end of ${name}`
						: `${name} marked unread`;
			toasts.undoable(said, async () => {
				if (added) await api.bulk({ action: 'remove', title_ids: [item.id] });
				else await api.bulk({ action: 'unmark', entries: before });
				await again();
			});
		} catch (e) {
			toasts.error(e);
		} finally {
			busy = false;
		}
	}

	async function follow(to: number) {
		if (to === edition && item.entry) return;
		const before = edition;
		const added = !item.entry;
		edition = to;
		try {
			await api.followEdition(item.id, to);
			await again();
			toasts.undoable(
				`Reading ${choices.find((c) => Number(c.value) === to)?.label ?? 'the normal volumes'}`,
				async () => {
					edition = before;
					if (added) await api.bulk({ action: 'remove', title_ids: [item.id] });
					else await api.followEdition(item.id, before);
					await again();
				}
			);
		} catch (e) {
			edition = before;
			toasts.error(e);
		}
	}
</script>

{#each found as set, i (set.edition)}
	{@const ticked = set === followed}
	<section class="volumes" bind:this={rows[set.edition]}>
		<Rail
			title={(i === 0 && choices.length > 1) || set.edition === 0
				? i === 0
					? 'Volumes'
					: 'Normal volumes'
				: editionNamed(set.name, item.name)}
		>
			{#snippet action()}
				{#if ticked && item.entry}
					<span class="tally" class:beside={i === 0 && choices.length > 1}
						>{readCount} of {counted.length} read</span
					>
				{/if}
				{#if i === 0 && choices.length > 1}
					<Select
						compact
						label="Which edition you are reading"
						value={String(edition)}
						options={choices}
						onchange={(to) => follow(Number(to))}
					/>
				{:else if set.ticks && !ticked}
					<button class="btn small" onclick={() => follow(set.edition)}>
						I'm reading this edition
					</button>
				{/if}
			{/snippet}
			{#each set.books as book (book.position)}
				{@const can = ticked && tickable(book, set.by_hand)}
				{@const read = can && isRead(book)}
				{@const name = place(book.position) ?? book.name}
				<ReadCard
					src={img(book.cover, 'w342')}
					{name}
					title={book.cover ? book.name : item.name}
					sub={ticked && book === onShelf ? 'On your shelf now' : book.year}
					{read}
					next={book === next}
					hint={read ? `Mark ${name} unread` : `Mark read up to ${name}`}
					place={book.position ?? book.name}
					onpress={can ? () => press(book) : undefined}
				/>
			{/each}
		</Rail>
	</section>
{/each}

{#if novels.length}
	<section class="volumes">
		<Rail title="Novels made from this">
			{#each novels as book (book.hardcover_id)}
				<Poster
					book
					kind="book"
					ref={{ hardcover_id: book.hardcover_id }}
					name={book.name}
					posterPath={book.cover}
					year={book.year}
				/>
			{/each}
		</Rail>
	</section>
{/if}

<style>
	.volumes {
		margin-bottom: var(--section-gap);
	}
	.tally {
		color: var(--text-dim);
		font-size: 0.85rem;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	/* A phone's row has the picker there, and the chapter panel says it. */
	@media (max-width: 480px) {
		.tally.beside {
			display: none;
		}
	}
</style>
