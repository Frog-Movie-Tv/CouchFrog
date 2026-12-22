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
	/** A fan of its first covers; how many there are is said in words. */
	const fan = $derived(
		faceOut(covers, shelf.count, places).covers.slice(0, Math.min(places - 1, 4))
	);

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
	{@render children?.()}
	<div class="fan" aria-hidden="true" style:--n={Math.max(fan.length, 1)}>
		{#each fan as cover, i (i)}
			{#if cover.poster}
				<img
					class="cover"
					style:--at={i}
					src={img(cover.poster, 'w185')}
					alt=""
					loading="lazy"
					decoding="async"
					draggable="false"
				/>
			{:else}
				<span class="cover blank" style:--at={i}>{cover.name}</span>
			{/if}
		{/each}
		{#if !fan.length}
			<span class="cover vacant"><Icon name="plus" size={18} /></span>
		{/if}
	</div>
	<div class="words">
		<strong style:view-transition-name={named ? `shelf-name-${shelf.id}` : undefined}
			>{shelf.name}</strong
		>
		{#if tag}<span class="tag">{tag}</span>{/if}
		<span class="facts"
			>{shelf.count
				? `${plural(shelf.count, 'title')}${note ? ` · ${note}` : ''}`
				: shelf.kind === 'smart'
					? 'Nothing matches yet'
					: 'Nothing here yet'}</span
		>
	</div>
	{#if link}<span class="go"><Icon name="chevron-right" size={18} /></span>{/if}
</svelte:element>

<style>
	/* A shelf as a card: what it is, then a few covers face out on its ledge.
	   The whole card opens it. Cards arrive one after another. */
	.shelf {
		display: flex;
		align-items: center;
		gap: 14px;
		min-width: 0;
		height: 100%;
		padding: 12px 12px 12px 14px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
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
		box-shadow: var(--lift);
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

	/* Its first covers fanned out, each a step to the right of the one
	   before and under it. */
	.fan {
		--w: 52px;
		--step: 20px;
		position: relative;
		flex: none;
		width: calc(var(--w) + (var(--n) - 1) * var(--step));
		height: calc(var(--w) * 1.5);
	}

	.cover {
		position: absolute;
		top: 0;
		left: calc(var(--at, 0) * var(--step));
		z-index: calc(10 - var(--at, 0));
		width: var(--w);
		aspect-ratio: 2 / 3;
		border-radius: 6px;
		background: var(--bg-elev-2);
		object-fit: cover;
		box-shadow:
			0 0 0 1px rgb(0 0 0 / 0.18),
			4px 0 12px -4px rgb(0 0 0 / 0.55);
		transition: transform 320ms var(--spring);
	}

	a.shelf:hover .cover {
		transform: translateX(calc(var(--at, 0) * 3px));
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

	.vacant {
		display: grid;
		place-items: center;
		border: 1.5px dashed var(--line-strong);
		background: none;
		box-shadow: none;
		color: var(--text-faint);
	}

	.words {
		flex: 1;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 5px;
		min-width: 0;
	}

	strong {
		max-width: 100%;
		overflow: hidden;
		font-size: 1rem;
		font-weight: 700;
		line-height: 1.25;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.tag {
		flex: none;
		padding: 2px 7px;
		border-radius: 6px;
		background: var(--accent-soft);
		color: var(--text-dim);
		font-size: 0.6rem;
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
	}

	.facts {
		max-width: 100%;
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
		color: var(--text-faint);
		transition:
			color var(--fast) var(--ease),
			transform 320ms var(--spring);
	}

	a.shelf:hover .go {
		color: var(--text);
		transform: translateX(2px);
	}

	@media (prefers-reduced-motion: reduce) {
		.shelf {
			animation: none;
			transition: none;
		}

		.go,
		.cover {
			transition: none;
		}
	}
</style>
