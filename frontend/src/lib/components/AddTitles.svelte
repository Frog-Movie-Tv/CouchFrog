<!--
	Add to a shelf, from everything there is: one search over films, shows,
	anime, manga, comics and books, or your own library. Each source answers
	when it can and its results are placed as they come (`lib/search-merge.ts`,
	as Search does it); a press puts a title on the shelf, a second takes it off.
-->
<script lang="ts">
	import { fade, fly } from 'svelte/transition';
	import { api, frogId, img, isAbort, MORE_PAUSE } from '#lib/api';
	import { year as yearOf } from '#lib/format';
	import { backCloses } from '#lib/layers.svelte';
	import { ranked, settle, type Placed } from '#lib/search-merge';
	import { titleKey } from '#lib/titles';
	import { toasts } from '#lib/toast.svelte';
	import {
		isLightNovel,
		isReading,
		kindLabel,
		type LibraryItem,
		type SearchItem
	} from '#lib/types';
	import { SvelteMap } from 'svelte/reactivity';
	import Icon from './Icon.svelte';

	interface Props {
		shelfId: number;
		shelfName: string;
		/** Frog's ids of what stands on the shelf. */
		onShelf: Set<number>;
		/** Something was put on or taken off. */
		onchange: () => unknown;
		onclose: () => void;
	}

	let { shelfId, shelfName, onShelf, onchange, onclose }: Props = $props();

	interface Row {
		key: string;
		/** Frog's id, once it keeps the title. */
		id: number | null;
		name: string;
		kind: string;
		facts: string;
		poster: string | null;
		reading: boolean;
		found: SearchItem | null;
	}

	const SCOPES = [
		{ id: 'all', label: 'Everything' },
		{ id: 'watch', label: 'Watch' },
		{ id: 'read', label: 'Read' },
		{ id: 'mine', label: 'In my library' }
	] as const;

	/** How long to wait before asking a source that is still looking again. */
	const AGAIN = [300, 1200, 2500, 5000, 8000];
	/** Rows that keep their place when a slow source answers. */
	const STILL = 6;
	const MOST = 60;

	let q = $state('');
	let scope = $state<(typeof SCOPES)[number]['id']>('all');
	let library = $state.raw<LibraryItem[]>([]);
	let libraryRead = $state(false);

	backCloses(
		() => true,
		() => onclose()
	);

	function onKey(event: KeyboardEvent) {
		if (event.key === 'Escape') onclose();
	}

	$effect(() => {
		// Without a part named: what is watched and what is read, together.
		api
			.library({ sort: 'added', order: 'desc' })
			.then(({ items }) => {
				library = items;
			})
			.catch((e) => toasts.error(e))
			.finally(() => (libraryRead = true));
	});

	/** What each source answered these words, and the order it all stands in. */
	let answers = $state.raw<Record<string, SearchItem[]>>({});
	let order = $state.raw<string[]>([]);
	let asking = $state(0);
	let token = 0;

	const words = $derived(q.trim());
	const searching = $derived(scope !== 'mine' && words.length > 1);

	$effect(() => {
		const term = words;
		const mine = ++token;
		if (!searching) {
			asking = 0;
			return;
		}
		const calling = new AbortController();
		const waits: ReturnType<typeof setTimeout>[] = [];
		const fresh: Record<string, SearchItem[]> = {};
		let first = true;

		const place = (source: string, items: SearchItem[]) => {
			fresh[source] = items;
			answers = { ...fresh };
			const placed: Placed[] = Object.values(fresh)
				.flat()
				.map((i) => ({ key: titleKey(i), rank: i.rank ?? 0 }));
			order = first ? ranked(placed).map((p) => p.key) : settle(order, placed, STILL);
			first = false;
		};
		/** Ask a source, again while it says more is on its way. */
		const ask = (
			source: string,
			call: () => Promise<{ items: SearchItem[]; pending?: boolean }>,
			tries = 0
		) => {
			call()
				.then(({ items, pending }) => {
					if (mine !== token) return;
					if (items.length || !pending) place(source, items);
					if (pending && tries < AGAIN.length) {
						waits.push(setTimeout(() => ask(source, call, tries + 1), AGAIN[tries]));
					} else asking--;
				})
				.catch((e) => {
					if (mine !== token || isAbort(e)) return;
					asking--;
				});
		};

		asking = 5;
		const s = calling.signal;
		waits.push(
			setTimeout(() => {
				ask('watch', async () => {
					const { results } = await api.search(term, 1, {}, s);
					// What Frog keeps to read comes from its own source, once.
					return { items: results.filter((r) => !isReading(r.kind)) };
				});
				ask('anime', async () => {
					const r = await api.searchMore(term, s);
					return { items: r.anime ?? [], pending: r.pending };
				});
				ask('manga', async () => {
					const r = await api.searchManga(term, s);
					return { items: r.manga, pending: r.pending };
				});
				ask('books', async () => {
					const r = await api.searchBooks(term, s);
					return { items: r.books, pending: r.pending };
				});
				ask('comics', async () => {
					const r = await api.searchComics(term, s);
					return { items: r.comics, pending: r.pending };
				});
			}, MORE_PAUSE)
		);
		return () => {
			calling.abort();
			for (const wait of waits) clearTimeout(wait);
		};
	});

	const facts = (...parts: (string | number | null | undefined)[]) =>
		parts.filter(Boolean).join(', ');

	const found = $derived.by((): Row[] => {
		const by: Record<string, SearchItem> = {};
		for (const item of Object.values(answers).flat()) by[titleKey(item)] ??= item;
		return order
			.map((key) => by[key])
			.filter((item) => !!item)
			.map((item) => ({
				key: titleKey(item),
				id: item.id ?? null,
				name: item.name,
				kind: item.anime ? 'Anime' : kindLabel(item),
				facts: facts(item.authors?.[0], item.year),
				poster: item.poster_path,
				reading: isReading(item.kind) || isLightNovel(item),
				found: item
			}));
	});

	const folded = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

	const own = $derived.by((): Row[] => {
		const needle = folded(words);
		return library
			.filter((i) => !needle || (i.search_name ?? folded(i.name)).includes(needle))
			.map((i) => ({
				key: `own:${i.id}`,
				id: i.id,
				name: i.name,
				kind: kindLabel(i),
				facts: yearOf(i.release_date),
				poster: i.poster_path,
				reading: isReading(i.kind),
				found: null
			}));
	});

	const rows = $derived(
		(searching ? found : own)
			.filter((r) => (scope === 'watch' ? !r.reading : scope === 'read' ? r.reading : true))
			.slice(0, MOST)
	);

	/** Put on here from a search, before the shelf's own answer says so. */
	const put = new SvelteMap<string, number>();
	let busy = $state<string | null>(null);

	const idOf = (row: Row) => row.id ?? put.get(row.key) ?? null;
	const isOn = (row: Row) => {
		const id = idOf(row);
		return id !== null && onShelf.has(id);
	};

	async function press(row: Row) {
		if (busy) return;
		busy = row.key;
		try {
			const on = isOn(row);
			const id = idOf(row) ?? (await frogId(row.found!));
			put.set(row.key, id);
			if (on) await api.removeFromShelf(shelfId, id);
			else await api.addToShelf(shelfId, id);
			await onchange();
		} catch (e) {
			toasts.error(e);
		} finally {
			busy = null;
		}
	}
