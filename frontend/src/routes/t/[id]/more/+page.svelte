<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { page } from '$app/state';
	import { api } from '#lib/api';
	import Empty from '#lib/components/Empty.svelte';
	import Grid from '#lib/components/Grid.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import LoadMore from '#lib/components/LoadMore.svelte';
	import Poster from '#lib/components/Poster.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { failure, type Failure } from '#lib/failure';
	import { titleMenu } from '#lib/menus';
	import { titleKey } from '#lib/titles';
	import { uniqueBy } from '#lib/unique';
	import type { SearchItem } from '#lib/types';

	const CANNOT_LOAD = { title: 'Could not find more like this', hint: 'Try again in a minute.' };

	const id = $derived(Number(page.params.id));

	let name = $state('');
	let items = $state<SearchItem[]>([]);
	let next = $state<number | null>(null);
	let loading = $state(true);
	let growing = $state(false);
	let failed = $state<Failure | null>(null);
	let token = 0;
	let only = $state<'movie' | 'tv' | null>(null);

	// The chips show only when both kinds are here; counts are of what is listed so far.
	const films = $derived(items.some((t) => t.kind === 'movie'));
	const shows = $derived(items.some((t) => t.kind === 'tv'));
	const shown = $derived(items.filter((t) => !only || t.kind === only));

	$effect(() => {
		void load(id);
	});

	async function load(titleId: number) {
		const mine = ++token;
		loading = true;
		failed = null;
		try {
			const answer = await api.moreLike(titleId, 1);
			if (mine !== token) return;
			name = answer.seed.name;
			items = uniqueBy(answer.items, titleKey);
			next = answer.next_page;
		} catch (e) {
			if (mine === token) failed = failure(e, CANNOT_LOAD);
		} finally {
			if (mine === token) loading = false;
		}
	}

	async function more() {
		if (next === null || growing) return;
		growing = true;
		const mine = token;
		try {
			const answer = await api.moreLike(id, next);
			if (mine !== token) return;
			items = uniqueBy([...items, ...answer.items], titleKey);
			next = answer.next_page;
		} catch {
			next = null;
		} finally {
			growing = false;
		}
	}

	/** A right-click's offer on a title; the list reads itself again after. */
	const menuOf = (item: SearchItem) =>
		titleMenu({ ...item, status: item.in_library }, { onchanged: () => load(id) });
</script>

<svelte:head>
	<title>{pageTitle(name ? `More like ${name}` : 'More like this')}</title>
</svelte:head>

<div class="page">
	<PhoneHead title="More like this" back="/t/{id}" />
	{#if name}
		<!-- On a computer the way back carries the title's name; a phone has its back button. -->
		<a class="back" href="/t/{id}"><Icon name="chevron-left" size={14} />{name}</a>
		<p class="like">Like {name}</p>
	{/if}
	<h1 class="name">More like this</h1>

	{#if !loading && !failed && items.length}
		<div class="tools">
			{#if films && shows}
				<div class="chips" role="group" aria-label="Show">
					<button class="chip" class:on={!only} onclick={() => (only = null)}>All</button>
					<button class="chip" class:on={only === 'movie'} onclick={() => (only = 'movie')}>
						Films
					</button>
					<button class="chip" class:on={only === 'tv'} onclick={() => (only = 'tv')}>Shows</button>
				</div>
			{/if}
			<span class="count">
				{shown.length}{next !== null ? '+' : ''}
				{shown.length === 1 ? 'title' : 'titles'}
			</span>
		</div>
	{/if}

	{#if loading}
		<Spinner label="Finding more like this" />
	{:else if failed}
		<LoadFailed {failed} onretry={() => load(id)} />
	{:else if !items.length}
		<Empty
			art="search"
			title="Nothing more to show"
			hint="TMDB has no recommendations for this one."
		>
			<a class="btn" href="/t/{id}">Back to the title</a>
		</Empty>
	{:else}
		<Grid>
			{#each shown as item (titleKey(item))}
				<Poster
					menu={menuOf(item)}
					kind={item.kind}
					ref={item}
					name={item.name}
					posterPath={item.poster_path}
					year={item.year && films && shows && item.kind === 'tv'
						? `Show · ${item.year}`
						: item.year}
					status={item.in_library}
				/>
			{/each}
		</Grid>
		<LoadMore more={next !== null} loading={growing} onmore={more} />
	{/if}
</div>

<style>
	.back {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		margin-bottom: 14px;
		color: var(--accent-tint);
		font-size: 0.875rem;
		font-weight: 600;
	}

	.like {
		display: none;
		margin: 0 0 14px;
		color: var(--text-dim);
		font-size: 0.875rem;
	}

	.name {
		margin: 0 0 18px;
		font-size: 2.5rem;
		font-weight: 700;
		line-height: 1.15;
	}

	.tools {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		margin-bottom: 16px;
	}

	.count {
		margin-left: auto;
		color: var(--text-faint);
		font-size: 0.8125rem;
	}

	@media (max-width: 760px) {
		.back,
		.name,
		.count {
			display: none;
		}

		.like {
			display: block;
		}
	}
</style>
