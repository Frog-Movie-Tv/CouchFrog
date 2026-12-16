<script lang="ts">
	import { readWidth } from '#lib/books';
	import Ledge from './Ledge.svelte';

	interface Props {
		/** The cover, already an address. */
		src: string | null;
		name: string;
		/** How long the book is: its spine is as thick as the Bookshelf draws it. */
		pages?: number | null;
		chapters?: number;
	}

	let { src, name, pages = null, chapters = 0 }: Props = $props();

	/** A cover's own shape, read once it loads: a hardback is not a
	 *  paperback, and cutting either to 2:3 is what zoomed the old cover in.
	 *  Held between a slim paperback's and a square picture book's. */
	let ratio = $state(2 / 3);

	function measure(e: Event) {
		const pic = e.currentTarget as HTMLImageElement;
		if (!pic.naturalWidth || !pic.naturalHeight) return;
		ratio = Math.min(1, Math.max(0.55, pic.naturalWidth / pic.naturalHeight));
	}

	/** The Bookshelf's spine, as a share of a cover, so the hero's book reads
	 *  as thick next to its cover as it does on the shelf. */
	const depth = $derived(readWidth(pages, chapters) / 150);
</script>

<!-- A book standing on a ledge, turned a little so its spine shows: the
     cover whole, never cut to a poster's shape, and its back as the Shelves
     page and the Bookshelf draw it. -->
<div class="book" style:--ratio={ratio} style:--depth={depth}>
	<div class="body">
		<span class="spine" style:background-image={src ? `url(${src})` : undefined} aria-hidden="true">
			<span class="t">{name}</span>
		</span>
		<span class="front">
			{#if src}
				<img {src} alt="Cover of {name}" onload={measure} />
			{:else}
				<span class="blank">{name}</span>
			{/if}
		</span>
	</div>
	<Ledge />
</div>

<style>
	.book {
		/* The cover's width; the page sets it, smaller on a phone. */
		--w: 200px;
		--d: calc(var(--w) * var(--depth));
		width: calc(var(--w) + 28px);
		display: grid;
		justify-items: center;
		perspective: 1300px;
	}

	/* Over the ledge: the turn brings the near corner forward onto its edge. */
	.body {
		position: relative;
		z-index: 1;
		width: var(--w);
		height: calc(var(--w) / var(--ratio));
		transform-style: preserve-3d;
		/* Turned so the spine faces out, and stood back by its own depth so
		   the turn does not lift it off the ledge. */
		transform: translateX(calc(var(--d) * 0.35)) rotateY(30deg);
		transform-origin: 50% 100%;
		/* No filter here: a filter flattens the book into one picture. */
		transition: transform 600ms var(--spring);
	}

	.book:hover .body {
		transform: translateX(calc(var(--d) * 0.2)) rotateY(18deg);
	}

	/* ---- the front ---- */
	.front {
		position: absolute;
		inset: 0;
		border-radius: 2px 6px 6px 2px;
		overflow: hidden;
		background: var(--bg-elev-2);
		box-shadow: 0 26px 40px -18px rgb(0 0 0 / 0.8);
		/* Its own face, a hair in front of the spine's edge, so the two
		   never flicker where they meet. */
		transform: translateZ(0.5px);
	}

	.front img,
	.front .blank {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: fill;
	}

	.front .blank {
		display: grid;
		place-items: center;
		padding: 14px;
		text-align: center;
		font-weight: 650;
		color: var(--text-dim);
	}

	/* The hinge where a cover bends, a shadow and a line of light down its
	   left edge; a sheen across the board. */
	.front::after {
		content: '';
		position: absolute;
		inset: 0;
		pointer-events: none;
		border-radius: inherit;
		background:
			linear-gradient(
				90deg,
				rgb(0 0 0 / 0.38),
				rgb(255 255 255 / 0.16) 2.2%,
				rgb(0 0 0 / 0.14) 4.5%,
				transparent 8%
			),
			linear-gradient(115deg, rgb(255 255 255 / 0.1), transparent 42%);
		box-shadow:
			inset 0 1px 0 rgb(255 255 255 / 0.2),
			inset 0 0 0 1px rgb(255 255 255 / 0.06);
	}

	/* ---- the spine: the Shelves page's and the Bookshelf's ---- */
	.spine {
		position: absolute;
		top: 0;
		bottom: 0;
		left: calc(var(--d) * -1);
		width: var(--d);
		border-radius: 3px 0 0 3px;
		background-color: var(--bg-elev-2);
		background-size: cover;
		background-position: center;
		/* Folded back from the cover's left edge. */
		transform-origin: 100% 50%;
		transform: rotateY(-90deg);
		overflow: hidden;
	}

	/* Turned away from the light, so a shade darker than the cover. */
	.spine::before {
		content: '';
		position: absolute;
		inset: 0;
		background:
			linear-gradient(rgb(0 0 0 / 0.22), rgb(0 0 0 / 0.22)),
			linear-gradient(
				180deg,
				transparent 9%,
				rgb(255 255 255 / 0.3) 9% calc(9% + 1px),
				transparent calc(9% + 1px) calc(88% - 1px),
				rgb(255 255 255 / 0.3) calc(88% - 1px) 88%,
				transparent 88%
			),
			linear-gradient(
				90deg,
				rgb(0 0 0 / 0.75),
				rgb(0 0 0 / 0.35) 22%,
				rgb(255 255 255 / 0.08) 45%,
				rgb(0 0 0 / 0.35) 70%,
				rgb(0 0 0 / 0.8)
			);
	}

	.t {
		position: absolute;
		left: 50%;
		top: 13%;
		bottom: 15%;
		translate: -50% 0;
		max-width: calc(100% - 4px);
		overflow: hidden;
		writing-mode: vertical-rl;
		white-space: nowrap;
		text-overflow: ellipsis;
		padding: 5px 1px;
		border-radius: 3px;
		background: rgb(0 0 0 / 0.5);
		color: rgb(255 255 255 / 0.95);
		text-shadow: 0 1px 2px rgb(0 0 0 / 0.9);
		font-size: clamp(0.56rem, calc(var(--d) * 0.32), 0.78rem);
		font-weight: 700;
		letter-spacing: 0.08em;
		line-height: 1;
		text-transform: uppercase;
	}

	/* The ledge a little wider than the book, as on a shelf. */
	.book :global(.ledge) {
		justify-self: stretch;
		margin: 0;
	}

	@media (prefers-reduced-motion: reduce) {
		.body {
			transition: none;
		}

		.book:hover .body {
			transform: translateX(calc(var(--d) * 0.35)) rotateY(30deg);
		}
	}
</style>
