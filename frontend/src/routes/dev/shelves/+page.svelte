<script lang="ts">
	/*
	 * Your own shelves in each way a shelf can be built, so one can be picked
	 * by eye: the bookcase as it is today, a floating ledge, a recessed niche
	 * and spine-forward. The pick becomes `ShelfRow`'s default `look`.
	 * Temporary: it goes once the look is chosen.
	 */
	import { pageTitle } from '#lib/brand';
	import { api } from '#lib/api';
	import Empty from '#lib/components/Empty.svelte';
	import ShelfRow from '#lib/components/ShelfRow.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { session } from '#lib/session.svelte';
	import type { Shelf } from '#lib/types';

	type Look = 'case' | 'ledge' | 'niche' | 'spines';
	const LOOKS: { id: Look; label: string; about: string }[] = [
		{ id: 'case', label: 'Today', about: 'Posts at the sides, the label on the plank.' },
		{
			id: 'ledge',
			label: 'Floating ledge',
			about: 'No posts. A thin lit ledge, the label above, progress along its edge.'
		},
		{
			id: 'niche',
			label: 'Bookcase niche',
			about: 'Each shelf recessed and lit warm from above, tinted by its covers.'
		},
		{
			id: 'spines',
			label: 'Spine-forward',
			about: 'Mostly spines; the next title face out; a ribbon marks how far you are.'
		}
	];

	let look = $state<Look>('ledge');
	let shelves = $state<Shelf[]>([]);
	let loading = $state(true);

	$effect(() => {
		if (!session.authenticated) return;
		void api
			.shelves()
			.then((r) => (shelves = r.shelves))
			.catch(() => {})
			.finally(() => (loading = false));
	});

	const about = $derived(LOOKS.find((l) => l.id === look)?.about ?? '');
</script>

<svelte:head><title>{pageTitle('Shelves, compared')}</title></svelte:head>

<div class="page">
	<h1 class="title">Shelves, compared</h1>
	<div class="segmented" role="tablist" aria-label="Look">
		{#each LOOKS as l (l.id)}
			<button
				role="tab"
				aria-selected={look === l.id}
				class:on={look === l.id}
				onclick={() => (look = l.id)}>{l.label}</button
			>
		{/each}
	</div>
	<p class="faint about">{about}</p>

	{#if loading}
		<Spinner label="Loading shelves" />
	{:else if !shelves.length}
		<Empty art="none" title="No shelves yet" hint="Make one on Shelves to compare them here." />
	{:else}
		<ol class="case" class:bookcase={look === 'case' || look === 'spines'} data-look={look}>
			{#each shelves as shelf, i (shelf.id)}
				<li><ShelfRow {shelf} index={i} {look} /></li>
			{/each}
		</ol>
	{/if}
</div>

<style>
	.title {
		font-size: clamp(2rem, 4vw, 3rem);
		letter-spacing: -0.04em;
		margin-bottom: 16px;
	}

	.about {
		margin: 12px 0 26px;
	}

	.case {
		--case-pad: 26px;
		list-style: none;
		margin: 0;
		padding: 0 var(--case-pad);
	}

	.case > li {
		position: relative;
		min-width: 0;
	}

	/* A ledge and a niche stand on their own, with room between them. */
	.case[data-look='ledge'] > li + li,
	.case[data-look='niche'] > li + li {
		margin-top: 26px;
	}

	@media (max-width: 720px) {
		.case {
			--case-pad: 12px;
		}
	}
</style>
