<script lang="ts" generics="T extends SharedItem">
	import { img } from '#lib/api';
	import { readWidth, rowsOf, spineHeight } from '#lib/books';
	import { year } from '#lib/format';
	import { contextMenu, type MenuSource } from '#lib/menu.svelte';
	import { titleHref } from '#lib/titles';
	import type { SharedItem } from '#lib/types';
	import { statusLabel } from '#lib/types';
	import Ledge from './Ledge.svelte';

	interface Props {
		items: T[];
		/** A cover's width when it comes forward, in pixels. */
		size: number;
		menuFor: (item: T) => MenuSource | undefined;
	}

	let { items, size, menuFor }: Props = $props();

	/** Between spines, and the room the closing bookend takes. */
	const GAP = 4;
	const END = 34;

	let room = $state(0);
	const width = (item: T) => readWidth(item.pages, item.total_episodes);
	const rows = $derived(room ? rowsOf(items, width, Math.max(room - END, 60), GAP) : []);

	/** Near either end of a shelf a cover opens inwards, so it stays inside the case. */
	function edge(i: number, n: number, cover: number, row: T[]) {
		let before = 0;
		for (let k = 0; k < i; k++) before += width(row[k]) + GAP;
		const centre = before + width(row[i]) / 2;
		if (centre < cover / 2) return 'start';
		let after = 0;
		for (let k = i + 1; k < n; k++) after += width(row[k]) + GAP;
		if (after + width(row[i]) / 2 < cover / 2) return 'end';
		return 'mid';
	}
</script>

