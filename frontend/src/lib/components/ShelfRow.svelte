<script lang="ts" module>
	import { formatScore, type ScoreFormat } from '#lib/format';
	import { statusLabel, type ShelfRules } from '#lib/types';

	// The rules editor's own words for each choice.
	const KINDS = {
		movie: 'Films',
		tv: 'Shows',
		manga: 'Manga',
		book: 'Books',
		comic: 'Comics'
	} as const;
	const PROGRESS = {
		unstarted: 'Not started',
		started: 'In progress',
		unfinished: 'Not finished',
		finished: 'Finished'
	} as const;

	/** A smart shelf's rules in a few words each, the ones that say most first. */
	function ruleWords(rules: ShelfRules, scores: ScoreFormat): string[] {
		const words: string[] = [];
		if (rules.genres?.length) words.push(rules.genres.slice(0, 2).join(', '));
		if (rules.kind) words.push(KINDS[rules.kind]);
		if (rules.favourite) words.push('Favourites');
		if (rules.statuses?.length) {
			words.push(rules.statuses.map((s) => statusLabel(s, rules.kind)).join(' or '));
		}
		if (rules.progress) words.push(PROGRESS[rules.progress]);
		if (rules.min_rating != null) words.push(`Rated ${formatScore(rules.min_rating, scores)} up`);
		else if (rules.max_rating != null) {
			words.push(`Rated ${formatScore(rules.max_rating, scores)} down`);
		}
		if (rules.from_year != null && rules.to_year != null) {
			words.push(`${rules.from_year} to ${rules.to_year}`);
		} else if (rules.from_year != null) words.push(`Since ${rules.from_year}`);
		else if (rules.to_year != null) words.push(`Until ${rules.to_year}`);
		return words;
	}
</script>

<script lang="ts">
	import { flushSync, type Snippet } from 'svelte';
	import { readSoon } from '#lib/bookcase';
	import { faceOut, nextOnShelf, seenOnShelf, shelfNote, tallyOf } from '#lib/books';
	import { plural } from '#lib/format';
	import { contextMenu, showFrom, type MenuSource } from '#lib/menu.svelte';
	import { morph } from '#lib/morph.svelte';
	import { settings } from '#lib/settings.svelte';
	import type { Shelf } from '#lib/types';
	import { uniqueBy } from '#lib/unique';
	import FaceOut from './FaceOut.svelte';
	import Icon from './Icon.svelte';
	import Ledge from './Ledge.svelte';

	interface Props {
		shelf: Shelf;
		/** False while the shelves are being arranged: nothing on it opens. */
		link?: boolean;
		/** What a right-click, a hold, or its "…" offers. */
		menu?: MenuSource;
		/** Its place on the page, so the shelves fill one after another. */
		index?: number;
		/** Something to hold it by, over its name. */
		children?: Snippet;
	}

	let { shelf, link = true, menu, index = 0, children }: Props = $props();

	/** A cover's width, the next one's, and the gap, as the stylesheet draws
	 *  them; arranging stands every shelf small, so more of them fit a screen. */
	const face = $derived(link ? 112 : 60);
	const lead = $derived(link ? 130 : 60);
	const GAP = 20;
	/** Five covers and a place for what is left, however wide the ledge. */
	const MOST = 6;

	const thisYear = new Date().getFullYear();
	const href = $derived(`/shelves/${shelf.id}`);
	const books = $derived(uniqueBy(shelf.books ?? [], (b) => b.id));
	const next = $derived(nextOnShelf(books, thisYear));
	/** What to watch next stands first; the rest keep the shelf's order. */
	const ordered = $derived(next ? [next, ...books.filter((b) => b !== next)] : books);

	let width = $state(0);
	/** Before the ledge is measured it is taken as wide, and cut off, never empty. */
	const fit = $derived(
		width
			? Math.max(
					2,
					Math.min(MOST, 1 + Math.floor((width - 32 - (next ? lead : face)) / (face + GAP)))
				)
			: MOST
	);
	const standing = $derived(faceOut(ordered, shelf.count, fit));

	const tally = $derived(tallyOf(books, shelf.count, shelf.minutes, thisYear));
	const note = $derived(
		shelfNote(shelf.count, tally, shelf.minutes?.left ?? 0, shelf.kind === 'smart')
	);
	const label = $derived(
		shelf.kind === 'smart'
			? ['Smart', ...ruleWords(shelf.rules, settings.current.scoreFormat).slice(0, 2)].join(' · ')
			: shelf.kind === 'watchlist'
				? 'Watchlist'
				: ''
	);

	// The shelf opened zooms into its page: its name becomes the heading and
	// its covers fly to their places there. Only this shelf's are named, and
	// only for that one navigation.
	const key = $derived(`shelf${shelf.id}`);
	const named = $derived(link && morph.key === key);

	let root: HTMLElement | undefined = $state();

	/** The zoom starts from this shelf, there and on the way back. */
	$effect(() => {
		if (!named || !root) return;
		const r = root.getBoundingClientRect();
		const html = document.documentElement.style;
		html.setProperty('--zoom-x', `${Math.round(r.left + r.width / 2)}px`);
		html.setProperty('--zoom-y', `${Math.round(r.top + r.height * 0.55)}px`);
	});

	/** Read as the pointer comes near, so it opens on its covers, not a spinner. */
	function ahead() {
		if (link) readSoon(shelf.id);
	}

	function open() {
		if (!link) return;
		readSoon(shelf.id);
		morph.key = key;
		// Named now, before the transition takes its picture of this page.
		flushSync();
	}
