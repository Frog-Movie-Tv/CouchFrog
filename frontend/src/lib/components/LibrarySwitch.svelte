<script lang="ts">
	import { bookshelf } from '#lib/bookshelf.svelte';

	/*
	 * The Library's heading with its three halves beside it: what is
	 * watched, what is read, and the shelves. One place in the menu, switched
	 * here, on the Library, the Bookshelf and the Shelves page alike. Read
	 * shows once there is something to read (`bookshelf.shown`), or when it
	 * is the page open.
	 */
	let {
		at,
		onahead
	}: {
		at: 'watch' | 'read' | 'shelves';
		/** Pointing at another half: a page may read it ahead. */
		onahead?: () => void;
	} = $props();

	const halves = $derived(
		[
			{ key: 'watch', href: '/library', label: 'Watch' },
			{ key: 'read', href: '/bookshelf', label: 'Read' },
			{ key: 'shelves', href: '/shelves', label: 'Collections' }
		].filter((h) => h.key !== 'read' || at === 'read' || bookshelf.shown)
	);
</script>

<div class="library-switch">
	<h1>Library</h1>
	<nav class="segmented" aria-label="Library, Bookshelf or Collections">
		{#each halves as h (h.key)}
			<a
				href={h.href}
				class:on={h.key === at}
				aria-current={h.key === at ? 'page' : undefined}
				onpointerenter={h.key === at ? undefined : onahead}
				onfocus={h.key === at ? undefined : onahead}
				ontouchstart={h.key === at ? undefined : onahead}>{h.label}</a
			>
		{/each}
	</nav>
</div>

<style>
	.library-switch {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 10px 22px;
		min-width: 0;
	}

	h1 {
		margin: 0;
		font-size: 2.5rem;
		line-height: 1.2;
	}

	.segmented a {
		text-decoration: none;
	}

	/* A phone: the heading and its switch share the line, the switch as low
	   as on a computer so both fit beside each other. */
	@media (max-width: 760px) {
		.library-switch {
			flex: 1;
			flex-wrap: nowrap;
			justify-content: space-between;
			gap: 8px 12px;
		}

		/* Too narrow for all three words: the switch scrolls, the page does not. */
		.segmented {
			flex: 0 1 auto;
			min-width: 0;
		}

		.segmented a {
			min-height: 34px;
		}

		/* One size on all three pages, so the switch never drops a line. */
		h1 {
			font-size: 1.875rem;
			white-space: nowrap;
		}
	}

	/* The narrowest phones: the switch's words move closer. */
	@media (max-width: 380px) {
		.segmented a {
			padding-inline: 8px;
		}
	}

	/* The smallest phones still sold: the heading gives a little too. */
	@media (max-width: 340px) {
		.library-switch {
			column-gap: 8px;
		}

		h1 {
			font-size: 1.5rem;
		}

		.segmented a {
			padding-inline: 6px;
		}
	}
</style>
