<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { page } from '$app/state';
	import Empty from '#lib/components/Empty.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import WatchOrderView from '#lib/components/WatchOrderView.svelte';
	import { idParam } from '#lib/failure';
	import type { WatchOrder } from '#lib/types';
	import { watchOrderOf } from '#lib/watch-order-load';

	/**
	 * A title's watch order as a page of its own, so it can be shared. Over
	 * the title page the same order opens as a dialog at this address.
	 */
	const id = $derived(idParam(page.params.id));
	let order = $state<WatchOrder | null>(null);
	/** Asked, answered, and still nothing after the last try. */
	let settled = $state(false);

	$effect(() => {
		const titleId = id;
		order = null;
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

	const franchise = $derived(order?.franchise ?? null);
	const here = $derived(franchise?.entries.find((e) => e.current)?.name ?? null);
</script>

<svelte:head>
	<title>{pageTitle(franchise ? `${franchise.name} watch order` : 'Watch order')}</title>
</svelte:head>

<div class="page">
	{#if id}
		<a class="back faint" href="/t/{id}">
			<Icon name="chevron-left" size={15} />
			{here ?? 'Back to the title'}
		</a>
	{/if}

	{#if franchise}
		<WatchOrderView {franchise} modal={false} />
	{:else if !settled}
		<Spinner label="Putting the order together" />
	{:else}
		<Empty art="search" title="No watch order" hint="This one stands on its own.">
			{#if id}<a class="btn" href="/t/{id}">Back to the title</a>{/if}
		</Empty>
	{/if}
</div>

<style>
	.page {
		max-width: 760px;
	}

	.back {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		margin-bottom: 18px;
		font-size: 0.88rem;
		text-decoration: none;
	}

	.back:hover {
		color: var(--text);
	}
</style>
