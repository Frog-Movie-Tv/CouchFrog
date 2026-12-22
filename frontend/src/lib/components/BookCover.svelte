<!--
	A book's cover as the book itself: the cover on the front, its pages along
	the side, a shadow under it. It turns in when the page opens and towards
	the reader under the pointer. How thick it is follows its pages.

	As a `card` it is the same book in a list of many: thinner, standing still
	until the pointer comes, its picture asked for only near the screen. Every
	card is one size, whatever its cover's shape, so a row reads as a set.
-->
<script lang="ts">
	interface Props {
		src: string | null;
		srcset?: string;
		name: string;
		author?: string | null;
		pages?: number | null;
		/** How wide it is drawn, for choosing between `srcset`'s pictures. */
		sizes?: string;
		/** One of many in a list: small, still, and no words of its own. */
		card?: boolean;
		/** A card in a list's first row: its picture is asked for at once. */
		first?: boolean;
	}

	let {
		src,
		srcset,
		name,
		author = null,
		pages = null,
		sizes = '240px',
		card = false,
		first = false
	}: Props = $props();

	/** A paperback of 100 pages is a thin book, one of 1,000 a brick. A card
	 *  is a third as wide as the page's book, and as much thinner. */
	const thick = $derived(
		card
			? pages
				? Math.min(13, Math.max(4, Math.round(pages / 12)))
				: 13
			: Math.round(Math.min(46, Math.max(14, 10 + (pages ?? 320) / 18)))
	);

	let failed = $state(false);
	let loaded = $state(false);

	/** Asked for by its one address after a first failure: a browser can
	 *  call a picture failed while still choosing between `srcset`'s sizes
	 *  (Safari did, for lazy pictures), before it asked for any. */
	let single = $state(false);

	function missed() {
		if (srcset && !single) single = true;
		else failed = true;
	}

	/** A cover's own shape, read once it loads: a hardback is not a
	 *  paperback, and cutting either to 2:3 zoomed the cover in. Held
	 *  between a slim paperback's and a square picture book's. */
	let ratio = $state(2 / 3);

	function shape(pic: HTMLImageElement) {
		if (!pic.naturalWidth || !pic.naturalHeight) return;
		loaded = true;
		const own = pic.naturalWidth / pic.naturalHeight;
		if (card) odd = own < 0.56 || own > 0.82;
		else ratio = Math.min(1, Math.max(0.55, own));
	}

	/** A card's cover far from 2:3 (a square picture book, a landscape strip
	 *  collection) is shown whole on a blurred copy of itself: cut to size it
	 *  lost its title. Nearer ones lose a sliver nobody misses. */
	let odd = $state(false);

	/** A cover the browser already has is there before its `load` is heard. */
	function known(pic: HTMLImageElement) {
		if (pic.complete) shape(pic);
	}
</script>