<div class="spines" bind:clientWidth={room} style:--cw="{size}px">
	{#each rows as row, r (r)}
		<div class="row" style:--r={r}>
			<div class="stand">
				{#each row as item, i (item.id)}
					{@const href = titleHref(item)}
					{@const art = item.poster_path ? img(item.poster_path, 'w185') : null}
					<a
						class="spine"
						href={href ?? undefined}
						aria-label={item.name}
						data-edge={edge(i, row.length, size, row)}
						style:--sw="{width(item)}px"
						style:--sh={spineHeight(item.kind)}
						style:--k={i}
						style:background-image={art ? `url(${art})` : undefined}
						use:contextMenu={menuFor(item)}
					>
						<span class="t" aria-hidden="true">{item.name}</span>
						<span class="cover" aria-hidden="true">
							{#if art}
								<img src={art} alt="" loading="lazy" draggable="false" />
							{:else}
								<span class="blank">{item.name}</span>
							{/if}
							<span class="tag">
								<strong>{item.name}</strong>
								<span
									>{year(item.release_date)}{#if item.entry?.status}{year(item.release_date)
											? ' · '
											: ''}<em data-status={item.entry.status}
											>{statusLabel(item.entry.status, item.kind)}</em
										>{/if}</span
								>
							</span>
						</span>
					</a>
				{/each}
				{#if r === rows.length - 1}
					<span class="bookend" aria-hidden="true"></span>
				{/if}
			</div>
			<Ledge />
		</div>
	{/each}
</div>

<style>
	.spines {
		display: grid;
		min-width: 0;
	}

	.row + .row {
		margin-top: 18px;
	}

	.row {
		animation: fill 520ms var(--spring) calc(min(var(--r), 8) * 70ms) backwards;
	}

	@keyframes fill {
		from {
			opacity: 0;
			transform: translateY(14px);
		}
	}

	.stand {
		position: relative;
		display: flex;
		align-items: flex-end;
		gap: 4px;
		min-height: calc(var(--cw) * 1.5);
		/* Room above the tallest spine for a cover's label. */
		padding-top: 58px;
	}

	/* ---- a book by its spine ---- */
	.spine {
		position: relative;
		flex: none;
		width: var(--sw);
		height: calc(var(--cw) * 1.5 * var(--sh));
		border-radius: 3px 3px 2px 2px;
		background-color: var(--bg-elev-2);
		background-size: cover;
		background-position: center;
		color: inherit;
		text-decoration: none;
		outline: none;
		transform-origin: 50% 100%;
		transition:
			transform 400ms var(--spring),
			filter 300ms;
	}

	/* The rounded back of a book: dark at the edges, a sheen down the middle,
	   and two bands across it. As on the Shelves page. */
	.spine::before {
		content: '';
		position: absolute;
		inset: 0;
		border-radius: inherit;
		background:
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
		overflow: hidden;
		writing-mode: vertical-rl;
		white-space: nowrap;
		text-overflow: ellipsis;
		color: rgb(255 255 255 / 0.92);
		text-shadow: 0 1px 2px rgb(0 0 0 / 0.9);
		font-size: 0.64rem;
		font-weight: 700;
		letter-spacing: 0.06em;
		line-height: 1;
		text-transform: uppercase;
	}

	.stand:hover .spine {
		filter: brightness(0.8);
	}

	/* ---- the cover, swung round to face you ---- */
	.cover {
		position: absolute;
		z-index: 4;
		bottom: 0;
		left: 50%;
		width: var(--cw);
		aspect-ratio: 2 / 3;
		translate: -50% 0;
		border-radius: 8px;
		background: var(--bg-elev-2);
		box-shadow:
			inset 0 1px 0 var(--shine),
			0 30px 50px -18px rgb(0 0 0 / 0.95),
			0 0 0 1px color-mix(in srgb, var(--text) 14%, transparent);
		transform-origin: 50% 100%;
		transform: perspective(800px) rotateY(-80deg) scale(0.62);
		opacity: 0;
		pointer-events: none;
		transition:
			transform 380ms var(--spring),
			opacity 140ms var(--ease);
	}

	.spine[data-edge='start'] .cover {
		left: 0;
		translate: 0 0;
		transform-origin: 0 100%;
	}

	.spine[data-edge='end'] .cover {
		left: auto;
		right: 0;
		translate: 0 0;
		transform-origin: 100% 100%;
		transform: perspective(800px) rotateY(80deg) scale(0.62);
	}

	.cover img,
	.cover .blank {
		display: block;
		width: 100%;
		height: 100%;
		border-radius: inherit;
		object-fit: cover;
		user-select: none;
	}

	.cover .blank {
		display: grid;
		place-items: center;
		padding: 10px;
		text-align: center;
		font-size: 0.8rem;
		color: var(--text-dim);
	}

	/* Its name above it, as a label held up. */
	.tag {
		position: absolute;
		left: 50%;
		bottom: calc(100% + 8px);
		translate: -50% 0;
		display: grid;
		justify-items: center;
		gap: 1px;
		width: max-content;
		max-width: calc(var(--cw) * 1.8);
		padding: 6px 12px;
		border: 1px solid var(--line);
		border-radius: 14px;
		background: var(--bg-float);
		box-shadow: var(--shadow-1);
		font-size: 0.72rem;
		color: var(--text-faint);
		text-align: center;
		white-space: nowrap;
	}

	.tag strong {
		max-width: 100%;
		overflow: hidden;
		text-overflow: ellipsis;
		color: var(--text);
		font-size: 0.8rem;
		font-weight: 650;
	}

	.tag em {
		font-style: normal;
	}

	.spine:hover,
	.spine:focus-visible {
		z-index: 5;
		filter: none;
		transform: translateY(-6px);
	}

	.spine:hover .cover,
	.spine:focus-visible .cover {
		opacity: 1;
		transform: translateY(-14px);
		transition-delay: 40ms;
	}

	.spine:focus-visible .cover {
		box-shadow:
			0 30px 50px -18px rgb(0 0 0 / 0.95),
			0 0 0 2px var(--accent);
	}

	/* ---- the bookend that closes the last shelf ---- */
	.bookend {
		/* The shelf's own colour, else the planks' own: an accent here read
		   as a stray bar after the last book. */
		flex: none;
		width: 16px;
		height: calc(var(--cw) * 1.05);
		margin-left: 14px;
		border-radius: 8px 8px 2px 2px;
		background: linear-gradient(
			90deg,
			color-mix(in srgb, var(--glow, color-mix(in srgb, var(--text) 34%, var(--bg))) 55%, #000),
			color-mix(in srgb, var(--glow, color-mix(in srgb, var(--text) 34%, var(--bg))) 85%, #fff) 45%,
			var(--glow, color-mix(in srgb, var(--text) 34%, var(--bg)))
		);
		box-shadow:
			inset 0 1px 0 rgb(255 255 255 / 0.35),
			0 10px 20px -8px rgb(0 0 0 / 0.8);
	}

	@media (prefers-reduced-motion: reduce) {
		.row {
			animation: none;
		}

		.cover,
		.spine[data-edge='end'] .cover {
			transform: none;
			transition: opacity 120ms;
		}

		.spine:hover,
		.spine:focus-visible,
		.spine:hover .cover,
		.spine:focus-visible .cover {
			transform: none;
		}
	}
</style>
