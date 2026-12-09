<script lang="ts">
	/** Privacy and Terms: one readable column, with the day it last changed. */
	import type { Snippet } from 'svelte';
	import { pageTitle } from '#lib/brand';

	interface Props {
		title: string;
		updated: string;
		children: Snippet;
	}

	let { title, updated, children }: Props = $props();
</script>

<svelte:head>
	<title>{pageTitle(title)}</title>
</svelte:head>

<article class="page legal">
	<h1>{title}</h1>
	<p class="muted updated">Last changed {updated}</p>
	{@render children()}
</article>

<style>
	.legal {
		max-width: 720px;
		margin-inline: auto;
		line-height: 1.6;
	}

	h1 {
		margin: 8px 0 4px;
	}

	.updated {
		margin: 0 0 24px;
		font-size: 0.85rem;
	}

	.legal :global(h2) {
		margin: 28px 0 8px;
		font-size: 1.1rem;
	}

	.legal :global(p),
	.legal :global(ul) {
		margin: 0 0 12px;
	}

	.legal :global(li) {
		margin-bottom: 4px;
	}

	.legal :global(a) {
		text-decoration: underline;
	}
</style>
