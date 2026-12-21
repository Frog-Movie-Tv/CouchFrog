<script lang="ts">
	import { flushSync, type Snippet } from 'svelte';
	import { img } from '#lib/api';
	import { readSoon } from '#lib/bookcase';
	import { faceOut, shelfNote, tallyOf } from '#lib/books';
	import { plural } from '#lib/format';
	import { contextMenu, type MenuSource } from '#lib/menu.svelte';
	import { morph } from '#lib/morph.svelte';
	import type { Shelf } from '#lib/types';
	import { uniqueBy } from '#lib/unique';
	import Icon from './Icon.svelte';
	import Ledge from './Ledge.svelte';

	interface Props {
		/** Home sends a shelf's name, count and posters; the Shelves page what
		 *  stands on it and how long it is as well. */
		shelf: Pick<Shelf, 'id' | 'name' | 'count' | 'posters'> &
			Partial<Pick<Shelf, 'kind' | 'books' | 'minutes'>>;
		/** False while the shelves are being arranged: the card is not a link. */
		link?: boolean;
		/** What a right-click, or a hold, offers. */
		menu?: MenuSource;
		/** Its place on the page, so the cards arrive one after another. */
		index?: number;
		/** Places on its ledge; the last is for the number of titles left over. */
		places?: number;
		/** Read the shelf as a finger or the pointer lands on it, so it opens
		 *  on its covers. For the Shelves page, which zooms into it. */
		ahead?: boolean;
		children?: Snippet;
	}

	let {
		shelf,
		link = true,
		menu,
		index = 0,
		places = 4,
		ahead = false,
		children
	}: Props = $props();

	// The shelf opened carries its name into the shelf's heading, and back.
	const key = $derived(`shelf${shelf.id}`);
	const named = $derived(link && morph.key === key);

	let root: HTMLElement | undefined = $state();

	/** Where the Shelves page's zoom starts from, there and on the way back. */
	$effect(() => {
		if (!named || !root) return;
		const r = root.getBoundingClientRect();
		const html = document.documentElement.style;
		html.setProperty('--zoom-x', `${Math.round(r.left + r.width / 2)}px`);
		html.setProperty('--zoom-y', `${Math.round(r.top + r.height * 0.55)}px`);
	});

	function near() {
		if (link && ahead) readSoon(shelf.id);
	}

	function open() {
		if (!link) return;
		near();
		morph.key = key;
		// Named now, before the transition takes its picture of this page.
		flushSync();
	}

	/** Its covers: the titles themselves where they were sent, else the posters. */
	const covers = $derived(
		shelf.books
			? uniqueBy(shelf.books, (b) => b.id).map((b) => ({ poster: b.poster_path, name: b.name }))
			: shelf.posters.map((poster) => ({ poster, name: '' }))
	);
	const standing = $derived(faceOut(covers, shelf.count, places));

	const thisYear = new Date().getFullYear();
	const note = $derived(
		shelfNote(
			shelf.count,
			tallyOf(shelf.books ?? [], shelf.count, shelf.minutes, thisYear),
			shelf.minutes?.left ?? 0,
			shelf.kind === 'smart'
		)
	);
	const tag = $derived(
		shelf.kind === 'smart' ? 'Smart' : shelf.kind === 'watchlist' ? 'Watchlist' : ''
	);
</script>

<svelte:element
	this={link ? 'a' : 'div'}
	bind:this={root}
	class="shelf"
	href={link ? `/shelves/${shelf.id}` : undefined}
	draggable={link ? 'false' : undefined}
	use:contextMenu={link ? menu : undefined}
	style:--i={Math.min(index, 12)}
	style:--places={places}
	onpointerenter={near}
	onfocus={near}
	onclick={open}
	role={link ? undefined : 'group'}
