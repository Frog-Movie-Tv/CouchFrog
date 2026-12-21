<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { page } from '$app/state';
	import Empty from '#lib/components/Empty.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import WatchOrderView from '#lib/components/WatchOrderView.svelte';
	import { idParam } from '#lib/failure';
	import { api } from '#lib/api';
	import type { Adaptations, WatchOrder } from '#lib/types';
	import { forgetWatchOrder, watchOrderOf } from '#lib/watch-order-load';

	/**
	 * A title's watch order as a page of its own, so it can be shared. Over
	 * the title page the same order opens as a dialog at this address.
	 */
	const id = $derived(idParam(page.params.id));
	let order = $state<WatchOrder | null>(null);
	/** Asked, answered, and still nothing after the last try. */
	let settled = $state(false);

	/** Read again after a row was marked seen or added. */
	let again = $state(0);
	let drawn: number | null = null;

	$effect(() => {
		const titleId = id;
		// A reread keeps what is drawn until the answer comes.
		void again;
		if (drawn !== titleId) order = null;
		drawn = titleId;
		settled = false;
		if (!titleId) {
			settled = true;
			return;
		}
		return watchOrderOf(titleId, (answer) => {
			order = answer;
			settled = !answer.pending;
		});
	});

	/* The book it was made from and the story's other films, as the title's
	   own page pairs them. A nicety: the order stands without it. */
	let pairs = $state<Adaptations | null>(null);
	$effect(() => {
		const titleId = id;
		pairs = null;
		if (!titleId) return;
		void api
			.adaptations(titleId)
			.then((a) => {
				if (id === titleId) pairs = a;
			})
			.catch(() => {});
	});

	const franchise = $derived(order?.franchise ?? null);
	const here = $derived(franchise?.entries.find((e) => e.current)?.name ?? null);
</script>

<svelte:head>
	<title>{pageTitle(franchise ? `${franchise.name} watch order` : 'Watch order')}</title>
</svelte:head>

<div class="page">
	<PhoneHead
		title={franchise ? `${franchise.name}, in order` : 'Watch order'}
		back={id ? `/t/${id}` : '/'}
	/>
	{#if id}
		<a class="back" href="/t/{id}">
			<Icon name="chevron-left" size={15} />
			{here ?? 'Back to the title'}
		</a>
	{/if}

	{#if franchise}
		<WatchOrderView
			{franchise}
			related={order?.related ?? []}
			basedOn={pairs?.based_on ?? []}
			alsoMade={pairs?.also ?? []}
			modal={false}
			onchange={() => {
				if (id) forgetWatchOrder(id);
				again++;
			}}
		/>
	{:else if !settled}
		<Spinner label="Putting the order together" />
	{:else}
		<Empty art="search" title="No watch order" hint="This one stands on its own.">
			{#if id}<a class="btn" href="/t/{id}">Back to the title</a>{/if}
		</Empty>
	{/if}
</div>

<style>
	.back {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		margin-bottom: 14px;
		font-size: 0.875rem;
		font-weight: 600;
		color: var(--accent-tint);
		text-decoration: none;
	}

	.back:hover {
		text-decoration: underline;
		text-underline-offset: 3px;
	}

	/* A phone's way back is its header. */
	@media (max-width: 760px) {
		.back {
			display: none;
		}
	}
</style>
