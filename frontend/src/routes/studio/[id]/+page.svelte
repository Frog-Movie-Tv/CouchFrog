<script lang="ts">
	import { session } from '#lib/session.svelte';
	import { NAME } from '#lib/brand';
	import { titleKey } from '#lib/titles';
	import { uniqueBy } from '#lib/unique';
	import { page } from '$app/state';
	import { api, img } from '#lib/api';
	import { titleMenu } from '#lib/menus';
	import Empty from '#lib/components/Empty.svelte';
	import Grid from '#lib/components/Grid.svelte';
	import LoadMore from '#lib/components/LoadMore.svelte';
	import Poster from '#lib/components/Poster.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { failure, type Failure } from '#lib/failure';
	import { addMany, chooseStatus } from '#lib/add';
	import Icon from '#lib/components/Icon.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import PickBar from '#lib/components/PickBar.svelte';
	import StandIn from '#lib/components/StandIn.svelte';
	import { SvelteSet } from 'svelte/reactivity';
	import type { Kind, SearchItem, StudioDetail } from '#lib/types';

	let studio = $state<StudioDetail | null>(null);
	let loading = $state(true);
	let error = $state<Failure | null>(null);
	let only = $state<Kind | null>(null);
	let expanded = $state(false);
	let loadingMore = $state(false);

	const id = $derived(Number(page.params.id));

	$effect(() => {
		void load(id);
	});

	let token = 0;

	/** A right-click's offer on a title; the page reads itself again after. None while choosing. */
	const menuOf = (item: SearchItem) =>
		selecting
			? undefined
			: titleMenu({ ...item, status: item.in_library }, { onchanged: () => load(id) });

	async function load(studioId: number) {
		const mine = ++token;
		loading = true;
		error = null;
		try {
			const res = await api.studio(studioId);
			if (mine !== token) return;
			studio = res;
		} catch (e) {
			if (mine !== token) return;
			error = failure(e, {
				title: "This studio isn't on TMDB",
				hint: 'The link may be wrong, or TMDB has removed it.'
			});
		} finally {
			if (mine === token) loading = false;
		}
	}

	/** The next page of what the studio made, added to the end. */
	async function loadMore() {
		const next = studio?.next_page;
		if (!studio || !next || loadingMore) return;
		const mine = token;
		loadingMore = true;
		try {
			const res = await api.studio(id, next);
			if (mine !== token || !studio) return;
			studio = { ...studio, titles: [...studio.titles, ...res.titles], next_page: res.next_page };
		} catch {
			// The button stays; pressing it again tries again.
		} finally {
			loadingMore = false;
		}
	}

	const titles = $derived(uniqueBy(studio?.titles ?? [], titleKey));
	const films = $derived(titles.filter((t) => t.kind === 'movie').length);
	const shows = $derived(titles.filter((t) => t.kind === 'tv').length);
	const shown = $derived(titles.filter((t) => !only || t.kind === only));
	/** What stands as finished in the library, of what is listed so far. */
	const finished = $derived(titles.filter((t) => t.in_library === 'completed').length);
	const logo = $derived(img(studio?.logo_path, 'w300'));
	// A studio with no logo borrows a still from its best-known title.
	const borrowed = $derived.by(() => {
		if (logo) return null;
		const top = titles.find((t) => t.backdrop_path || t.poster_path);
		return top ? img(top.backdrop_path ?? top.poster_path, 'w300') : null;
	});

	// Choosing many: a tap ticks a title instead of opening it. What is
	// already in your library shows where it is and cannot be ticked.
	let selecting = $state(false);
	let adding = $state(false);
	const picked = new SvelteSet<string>();
	const free = $derived(shown.filter((t) => !t.in_library));
	const chosen = $derived(free.filter((t) => picked.has(titleKey(t))));

	function toggle(item: SearchItem) {
		const key = titleKey(item);
		if (picked.has(key)) picked.delete(key);
		else picked.add(key);
	}

	function selectAll() {
		const every = chosen.length === free.length;
		picked.clear();
		if (!every) for (const t of free) picked.add(titleKey(t));
	}

	function stopSelecting() {
		selecting = false;
		picked.clear();
	}

	/** What makes a poster a tick box while choosing. */
	function pickable(item: SearchItem) {
		if (!selecting) return {};
		const held = !!item.in_library;
		return {
			role: 'checkbox',
			'aria-checked': held ? undefined : picked.has(titleKey(item)),
			'aria-disabled': held ? true : undefined,
			onclick: (e: MouseEvent) => {
				e.preventDefault();
				e.stopPropagation();
				if (!held) toggle(item);
			},
			onkeydown: (e: KeyboardEvent) => {
				if (e.key !== ' ') return;
				e.preventDefault();
				if (!held) toggle(item);
			}
		};
	}

	/** Every ticked title into the library, with the status chosen for all of them. */
	async function addChosen(e: MouseEvent) {
		const list = chosen;
		if (!list.length) return;
		const naming = list.length === 1 ? list[0].name : `${list.length} titles`;
		const status = await chooseStatus(
			{ name: naming, kind: list.every((t) => t.kind === 'movie') ? 'movie' : 'tv' },
			e.currentTarget as HTMLElement,
			{ event: e, title: `Add ${naming}` }
		);
		if (!status) return;
		adding = true;
		try {
			const done = await addMany(list, status, () => load(id));
			if (done) picked.clear();
		} finally {
			adding = false;
		}
	}