>
	<div class="head">
		{@render children?.()}
		<div class="words">
			<div class="line">
				<strong style:view-transition-name={named ? `shelf-name-${shelf.id}` : undefined}
					>{shelf.name}</strong
				>
				{#if tag}<span class="tag">{tag}</span>{/if}
			</div>
			<span class="facts">{plural(shelf.count, 'title')}{note ? ` · ${note}` : ''}</span>
		</div>
		{#if link}<span class="go"><Icon name="chevron-right" size={18} /></span>{/if}
	</div>

	<div class="bay">
		<div class="stand" aria-hidden="true">
			{#each standing.covers as cover, i (i)}
				{#if cover.poster}
					<img
						class="cover"
						src={img(cover.poster, 'w185')}
						alt=""
						loading="lazy"
						decoding="async"
						draggable="false"
					/>
				{:else}
					<span class="cover blank">{cover.name}</span>
				{/if}
			{/each}
			{#if standing.rest && standing.covers.length}
				<span class="cover more">+{standing.rest}</span>
			{/if}
			{#if !standing.covers.length}
				<span class="vacant"
					>{shelf.kind === 'smart' ? 'Nothing matches yet' : 'Nothing here yet'}</span
				>
			{/if}
		</div>
		<Ledge sheen={shelf.kind === 'smart'} />
	</div>
</svelte:element>

<style>
	/* A shelf as a card: what it is, then a few covers face out on its ledge.
	   The whole card opens it. Cards arrive one after another. */
	.shelf {
		display: flex;
		flex-direction: column;
		gap: 12px;
		min-width: 0;
		padding: 14px 14px 16px;
		border: 1px solid var(--line);
		border-radius: 22px;
		background: var(--bg-elev);
		color: inherit;
		text-decoration: none;
		/* A held card opens its menu; it never starts a drag or a selection. */
		-webkit-user-drag: none;
		user-select: none;
		transition:
			border-color var(--fast) var(--ease),
			background var(--fast) var(--ease),
			transform 320ms var(--spring);
		animation: arrive 520ms var(--spring) calc(var(--i, 0) * 45ms) backwards;
	}

	@keyframes arrive {
		from {
			opacity: 0;
			transform: translateY(14px) scale(0.97);
		}
	}

	a.shelf:hover,
	a.shelf:focus-visible {
		border-color: var(--line-strong);
		background: var(--bg-hover);
	}

	a.shelf:active {
		transform: scale(0.985);
		transition-duration: 120ms;
	}

	.head {
		display: flex;
		align-items: flex-start;
		gap: 10px;
		min-width: 0;
	}

	.words {
		flex: 1;
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}

	.line {
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
	}

	strong {
		min-width: 0;
		overflow: hidden;
		font-size: 1.0625rem;
		font-weight: 700;
		line-height: 1.25;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.tag {
		flex: none;
		padding: 2px 7px;
		border-radius: 7px;
		background: var(--accent-soft);
		color: var(--text-dim);
		font-size: 0.6rem;
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
	}

	.facts {
		overflow: hidden;
		color: var(--text-faint);
		font-size: 0.75rem;
		line-height: 1.25;
		font-variant-numeric: tabular-nums;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.go {
		flex: none;
		margin-top: 2px;
		color: var(--text-faint);
		transition:
			color var(--fast) var(--ease),
			transform 320ms var(--spring);
	}

	a.shelf:hover .go {
		color: var(--text);
		transform: translateX(2px);
	}

	/* The ledge sits at the card's foot, however tall its row makes it. */
	.bay {
		margin-top: auto;
		min-width: 0;
	}

	.stand {
		--between: 10px;
		display: flex;
		align-items: flex-end;
		gap: var(--between);
		padding: 0 6px;
		overflow: hidden;
	}

	/* Each place is its share of the ledge, so every card of a row holds the
	   same number of covers; on a wide card they stop growing. */
	.cover {
		flex: none;
		width: min(
			calc((100% - (var(--places) - 1) * var(--between)) / var(--places)),
			var(--cover-max, 64px)
		);
		aspect-ratio: 2 / 3;
		border-radius: 6px;
		background: var(--bg-elev-2);
		object-fit: cover;
		box-shadow: var(--shadow-1);
	}

	.blank {
		display: grid;
		place-items: center;
		padding: 4px;
		overflow: hidden;
		color: var(--text-faint);
		font-size: 0.56rem;
		line-height: 1.2;
		text-align: center;
	}

	.more {
		display: grid;
		place-items: center;
		border: 1px solid var(--line);
		box-shadow: none;
		color: var(--text-dim);
		font-size: 0.84rem;
		font-weight: 700;
		font-variant-numeric: tabular-nums;
	}

	.vacant {
		display: grid;
		align-items: center;
		min-height: 64px;
		color: var(--text-faint);
		font-size: 0.8rem;
	}

	@media (prefers-reduced-motion: reduce) {
		.shelf {
			animation: none;
			transition: none;
		}

		.go {
			transition: none;
		}
	}
</style>
