<script module lang="ts">
	/** A little past, then back: a poster lands in its new place. */
	function settle(t: number) {
		const s = 1.15;
		return 1 + (s + 1) * (t - 1) ** 3 + s * (t - 1) ** 2;
	}
</script>

<script lang="ts" generics="T extends SharedItem">
	import { flip } from 'svelte/animate';
	import { plural, runtime, year } from '#lib/format';
	import type { MenuSource } from '#lib/menu.svelte';
	import type { Length, SharedItem } from '#lib/types';
	import { statusLabel } from '#lib/types';
	import Icon from './Icon.svelte';
	import Poster from './Poster.svelte';

	interface Props {
		items: T[];
		lengths: Record<string, Length>;
		/** A watchlist says what is left of each title. */
		watchlist?: boolean;
		/** A smart shelf's edge has a light running along it. */
		sheen?: boolean;
		/** Poster width in pixels. */
		size: number;
		/** Opened from the bookcase: the first titles carry its books' names. */
		named?: boolean;
		menuFor: (item: T) => MenuSource | undefined;
	}

	let {
		items,
		lengths,
		watchlist = false,
		sheen = false,
		size,
		named = false,
		menuFor
	}: Props = $props();

	/** Between posters, half on each side of a cell, so the shelf runs on under them. */
	const GAP = 22;
	let width = $state(0);
	const per = $derived(Math.max(2, Math.floor(width / (size + GAP))));
	/** With three or fewer to a row the space left over is most of a poster,
	 *  so a narrow shelf (a phone's) widens them a little to fill it. */
	const wide = $derived(per <= 3 ? Math.max(size, Math.min(size * 1.25, width / per - GAP)) : size);
	/** A bookend closes the last shelf when there is room for one. */
	const bookend = $derived(items.length % per !== 0);

	const length = (item: T) => lengths[String(item.id)];
	/** Today as TMDB writes a day, to tell what is not out yet. */
	const today = new Date().toISOString().slice(0, 10);
</script>