</script>

<svelte:window onkeydown={onKey} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" transition:fade={{ duration: 120 }} onclick={onclose}></div>

<div
	class="dialog"
	role="dialog"
	aria-modal="true"
	aria-labelledby="add-titles-title"
	transition:fly={{ y: 16, duration: 180 }}
>
	<button type="button" class="btn ghost small close" aria-label="Close" onclick={onclose}>
		<Icon name="x" size={16} />
	</button>
	<h2 id="add-titles-title">Add to {shelfName}</h2>

	<label class="box">
		<Icon name="search" size={18} />
		<!-- svelte-ignore a11y_autofocus -->
		<input
			type="search"
			enterkeyhint="search"
			autofocus
			placeholder={scope === 'mine' ? 'Search your library' : 'Search any title'}
			aria-label={scope === 'mine' ? 'Search your library' : 'Search any title'}
			bind:value={q}
		/>
	</label>

	<div class="chips" role="group" aria-label="Where to look">
		{#each SCOPES as s (s.id)}
			<button
				type="button"
				class="chip"
				class:on={scope === s.id}
				aria-pressed={scope === s.id}
				onclick={() => (scope = s.id)}>{s.label}</button
			>
		{/each}
	</div>

	{#if rows.length}
		<ul>
			{#each rows as row (row.key)}
				{@const on = isOn(row)}
				<li>
					{#if row.poster}
						<img class:read={row.reading} src={img(row.poster, 'w92')} alt="" loading="lazy" />
					{:else}
						<span class="thumb"></span>
					{/if}
					<span class="what">
						<strong>{row.name}</strong>
						<span class="line"
							><b>{row.kind}</b>{#if row.facts}<span>{` · ${row.facts}`}</span>{/if}</span
						>
					</span>
					<button
						type="button"
						class="btn icon put"
						class:on
						aria-pressed={on}
						aria-label="{on ? 'Take off' : 'Add'} {row.name}"
						disabled={busy === row.key}
						onclick={() => press(row)}
					>
						<Icon name={on ? 'check' : 'plus'} size={18} />
					</button>
				</li>
			{/each}
		</ul>
	{:else}
		<p class="faint" role="status">
			{#if searching ? asking > 0 : !libraryRead}
				Searching
			{:else if words}
				Nothing by that name.
			{:else}
				Type a name. What you add here stays out of your library until you start it.
			{/if}
		</p>
	{/if}
</div>

<style>
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 95;
		background: rgba(0, 0, 0, 0.55);
	}

	/* One height whatever is found, so the field stays under the hand. */
	.dialog {
		position: fixed;
		z-index: 96;
		left: 50%;
		top: 50%;
		transform: translate(-50%, -50%);
		width: min(560px, calc(100vw - 28px));
		height: min(720px, calc(100dvh - 40px));
		display: flex;
		flex-direction: column;
		gap: 14px;
		padding: 22px 22px 0;
		border-radius: var(--radius-lg);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-3);
	}

	h2 {
		padding-right: 44px;
		font-size: 1.35rem;
	}

	.close {
		position: absolute;
		top: 16px;
		right: 14px;
	}

	.box {
		display: flex;
		align-items: center;
		gap: 12px;
		height: 50px;
		padding: 0 16px;
		border: 1px solid var(--line-strong);
		border-radius: 14px;
		background: var(--bg-elev-2);
		color: var(--text-dim);
	}

	.box:focus-within {
		border-color: var(--accent);
	}

	.box input {
		flex: 1;
		min-width: 0;
		height: 100%;
		border: 0;
		outline: 0;
		background: none;
		color: var(--text);
		font: inherit;
		font-size: 1rem;
	}

	.chips {
		flex: none;
	}

	ul {
		flex: 1;
		min-height: 0;
		margin: 0 -10px;
		padding: 0 10px 18px;
		overflow-y: auto;
		overscroll-behavior: contain;
		list-style: none;
	}

	li {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 8px 0;
	}

	img,
	.thumb {
		flex: none;
		width: 40px;
		height: 60px;
		border-radius: 5px;
		object-fit: cover;
		background: var(--bg-elev-2);
	}

	/* Something read shows its pages, as it does on the shelf. */
	img.read {
		border-radius: 2px 4px 4px 2px;
		box-shadow:
			1px 1px 0 #cfc9bb,
			3px 2px 0 #e9e4d8;
	}

	.what {
		display: flex;
		flex: 1;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
	}

	.what strong {
		font-size: 0.95rem;
		font-weight: 600;
		line-height: 1.3;
	}

	.line {
		color: var(--text-dim);
		font-size: 0.8125rem;
	}

	.line b {
		color: var(--accent-tint);
		font-weight: 600;
	}

	.put {
		flex: none;
		width: 44px;
		min-height: 44px;
	}

	.put.on {
		border-color: transparent;
		background: var(--status-completed);
		color: var(--status-completed-ink, var(--status-on));
	}

	p {
		font-size: 0.9rem;
	}

	/* A phone gets a sheet along the bottom, in reach of a thumb. */
	@media (max-width: 600px) {
		.dialog {
			top: auto;
			bottom: 0;
			transform: translateX(-50%);
			width: 100vw;
			height: 88dvh;
			padding: 26px 20px 0;
			border-radius: 20px 20px 0 0;
		}

		.dialog::before {
			content: '';
			position: absolute;
			top: 8px;
			left: 50%;
			width: 36px;
			height: 4px;
			margin-left: -18px;
			border-radius: 2px;
			background: var(--line-strong);
		}

		.chips {
			flex-wrap: nowrap;
			margin: 0 -20px;
			padding: 0 20px;
			overflow-x: auto;
			scrollbar-width: none;
		}

		ul {
			padding-bottom: calc(18px + env(safe-area-inset-bottom));
		}
	}
</style>
