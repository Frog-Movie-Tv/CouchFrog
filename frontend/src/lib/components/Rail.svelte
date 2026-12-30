<script lang="ts">
	import Icon from './Icon.svelte';
	import type { Snippet } from 'svelte';

	interface Props {
		title?: string;
		/** The page behind the row: its title is the link there. */
		href?: string;
		/** As Home draws its rows: a poster's letters, nothing else in sight. */
		poster?: boolean;
		action?: Snippet;
		/** Wider cards, for the 16:9 continue-watching tiles. */
		wide?: boolean;
		/** A fixed card width of its own, for cards that are neither. */
		width?: string;
		children: Snippet;
	}

	let { title, href, poster = false, action, wide = false, width, children }: Props = $props();

	let track: HTMLDivElement | undefined = $state();
	let atStart = $state(true);
	let atEnd = $state(false);
	/** Whether there is anything off-screen to scroll to at all. */
	let overflows = $state(false);

	/** Whether the row is on screen or close to it. */
	let near = false;

	function measure() {
		if (!track || !near) return;
		const max = track.scrollWidth - track.clientWidth;
		overflows = max > 2;
		atStart = track.scrollLeft <= 2;
		atEnd = track.scrollLeft >= max - 2;
	}

	function nudge(direction: -1 | 1) {
		if (!track) return;
		track.scrollBy({ left: direction * track.clientWidth * 0.8, behavior: 'smooth' });
	}

	// Measured as the row comes near the screen, never before. A row far
	// down the page is not laid out at all (`content-visibility` below),
	// and asking it for its width makes the browser lay it out after all:
	// a front page of ten rows was one layout of 83 ms on a laptop, four
	// times that on a phone.
	$effect(() => {
		if (!track) return;
		const seen = new IntersectionObserver(
			(entries) => {
				near = entries.some((entry) => entry.isIntersecting);
				measure();
			},
			{ rootMargin: '300px 0px' }
		);
		seen.observe(track);
		return () => seen.disconnect();
	});
</script>

<!-- Resizing changes whether a row still fits, so the arrows re-decide. -->
<svelte:window onresize={measure} />

