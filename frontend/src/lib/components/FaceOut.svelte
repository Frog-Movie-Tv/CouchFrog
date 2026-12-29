<script lang="ts">
	import type { MenuSource } from '#lib/menu.svelte';
	import { isReading, STATUS_ICON, type Kind } from '#lib/types';
	import Icon from './Icon.svelte';
	import Poster from './Poster.svelte';

	interface Props {
		/** Frog's id for the title. */
		id: number;
		kind: Kind;
		name: string;
		posterPath: string | null;
		/** The one to watch next on its shelf: ringed, with a tag. */
		next?: boolean;
		/** Seen already: dimmed, with a tick in its corner. */
		seen?: boolean;
		/** What a right-click, or a hold, offers. */
		menu?: MenuSource;
		/** Part of a shelf's zoom: it flies to its place on the other page. */
		named?: boolean;
		/** One of the first on the page: its picture is asked for at once. */
		first?: boolean;
		/** The picture alone: its words stand under the ledge. */
		plain?: boolean;
	}

	let {
		id,
		kind,
		name,
		posterPath,
		next = false,
		seen = false,
		menu,
		named = false,
		first = false,
		plain = false
	}: Props = $props();
</script>

<!-- A title standing face out on a ledge, on the Shelves page and on a
     shelf's own: its cover with its name on the foot, a link to the title;
     something read stands there as the book it is.
     The cover is `Poster`; whoever lays the ledge out gives this its width,
     and may set the name's size with `--face-name`. -->
<div
	class="face"
	class:next
	class:seen
	class:read={isReading(kind)}
	style:view-transition-name={named ? `book-${id}` : undefined}
>
	<Poster
		cover={!plain}
		book={isReading(kind)}
		bare
		morph
		{menu}
		{kind}
		ref={{ id }}
		{name}
		{posterPath}
		{first}
	/>
	{#if next}
		<span class="tag status-tag">Next</span>
	{/if}
	{#if seen}
		<span class="tick" data-status="completed" title={isReading(kind) ? 'Read' : 'Seen'}>
			<Icon name={STATUS_ICON.completed} filled size={24} />
		</span>
	{/if}
</div>

<style>
	.face {
		position: relative;
		min-width: 0;
	}

	/* A cover on a ledge is a smaller thing than a card in a grid, and so
	   is the name on it. */
	.face :global(.art) {
		border-radius: 8px;
	}

	.face :global(.foot) {
		padding: 28px 7px 8px;
	}

	.face :global(.on-cover) {
		font-size: var(--face-name, 0.875rem);
	}

	/* The ring is the cover's own edge, in the accent. An outline, since
	   the cover's own shadow changes as it lifts. */
	.next :global(.art) {
		outline: 2px solid var(--accent);
		outline-offset: 0;
	}

	/* A book is ringed a little way off, clear of its pages. */
	.next.read :global(.shelved) {
		border-radius: 6px;
		outline: 2px solid var(--accent);
		outline-offset: 5px;
	}

	.seen :global(:is(.art, .shelved)) {
		opacity: 0.45;
		transition:
			opacity 260ms var(--ease),
			transform 260ms var(--ease),
			box-shadow 260ms var(--ease);
	}

	/* Pointed at, it is a cover to open like any other. */
	.seen:hover :global(:is(.art, .shelved)),
	.seen:focus-within :global(:is(.art, .shelved)) {
		opacity: 1;
	}

	.tag,
	.tick {
		position: absolute;
		z-index: 2;
		pointer-events: none;
	}

	/* The label's shape is `.status-tag`; its fill is a filled button's. */
	.tag {
		--status: color-mix(in srgb, var(--accent), #000 var(--accent-deepen, 0%));
		--status-ink: var(--accent-ink);
		top: 8px;
		left: 8px;
		padding: 4px 8px;
		border-radius: 8px;
		font-size: 0.625rem;
		font-weight: 600;
		line-height: 1.2;
		letter-spacing: 0.07em;
		text-transform: uppercase;
	}

	/* The status's own mark in its own colour, on a disc of the page so it
	   reads on any cover. */
	.tick {
		top: 8px;
		right: 8px;
		display: grid;
		place-items: center;
		border-radius: 50%;
		background: var(--bg);
		box-shadow: var(--shadow-1);
	}

	@media (prefers-reduced-motion: reduce) {
		.seen :global(:is(.art, .shelved)) {
			transition: none;
		}
	}
</style>