<div class="book" class:listed={card} style:--thick="{thick}px" style:--ratio={ratio}>
	<span class="floor" aria-hidden="true"></span>
	<!-- The pages first and the cover last: drawn in that order the cover is
	     on top even where a browser flattens the book instead of turning it.
	     A back cover, never in sight at these angles, was drawn over the
	     front there and left a blank slab. -->
	<div class="turn">
		<span class="pages" aria-hidden="true"></span>
		<div class="front">
			{#if src && !failed}
				{#if card && !loaded}
					<!-- A slow cover leaves the card saying which book it is. -->
					<div class="plain waiting" aria-hidden="true">
						<span class="plain-name">{name}</span>
					</div>
				{/if}
				{#if odd}<img class="behind" {src} alt="" aria-hidden="true" />{/if}
				<img
					class:odd
					{src}
					srcset={single ? undefined : srcset}
					sizes={srcset && !single ? sizes : undefined}
					alt={card ? '' : `Cover of ${name}`}
					loading={card && !first ? 'lazy' : 'eager'}
					fetchpriority={card && !first ? undefined : 'high'}
					decoding={card ? 'async' : undefined}
					use:known
					onload={(e) => shape(e.currentTarget as HTMLImageElement)}
					onerror={missed}
				/>
			{:else}
				<!-- No cover: a plain cloth one with the name set on it. -->
				<div class="plain">
					<span class="plain-name">{name}</span>
					{#if author}<span class="plain-author">{author}</span>{/if}
				</div>
			{/if}
			<span class="hinge" aria-hidden="true"></span>
			<span class="sheen" aria-hidden="true"></span>
		</div>
	</div>
</div>

<style>
	.book {
		position: relative;
		width: 100%;
		aspect-ratio: var(--ratio);
		perspective: 1600px;
		perspective-origin: 30% 50%;
	}

	.turn {
		position: absolute;
		inset: 0;
		transform-style: preserve-3d;
		transform: rotateY(-24deg) rotateX(3deg);
		transition: transform 700ms cubic-bezier(0.2, 0.8, 0.2, 1);
		animation: turn-in 800ms cubic-bezier(0.16, 0.9, 0.22, 1) backwards;
	}

	.book:hover .turn {
		transform: rotateY(-8deg) rotateX(1deg) translateZ(18px);
	}

	/* It turns in from a little further round; it is never faded out, so
	   the cover is on screen from the first frame. */
	@keyframes turn-in {
		from {
			transform: rotateY(-52deg) rotateX(5deg) translateX(-18px);
		}
	}

	.front {
		position: absolute;
		inset: 0;
		border-radius: 2px 6px 6px 2px;
		overflow: hidden;
		transform: translateZ(calc(var(--thick) / 2));
		background: var(--bg-elev-2);
		box-shadow:
			inset 0 0 0 1px rgb(255 255 255 / 0.06),
			0 1px 1px rgb(0 0 0 / 0.2);
	}

	.front img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	/* Where the cover bends at the spine: a crease of shadow, then a line of
	   light, as on a real paperback. */
	.hinge {
		position: absolute;
		inset: 0 auto 0 0;
		width: 7%;
		background: linear-gradient(
			to right,
			rgb(0 0 0 / 0.38),
			rgb(255 255 255 / 0.16) 38%,
			rgb(0 0 0 / 0.12) 62%,
			transparent
		);
		pointer-events: none;
	}

	/* Light that crosses the cover once as the book turns in, and again
	   whenever the pointer comes to it. */
	.sheen {
		position: absolute;
		inset: -10% -60%;
		background: linear-gradient(
			105deg,
			transparent 40%,
			rgb(255 255 255 / 0.22) 48%,
			rgb(255 255 255 / 0.05) 54%,
			transparent 60%
		);
		transform: translateX(-70%);
		animation: sweep 1400ms ease-out 500ms backwards;
		pointer-events: none;
	}

	.book:hover .sheen {
		animation: sweep 1100ms ease-out;
	}

	@keyframes sweep {
		from {
			transform: translateX(-70%);
		}
		to {
			transform: translateX(70%);
		}
	}

	/* The block of pages along the open side, turned to face sideways. */
	.pages {
		position: absolute;
		top: 1.2%;
		bottom: 1.2%;
		left: calc(100% - var(--thick) / 2 - 3px);
		width: var(--thick);
		transform: rotateY(90deg);
		background:
			linear-gradient(
				to right,
				rgb(0 0 0 / 0.28),
				transparent 18%,
				transparent 82%,
				rgb(0 0 0 / 0.2)
			),
			repeating-linear-gradient(to right, #f3ecdc 0 1px, #ddd3bd 1px 2px);
	}

	/* Its shadow on the surface it stands on, nearer as it turns to you. */
	.floor {
		position: absolute;
		left: 6%;
		right: -2%;
		bottom: -7%;
		height: 9%;
		border-radius: 50%;
		background: radial-gradient(closest-side, rgb(0 0 0 / 0.55), transparent);
		filter: blur(6px);
		transition:
			transform 700ms cubic-bezier(0.2, 0.8, 0.2, 1),
			opacity 700ms;
		animation: floor-in 800ms ease-out backwards;
	}

	.book:hover .floor {
		transform: scaleX(0.92) translateY(4px);
		opacity: 0.8;
	}

	@keyframes floor-in {
		from {
			opacity: 0;
			transform: scaleX(0.4);
		}
	}

	.plain {
		display: flex;
		flex-direction: column;
		justify-content: space-between;
		height: 100%;
		padding: 14% 12% 12% 16%;
		background:
			radial-gradient(120% 80% at 20% 0, rgb(255 255 255 / 0.12), transparent 60%),
			color-mix(in oklab, var(--poster-accent, #5b4a8b) 70%, #1a1a1a);
		color: #f6f1e6;
		font-family: var(--font-display);
	}

	.plain-name {
		font-size: 1.35rem;
		font-weight: 600;
		line-height: 1.15;
		overflow-wrap: anywhere;
	}

	.plain-author {
		font-size: 0.85rem;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		opacity: 0.8;
	}

	/* A turned edge is a staircase in Firefox and its kin unless the face
	   carries an outline, which is what gets it smoothed. */
	.front,
	.pages {
		outline: 1px solid transparent;
		backface-visibility: hidden;
	}

	/* --- As a card in a list ------------------------------------------- */

	.front img.odd {
		object-fit: contain;
	}

	.front .behind {
		position: absolute;
		inset: -8%;
		width: 116%;
		height: 116%;
		filter: blur(10px) brightness(0.75);
	}

	.listed {
		perspective: 1100px;
	}

	/* Many stand side by side, so none turns in or shines on arriving; the
	   one under the pointer, or held by the keyboard, turns to the reader. */
	.listed .turn {
		transform: rotateY(-21deg) rotateX(2deg);
		transition-duration: 420ms;
		animation: none;
	}

	.listed .sheen,
	.listed .floor {
		animation: none;
	}

	.listed .floor {
		bottom: -5%;
		height: 7%;
		filter: blur(4px);
		transition-duration: 420ms;
	}

	.listed:hover .turn,
	:global(a:is(:hover, :focus-visible)) .listed .turn {
		transform: rotateY(-7deg) rotateX(1deg) translateZ(6px);
	}

	.listed:hover .sheen,
	:global(a:is(:hover, :focus-visible)) .listed .sheen {
		animation: sweep 900ms ease-out;
	}

	.listed .plain {
		padding: 14% 10% 12% 15%;
	}

	.listed .plain-name {
		font-size: 0.86rem;
		line-height: 1.2;
		display: -webkit-box;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 5;
		line-clamp: 5;
		overflow: hidden;
	}

	.listed .plain-author {
		font-size: 0.6rem;
		display: -webkit-box;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		overflow: hidden;
	}

	/* Under the cover, and only once it has kept you waiting. */
	.plain.waiting {
		position: absolute;
		inset: 0;
		opacity: 0;
		animation: cover-waits 260ms ease-out 500ms forwards;
	}

	.listed img {
		position: relative;
	}

	@keyframes cover-waits {
		to {
			opacity: 1;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.turn,
		.sheen,
		.floor,
		.book:hover .sheen {
			animation: none;
		}

		.turn,
		.floor {
			transition: none;
		}

		.book:hover .turn {
			transform: rotateY(-24deg) rotateX(3deg);
		}

		.listed:hover .turn,
		:global(a:is(:hover, :focus-visible)) .listed .turn {
			transform: rotateY(-21deg) rotateX(2deg);
		}

		.listed:hover .sheen,
		:global(a:is(:hover, :focus-visible)) .listed .sheen,
		.plain.waiting {
			animation: none;
		}

		.plain.waiting {
			opacity: 1;
		}
	}
</style>