</script>

<svelte:head>
	<title>
		{studio?.name ? `${studio.name} · ${NAME}` : error ? `${error.heading} · ${NAME}` : NAME}
	</title>
</svelte:head>

<div class="page">
	<PhoneHead back="/search" />
	{#if loading && !studio}
		<Spinner label="Loading" />
	{:else if error}
		<Empty art={error.missing ? 'lost' : 'failed'} title={error.title} hint={error.hint}>
			{#if !error.missing}
				<button class="btn primary" onclick={() => load(id)}>Try again</button>
			{/if}
			<a class="btn" class:primary={error.missing} href="/">Go home</a>
		</Empty>
	{:else if studio}
		<header class="head">
			<div class="mark" class:blank={!logo && !borrowed} class:borrowed>
				{#if logo}
					<img src={logo} alt="" />
				{:else if borrowed}
					<StandIn src={borrowed} />
				{:else}
					<Icon name="film" size={30} />
				{/if}
			</div>
			<div class="info">
				<p class="eyebrow">Studio</p>
				<h1>{studio.name}</h1>
				<p class="line">
					{titles.length}{studio.next_page ? '+' : ''}
					{titles.length === 1 ? 'title' : 'titles'}{#if session.authenticated}&nbsp;· you have seen {finished}{/if}{#if studio.headquarters || studio.country}
						<span class="place"> · {studio.headquarters ?? studio.country}</span>{/if}
				</p>
			</div>
			<div class="tools">
				{#if films && shows}
					<div class="segmented" role="group" aria-label="Show">
						<button class="chip" class:on={!only} onclick={() => (only = null)}>All</button>
						<button class="chip" class:on={only === 'movie'} onclick={() => (only = 'movie')}>
							Films <span class="faint">{films}</span>
						</button>
						<button class="chip" class:on={only === 'tv'} onclick={() => (only = 'tv')}>
							Shows <span class="faint">{shows}</span>
						</button>
					</div>
				{/if}
				{#if titles.length && !selecting}
					<button class="btn select" onclick={() => (selecting = true)}>
						<Icon name="check" size={16} /> Select
					</button>
				{/if}
			</div>
		</header>
		{#if titles.length}
			<div
				class="seen-bar"
				role="img"
				aria-label="{finished} of {titles.length} seen"
				style:--done={finished / titles.length}
			></div>
		{/if}
		{#if studio.description}
			<p class="bio" class:clamped={!expanded}>{studio.description}</p>
			<button class="btn ghost small more" onclick={() => (expanded = !expanded)}>
				{expanded ? 'Show less' : 'Read more'}
			</button>
		{/if}

		{#if !shown.length}
			<Empty art="search" title="Nothing listed yet" hint="TMDB has no titles for this studio." />
		{:else}
			<Grid>
				{#each shown as item (titleKey(item))}
					<Poster
						{...pickable(item)}
						morph={!selecting}
						selected={selecting && !item.in_library ? picked.has(titleKey(item)) : undefined}
						menu={menuOf(item)}
						kindBadge={films > 0 && shows > 0}
						kind={item.kind}
						ref={item}
						name={item.name}
						posterPath={item.poster_path}
						fallbackPath={item.backdrop_path}
						year={item.year}
						status={item.in_library}
					/>
				{/each}
			</Grid>
			<LoadMore more={!!studio.next_page} loading={loadingMore} onmore={loadMore} />
		{/if}
	{/if}
</div>

{#if selecting}
	<PickBar
		count={chosen.length}
		selectable={free.length}
		busy={adding}
		onselectall={selectAll}
		onadd={addChosen}
		ondone={stopSelecting}
	/>
{/if}

<style>
	.head {
		display: flex;
		gap: 18px;
		align-items: center;
	}

	/* Logos are drawn for white paper, often dark on transparent, so they sit
	   on a light tile in every theme. */
	.mark {
		flex: none;
		display: grid;
		place-items: center;
		width: 84px;
		height: 84px;
		padding: 10px;
		border-radius: 18px;
		background: #f6f4ec;
		border: 1px solid var(--line);
	}

	.mark.borrowed {
		padding: 0;
		overflow: hidden;
		background: var(--bg-elev-2);
	}

	.mark img {
		max-width: 100%;
		max-height: 100%;
		object-fit: contain;
	}

	.mark.blank {
		background: var(--bg-elev-2);
		color: var(--text-dim);
	}

	.info {
		flex: 1;
		min-width: 0;
	}

	.info h1 {
		font-size: 2.25rem;
		font-weight: 700;
		line-height: 1.15;
	}

	.eyebrow {
		margin: 0 0 2px;
	}

	.line {
		margin: 4px 0 0;
		font-size: 0.9375rem;
		color: var(--text-dim);
	}

	.tools {
		flex: none;
		display: flex;
		align-items: center;
		gap: 10px;
	}

	/* How much of it is seen, the page's width. */
	.seen-bar {
		position: relative;
		height: 6px;
		margin: 18px 0 20px;
		overflow: hidden;
		border-radius: var(--radius-pill);
		background: var(--bg-hover);
	}

	.seen-bar::after {
		content: '';
		position: absolute;
		inset: 0 auto 0 0;
		width: calc(var(--done) * 100%);
		border-radius: inherit;
		background: var(--accent);
	}

	.bio {
		max-width: 70ch;
		margin: 0 0 6px;
		color: var(--text-dim);
		line-height: 1.55;
	}

	.bio.clamped {
		display: -webkit-box;
		-webkit-line-clamp: 3;
		line-clamp: 3;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	.more {
		margin: 0 0 16px -10px;
	}

	/* Room under the grid for the bar while choosing. */
	.page:has(~ :global(.bar)) {
		padding-bottom: 90px;
	}

	/* A phone: the mark, the name and Select on one row, the kinds under the bar. */
	@media (max-width: 760px) {
		.head {
			flex-wrap: wrap;
			gap: 12px;
		}

		.mark {
			width: 56px;
			height: 56px;
			padding: 6px;
			border-radius: 14px;
		}

		.info h1 {
			font-size: 1.25rem;
		}

		.line {
			margin-top: 2px;
			font-size: 0.8125rem;
		}

		.place {
			display: none;
		}

		.tools {
			display: contents;
		}

		.select {
			order: 1;
		}

		.info {
			flex: 1 1 0;
		}

		.tools .segmented {
			order: 3;
			flex: 0 0 100%;
			width: max-content;
		}

		.seen-bar {
			margin: 14px 0;
		}
	}
</style>