<section class="rail" class:wide class:poster class:sized={!!width} style:--card-w={width}>
	{#if title || action}
		<div class="section-head">
			{#if title}
				<h2>
					{#if href}<a {href}>{title}</a>{:else}{title}{/if}
				</h2>
			{/if}
			<div class="tools">
				{#if action}{@render action()}{/if}
				<!-- A row that fits has nothing to scroll to, and two dead arrows
				     beside one card read as something being broken. -->
				{#if overflows}
					<div class="arrows">
						<button
							class="arrow"
							disabled={atStart}
							aria-label="Scroll left"
							onclick={() => nudge(-1)}
						>
							<Icon name="chevron-left" size={17} />
						</button>
						<button
							class="arrow"
							disabled={atEnd}
							aria-label="Scroll right"
							onclick={() => nudge(1)}
						>
							<Icon name="chevron-right" size={17} />
						</button>
					</div>
				{/if}
			</div>
		</div>
	{/if}

	<div class="track" bind:this={track} onscroll={measure}>
		{@render children()}
	</div>
</section>

<style>
	/* As wide as the screen, with the page's gutter as its own padding, so
	   the track below can run to the edge without leaving the row's box:
	   a row that is skipped while off screen also clips to that box. */
	.rail {
		margin: -2px calc(var(--page-pad) * -1) 30px;
		padding: 2px var(--page-pad) 0;
		/* A row far from the screen is not laid out or painted until it
		   comes near; until then it holds the room a row of posters takes,
		   and after that the room it really took. */
		content-visibility: auto;
		contain-intrinsic-block-size: auto calc(var(--poster-min) * 1.5 + 112px);
	}

	.rail.wide {
		contain-intrinsic-block-size: auto 290px;
	}

	/* A row comes up as the page reaches it, tied to the scroll itself, so
	   one already on screen is simply there. Where a browser cannot tie an
	   animation to scrolling, rows stand still. */
	@supports (animation-timeline: view()) {
		@media (prefers-reduced-motion: no-preference) {
			.rail {
				animation: rail-rise linear both;
				animation-timeline: view();
				animation-range: entry 0% entry 45%;
			}
		}
	}

	/* It is solid well before it has finished rising: a row resting at the
	   foot of the screen, half in view, stood there faded, its heading too
	   dim to read. */
	@keyframes rail-rise {
		from {
			opacity: 0;
			translate: 0 18px;
		}
		30% {
			opacity: 1;
		}
	}

	.rail.poster {
		margin-bottom: 0;
	}

	.poster .section-head {
		margin-bottom: 22px;
	}

	/* The arrows are there for whoever reaches for them. */
	.poster .arrow {
		border-color: transparent;
		background: none;
		opacity: 0;
	}

	.poster:hover .arrow,
	.poster .arrow:focus-visible {
		opacity: 0.75;
	}

	.poster .arrow:disabled {
		opacity: 0;
	}

	@media (max-width: 760px) {
		.poster .section-head {
			margin-bottom: 16px;
		}
	}

	/* The heading wraps, never the link beside it. */
	.tools {
		flex: none;
		display: flex;
		align-items: center;
		gap: 10px;
		white-space: nowrap;
	}

	.arrows {
		display: none;
		gap: 6px;
	}

	.arrow {
		display: grid;
		place-items: center;
		width: 30px;
		height: 30px;
		border-radius: 50%;
		border: 1px solid var(--line-strong);
		background: var(--bg-elev-2);
		color: var(--text-dim);
		font-size: 1.1rem;
		line-height: 1;
		cursor: pointer;
		transition:
			color var(--fast) var(--ease),
			opacity var(--fast) var(--ease);
	}

	.arrow:hover:not(:disabled) {
		color: var(--text);
	}

	.arrow:disabled {
		opacity: 0.3;
		cursor: default;
	}

	/* Horizontal scroll with snap. The page gutter is bled back in so cards
	   run to the edge of a phone screen, and scroll-padding keeps the first
	   card clear of that gutter instead of hiding under it. */
	.track {
		display: grid;
		grid-auto-flow: column;
		/* Fixed, never 1fr: a single card in a row would otherwise stretch to
		   the full width of the page and stand seven hundred pixels tall. */
		grid-auto-columns: var(--poster-min);
		justify-content: start;
		gap: var(--gap);
		overflow-x: auto;
		scroll-snap-type: x proximity;
		scroll-padding-inline: var(--page-pad);
		/* A turned book's near corner stands taller than its room (14 px on a
		   cover 330 wide), and a track that scrolls sideways cuts whatever
		   leaves it. The room over the cards is the heading's own margin, so
		   the track never covers a link in it. */
		padding: 14px var(--page-pad);
		margin: -14px calc(var(--page-pad) * -1) 0;
		scrollbar-width: none;
	}

	/* Home's covers grow to fill their line, and so does what a book needs. */
	@media (min-width: 761px) {
		.poster .track {
			padding-top: 20px;
			margin-top: -20px;
		}
	}

	.track::-webkit-scrollbar {
		display: none;
	}

	.track > :global(*) {
		scroll-snap-align: start;
	}

	@media (min-width: 900px) {
		.track {
			grid-auto-columns: clamp(var(--poster-min), var(--poster-min), 190px);
		}

		.arrows {
			display: flex;
		}
	}

	/* Wide cards (continue watching) need more room than a poster. */
	.rail.wide .track {
		grid-auto-columns: min(86vw, 340px);
	}

	@media (min-width: 900px) {
		.rail.wide .track {
			grid-auto-columns: 340px;
		}
	}

	.rail.poster .track {
		padding-bottom: 2px;
	}

	/* On a computer Home's rows show whole cards and stop there: the track ran
	   on through the gutter, so the next card stood cut in half at the page's
	   edge. The rest is a scroll or an arrow away, a card at a time. The few
	   pixels are a focus ring's. */
	@media (min-width: 761px) {
		.rail.poster .track {
			padding-inline: 4px;
			margin-inline: -4px;
			scroll-padding-inline: 4px;
			scroll-snap-type: x mandatory;
		}
	}

	.rail.sized .track {
		grid-auto-columns: var(--card-w);
	}
</style>