</script>

<div
	bind:this={root}
	class="shelfrow"
	class:compact={!link}
	role="group"
	aria-label={shelf.name}
	use:contextMenu={link ? menu : undefined}
	style:--row={Math.min(index, 8)}
	style:--face="{face}px"
	style:--lead="{lead}px"
	onpointerenter={ahead}
	onfocusin={ahead}
>
	<div class="about">
		{@render children?.()}
		{#if label}<span class="kind">{label}</span>{/if}
		<h2 class="name">
			{#if link}
				<a
					{href}
					onclick={open}
					style:view-transition-name={named ? `shelf-name-${shelf.id}` : undefined}>{shelf.name}</a
				>
			{:else}
				{shelf.name}
			{/if}
		</h2>
		<p class="facts">{plural(shelf.count, 'title')}{note ? ` · ${note}` : ''}</p>
		{#if tally.share !== null}
			<div class="bar" aria-hidden="true"><i style:width="{tally.share * 100}%"></i></div>
		{/if}
		{#if link}
			<div class="actions">
				<a class="btn on" {href} onclick={open}>Open</a>
				<a class="btn icon" href="{href}?rename=1" aria-label="Rename {shelf.name}" title="Rename">
					<Icon name="pencil" size={18} />
				</a>
				{#if menu}
					<button
						class="btn icon"
						aria-label="Options for {shelf.name}"
						aria-haspopup="menu"
						title="More"
						onclick={(e) => showFrom(e.currentTarget, menu, e)}
					>
						<Icon name="more" size={18} />
					</button>
				{/if}
			</div>
		{/if}
	</div>

	<div class="bay" bind:clientWidth={width} inert={!link}>
		<div class="stand">
			{#each standing.covers as book, k (book.id)}
				<FaceOut
					id={book.id}
					kind={book.kind}
					name={book.name}
					posterPath={book.poster_path}
					next={book === next}
					seen={seenOnShelf(book, thisYear)}
					{named}
					first={index === 0 && k < 3}
				/>
			{/each}
			{#if standing.rest && standing.covers.length}
				<a
					class="more"
					{href}
					onclick={open}
					aria-label="{plural(standing.rest, 'more title')} on {shelf.name}"
				>
					+{standing.rest}
				</a>
			{/if}
			{#if !standing.covers.length}
				<div class="vacant">
					<span>{shelf.kind === 'smart' ? 'Nothing matches yet' : 'Nothing here yet'}</span>
					{#if link}
						<a class="btn small" href="{href}?{shelf.kind === 'smart' ? 'edit' : 'add'}=1">
							{shelf.kind === 'smart' ? 'Edit rules' : 'Add titles'}
						</a>
					{/if}
				</div>
			{/if}
		</div>
		<Ledge sheen={shelf.kind === 'smart'} />
	</div>
</div>

<style>
	/* What the shelf is on the left, its covers face out on a ledge beside
	   it; both stand on the ledge's line. */
	.shelfrow {
		display: grid;
		grid-template-columns: 250px minmax(0, 1fr);
		align-items: end;
		gap: 0 40px;
		animation: fill 520ms var(--spring) calc(var(--row) * 60ms) backwards;
	}

	@keyframes fill {
		from {
			opacity: 0;
			transform: translateY(14px);
		}
	}

	.about {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		min-width: 0;
		padding-bottom: 20px;
	}

	.kind {
		max-width: 100%;
		margin-bottom: 8px;
		padding: 3px 8px;
		overflow: hidden;
		border-radius: 7px;
		background: var(--accent-soft);
		color: var(--text-dim);
		font-size: 0.62rem;
		font-weight: 700;
		letter-spacing: 0.08em;
		text-overflow: ellipsis;
		text-transform: uppercase;
		white-space: nowrap;
	}

	.name {
		max-width: 100%;
		font-size: 1.375rem;
		line-height: 1.23;
	}

	.name a {
		color: inherit;
		text-decoration: none;
	}

	.name a:hover {
		color: var(--accent);
	}

	.facts {
		margin-top: 10px;
		color: var(--text-dim);
		font-size: 0.8125rem;
		font-variant-numeric: tabular-nums;
		line-height: 1.25;
	}

	/* How much of the shelf is seen. */
	.bar {
		align-self: stretch;
		height: 4px;
		margin-top: 10px;
		overflow: hidden;
		border-radius: var(--radius-pill);
		background: var(--line-strong);
	}

	.bar i {
		display: block;
		height: 100%;
		border-radius: inherit;
		background: var(--accent);
		transition: width 700ms var(--ease);
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		margin-top: 10px;
	}

	/* A row's own buttons: a little lower than a page's. */
	.actions .btn {
		min-height: 36px;
	}

	.actions .btn.on {
		padding: 0 23px;
	}

	.actions .btn.icon {
		width: 36px;
	}

	/* ---- the covers ---- */
	.bay {
		min-width: 0;
	}

	/* Cut off at the ledge's end, with room above and beside for a lifted
	   cover and the next one's ring. */
	.stand {
		display: flex;
		align-items: flex-end;
		gap: 20px;
		min-height: calc(var(--face) * 1.5 + 12px);
		padding: 12px 16px 0;
		overflow: hidden;
	}

	.stand > :global(.face) {
		flex: none;
		width: var(--face);
		--face-name: 0.75rem;
		animation: place 620ms var(--spring) calc(var(--row) * 60ms + 80ms) backwards;
	}

	/* What to watch next stands a little larger than the rest. */
	.stand > :global(.face.next) {
		width: var(--lead);
		--face-name: 0.875rem;
	}

	@keyframes place {
		from {
			opacity: 0;
			transform: translateY(-18px);
		}
	}

	/* The rest of the shelf, as a cover with a number on it. */
	.more {
		flex: none;
		display: grid;
		place-items: center;
		width: var(--face);
		aspect-ratio: 2 / 3;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--bg-elev);
		color: var(--text-dim);
		font-size: 1.5rem;
		font-weight: 700;
		font-variant-numeric: tabular-nums;
		text-decoration: none;
		transition:
			color var(--fast) var(--ease),
			border-color var(--fast) var(--ease);
	}

	.more:hover {
		border-color: var(--line-strong);
		color: var(--text);
	}

	.vacant {
		display: flex;
		align-items: center;
		gap: 14px;
		align-self: center;
		color: var(--text-faint);
		font-size: 0.86rem;
	}

	/* ---- arranging: every shelf small enough that they all fit ---- */
	.compact {
		animation: none;
	}

	.compact .about {
		flex-direction: row;
		align-items: center;
		gap: 10px;
	}

	.compact .name {
		font-size: 1.05rem;
	}

	.compact .kind,
	.compact .facts,
	.compact .bar {
		display: none;
	}

	.compact .more {
		font-size: 0.95rem;
	}

	/* Too small for a name: the covers alone. */
	.compact :global(.foot) {
		display: none;
	}

	@media (prefers-reduced-motion: reduce) {
		.shelfrow,
		.stand > :global(.face) {
			animation: none;
		}

		.bar i {
			transition: none;
		}
	}
</style>