<div class="rows" bind:clientWidth={width} style:--size="{Math.floor(wide)}px" style:--per={per}>
	{#if width}
		{#each items as item, i (item.id)}
			{@const l = length(item)}
			{@const done = watchlist && l?.watched}
			<div
				class="cell"
				class:first={i % per === 0}
				class:last={i % per === per - 1 || (i === items.length - 1 && !bookend)}
				animate:flip={{ duration: 560, easing: settle }}
				style:--k={i}
			>
				<div
					class="book"
					class:done
					style:view-transition-name={named && i < 48 ? `book-${item.id}` : undefined}
				>
					<Poster
						bare
						morph
						menu={menuFor(item)}
						kind={item.kind}
						ref={item}
						name={item.name}
						posterPath={item.poster_path}
						rating={item.entry?.rating ?? null}
						watched={item.watched_episodes}
						total={item.total_episodes}
					/>
					{#if done}
						<span class="seen" title="Watched"><Icon name="check" size={15} /></span>
					{:else if watchlist && l?.left}
						<span class="chip">{runtime(l.left)}</span>
					{/if}
				</div>
				<div class="ledge" class:sheen>
					<div class="top"></div>
					<div class="front">
						<div class="card">
							<strong title={item.name}>{item.name}</strong>
							<span>
								{year(item.release_date)}{#if watchlist}{#if done}
										<em class="ok">{year(item.release_date) ? ' · ' : ''}Watched</em>
									{:else if item.kind === 'tv' && l?.episodes_left}
										<em class="lft"
											>{year(item.release_date) ? ' · ' : ''}{plural(l.episodes_left, 'episode')} left</em
										>
									{:else if l?.left}
										<em class="lft">{year(item.release_date) ? ' · ' : ''}{runtime(l.left)}</em>
									{:else if !item.release_date || item.release_date > today}
										<em>{year(item.release_date) ? ' · ' : ''}Not out yet</em>
									{/if}
								{:else if item.entry?.status}
									<em class="state status-tag" data-status={item.entry.status}
										>{statusLabel(item.entry.status, item.kind)}</em
									>
								{/if}
							</span>
						</div>
					</div>
				</div>
			</div>
		{/each}
		{#if bookend}
			<div class="cell last end" aria-hidden="true">
				<div class="book"><span class="bookend"></span></div>
				<div class="ledge" class:sheen>
					<div class="top"></div>
					<div class="front"></div>
				</div>
			</div>
		{/if}
	{/if}
</div>

<style>
	.rows {
		display: grid;
		grid-template-columns: repeat(var(--per), calc(var(--size) + 22px));
		row-gap: 0;
		column-gap: 0;
		min-width: 0;
	}

	/* No wash up the wall: drawn per cell it stopped where the titles did,
	   a box behind them on a light page. */
	.cell {
		display: flex;
		flex-direction: column;
		min-width: 0;
		padding-top: 30px;
	}

	.book {
		position: relative;
		width: var(--size);
		margin: 0 11px;
		animation: deal 560ms var(--spring) calc(min(var(--k), 24) * 22ms) backwards;
	}

	@keyframes deal {
		from {
			opacity: 0;
			transform: translateY(26px) scale(0.94);
		}
	}

	/* A watched title on a watchlist stays, greyed, with a tick. */
	.book.done :global(.art img) {
		filter: grayscale(0.7) brightness(0.55);
	}

	.seen,
	.chip {
		position: absolute;
		z-index: 2;
		pointer-events: none;
	}

	.seen {
		top: 7px;
		right: 7px;
		display: grid;
		place-items: center;
		width: 26px;
		height: 26px;
		border-radius: 50%;
		background: var(--good);
		color: var(--bg);
		box-shadow: var(--shadow-1);
	}

	.chip {
		left: 7px;
		bottom: 9px;
		padding: 3px 8px;
		border: 1px solid var(--line-strong);
		border-radius: var(--radius-pill);
		background: var(--bg-float);
		font-size: 0.72rem;
		font-weight: 700;
		font-variant-numeric: tabular-nums;
	}

	.bookend {
		display: block;
		width: 16px;
		height: calc(var(--size) * 1.05);
		margin-top: calc(var(--size) * 0.45);
		border-radius: 8px 8px 2px 2px;
		/* The shelf's own material, never a colour of its own. */
		background: var(--shelf-top, var(--line-strong));
		box-shadow:
			inset 0 1px 0 var(--shine),
			0 10px 20px -10px rgb(0 0 0 / 0.45);
	}

	/* Each cell carries its piece of the shelf; side by side they read as one,
	   and the first and last of a row run on to the bookcase's rails. */
	.ledge {
		position: relative;
		z-index: 1;
		margin-top: 0;
	}

	/* The plank is one set of layers, drawn the same under a title and on
	   the stretch that runs past the row to its edges, so no seam shows
	   where one ends: a catch of light, the top, the shelf's lit edge, the
	   face, and a darker lip along the bottom. No shadow: shadows of pieces
	   laid side by side darken where they meet. */
	.ledge,
	.first .ledge::before,
	.last .ledge::after {
		background:
			linear-gradient(var(--shine), var(--shine)) top / 100% 1px no-repeat,
			var(--shelf-top, var(--line-strong)) top / 100% 8px no-repeat,
			linear-gradient(
					color-mix(in srgb, var(--shelf-lit, var(--accent)) 45%, transparent),
					color-mix(in srgb, var(--shelf-lit, var(--accent)) 45%, transparent)
				)
				0 8px / 100% 2px no-repeat,
			linear-gradient(
					color-mix(in srgb, var(--text) 14%, transparent),
					color-mix(in srgb, var(--text) 14%, transparent)
				)
				bottom / 100% 2px no-repeat,
			var(--shelf-face, var(--bg-elev-2)) bottom / 100% calc(100% - 8px) no-repeat;
	}

	.first .ledge::before,
	.last .ledge::after {
		content: '';
		position: absolute;
		top: 0;
		bottom: 0;
		width: 2000px;
	}

	.first .ledge::before {
		right: 100%;
	}

	.last .ledge::after {
		left: 100%;
	}

	.top {
		height: 8px;
	}

	.front {
		position: relative;
		display: flex;
		/* One height for every shelf, whatever its names say: a long name or
		   "371 episodes left" never pushes the plank down. */
		height: 58px;
		padding: 7px 6px 8px;
	}

	/* A smart shelf's glint runs along the lit edge. */
	.sheen .front::before {
		content: '';
		position: absolute;
		inset: 0 0 auto;
		height: 2px;
		background: linear-gradient(
			90deg,
			transparent 0 38%,
			var(--shelf-lit, var(--accent)) 50%,
			transparent 62% 100%
		);
		background-size: 300% 100%;
		animation: sheen 5s linear infinite;
		opacity: 0.9;
	}

	@keyframes sheen {
		from {
			background-position: 100% 0;
		}
		to {
			background-position: -100% 0;
		}
	}

	/* A small label slotted into the edge under each title. */
	.card {
		flex: 1;
		min-width: 0;
		padding: 5px 9px;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: color-mix(in srgb, var(--bg) 45%, transparent);
		box-shadow: inset 0 1px 0 var(--shine);
		font-size: 0.74rem;
		line-height: 1.3;
		color: var(--text-faint);
		font-variant-numeric: tabular-nums;
	}

	.end .front {
		padding: 0;
	}

	.card strong {
		display: block;
		overflow: hidden;
		color: var(--text);
		font-size: 0.78rem;
		font-weight: 650;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.card > span {
		display: block;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.card em {
		font-style: normal;
	}

	.card .ok {
		color: var(--good);
	}

	.card .lft {
		color: color-mix(in srgb, var(--glow, var(--accent)) 70%, var(--text));
		font-weight: 600;
	}

	/* Its own line under the year, a solid label. */
	.card .state {
		display: flex;
		margin-top: 4px;
	}

	/* On a phone each row stands on the Shelves page's floating ledge (as
	   `Ledge.svelte` draws it), with its titles' names under it, so an opened
	   shelf looks as it did in the bookcase. */
	@media (max-width: 720px) {
		.ledge {
			background: none;
		}

		.first .ledge::before,
		.last .ledge::after {
			content: none;
		}

		.top {
			height: 6px;
			background: linear-gradient(
				180deg,
				color-mix(in srgb, var(--text) 30%, var(--bg)),
				color-mix(in srgb, var(--text) 12%, var(--bg))
			);
			box-shadow:
				inset 0 1px 0 var(--shine),
				0 16px 22px -10px rgb(0 0 0 / 0.75);
		}

		.first .top {
			margin-left: 4px;
			border-radius: 3px 0 0 3px;
		}

		.last .top {
			margin-right: 4px;
			border-radius: 0 3px 3px 0;
		}

		.first.last .top {
			border-radius: 3px;
		}

		.front {
			height: 46px;
			min-height: 0;
			padding: 9px 11px 0;
			background: none;
			box-shadow: none;
		}

		.front::before {
			content: none;
		}

		.card {
			padding: 0;
			border: 0;
			border-radius: 0;
			background: none;
			box-shadow: none;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.book,
		.sheen .front::before {
			animation: none;
		}
	}
</style>
