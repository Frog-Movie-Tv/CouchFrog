<script lang="ts">
	import { menu } from '#lib/menu.svelte';
	import { onMount } from 'svelte';
	import { fade, fly } from 'svelte/transition';
	import { addAs, addFrom, notOut, seenIt, type Addable } from '#lib/add';
	import { img } from '#lib/api';
	import Icon from '#lib/components/Icon.svelte';
	import { backCloses } from '#lib/layers.svelte';
	import { trapFocus } from '#lib/trap';
	import type {
		Franchise,
		Kind,
		OrderEntry,
		RelatedScreen,
		SearchItem,
		SourceMaterial
	} from '#lib/types';
	import { sameTitle, titleHref, titleRel } from '#lib/titles';
	import { isLightNovel, STATUS_ICON, statusLabel } from '#lib/types';
	import {
		byYear,
		entryHref,
		FORM_LABEL,
		markOf,
		rows,
		standing,
		type Way
	} from '#lib/watch-order';

	/**
	 * A franchise's whole order. Over the title page it is a dialog, a sheet
	 * from the bottom on a phone; at `/t/{id}/order` it is the page itself
	 * (`modal` false), so the order can be shared.
	 */
	let {
		franchise: f,
		modal = true,
		related = [],
		basedOn = [],
		alsoMade = [],
		onclose = () => {},
		onchange = () => {}
	}: {
		franchise: Franchise;
		modal?: boolean;
		/** Screen works linked to this title but never ordered with it. */
		related?: RelatedScreen[];
		/** The book or manga it was made from, as the title's own page pairs it. */
		basedOn?: SearchItem[];
		/** Other films and shows of the same story, outside the order. */
		alsoMade?: SearchItem[];
		onclose?: () => void;
		/** Something here was marked seen or added: the order is read again. */
		onchange?: () => void;
	} = $props();

	const universe = $derived(f.shape === 'universe');
	let way = $state<Way>('release');
	let spinOffs = $state(false);
	let tab = $state<'thread' | 'full'>('thread');
	const hasExtras = $derived(f.entries.some((e) => e.role === 'spin-off' || e.role === 'special'));
	/* A chain keeps its spin-offs under the order, as "Also in this world";
	   a universe is listed by year, where the chip folds them in. */
	const shown = $derived(rows(f, way, universe && spinOffs));
	const also = $derived(
		universe
			? []
			: f.release.filter((i) => {
					const e = f.entries[i];
					return (e.role === 'spin-off' || e.role === 'special') && !e.current;
				})
	);
	const groups = $derived(universe ? byYear(f, shown.list) : []);
	const thread = $derived(f.thread);
	const here = $derived(f.entries.findIndex((e) => e.current));
	const showThread = $derived(universe && !!thread && tab === 'thread');
	const summary = $derived(standing(f).join(' · '));
	/** The main line's progress, for the bar under the heading. */
	const mains = $derived(f.entries.filter((e) => e.role === 'main'));
	const seen = $derived(mains.filter((e) => e.watched).length);
	/** The header is lit by this title's poster, or the order's first. */
	const glowArt = $derived(
		(f.entries[here]?.poster_path ?? f.entries.find((e) => e.poster_path)?.poster_path) || null
	);

	let list: HTMLElement | undefined = $state();

	// Opened on the full order, the list starts at this title.
	$effect(() => {
		void tab;
		void spinOffs;
		void way;
		const at = list?.querySelector<HTMLElement>('[aria-current="page"]');
		if (!at || showThread || !list) return;
		if (modal) {
			// Within the list only: scrollIntoView would move the page under it too.
			list.scrollTop = at.offsetTop - list.clientHeight / 2 + at.offsetHeight / 2;
		} else {
			at.scrollIntoView({ block: 'center' });
		}
	});

	backCloses(
		() => modal,
		() => onclose()
	);

	// The page under a dialog stays where it is while the order scrolls.
	onMount(() => {
		if (!modal) return;
		const root = document.documentElement;
		const was = root.style.overflow;
		root.style.overflow = 'hidden';
		return () => {
			root.style.overflow = was;
		};
	});

	function onKey(event: KeyboardEvent) {
		// A menu or picker open over it takes its own Escape first.
		if (modal && event.key === 'Escape' && !event.defaultPrevented && !menu.open) {
			event.preventDefault();
			onclose();
		}
	}

	const RELATION: Record<RelatedScreen['relation'], string> = {
		'based-on': 'Based on',
		'adapted-as': 'Also made as',
		'remake-of': 'A remake of'
	};
	const KIND: Partial<Record<Kind, string>> = { movie: 'Film', tv: 'Show' };

	/** One line of a side panel. */
	interface Beside {
		href: string | null;
		poster: string | null;
		label: string;
		name: string;
		line: string;
	}
	const fold = (n: string) => n.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
	const sources = $derived<Beside[]>([
		...basedOn.map((b) => ({
			href: titleHref(b),
			poster: b.poster_path ?? null,
			label: `Based on the ${isLightNovel(b) ? 'light novel' : b.kind === 'manga' ? 'manga' : 'book'}`,
			name: b.name,
			line: [b.authors?.[0], b.year].filter(Boolean).join(' · ')
		})),
		// What the franchise names that the pairing did not.
		...f.source_material
			.filter((s) => !basedOn.some((b) => fold(b.name) === fold(s.name)))
			.map((s) => ({
				href: sourceHref(s),
				poster: null,
				label: `Based on the ${s.form}`,
				name: s.name,
				line: s.year ? String(s.year) : ''
			}))
	]);
	const others = $derived<Beside[]>([
		...related.map((r) => ({
			href: r.id ? `/t/${r.id}` : `/title/${r.kind}/${r.tmdb_id}`,
			poster: r.poster_path,
			label: RELATION[r.relation],
			name: r.name,
			line: [KIND[r.kind], r.year].filter(Boolean).join(' · ')
		})),
		...alsoMade
			.filter(
				(a) =>
					!related.some((r) => sameTitle(r, a)) &&
					!f.entries.some((e) => (e.id && e.id === a.id) || fold(e.name) === fold(a.name))
			)
			.map((a) => ({
				href: titleHref(a),
				poster: a.poster_path ?? null,
				label: 'Also made as',
				name: a.name,
				line: [KIND[a.kind], a.year].filter(Boolean).join(' · ')
			}))
	]);

	/** What the + and "Seen it" send: Frog's own title, else the provider's. */
	function addable(e: OrderEntry): Addable | null {
		const kind = e.kind as Kind;
		if (e.id) return { id: e.id, name: e.name, kind };
		if (e.tmdb_id && (kind === 'movie' || kind === 'tv'))
			return { kind, tmdb_id: e.tmdb_id, name: e.name };
		return null;
	}

	/** A film that is out can be ticked from its row, as on its own page. */
	const tickable = (e: OrderEntry) =>
		e.kind === 'movie' && !e.watched && !!addable(e) && !notOut(e.date ?? '9');

	let busy = $state<string | null>(null);

	async function markSeen(e: OrderEntry) {
		const t = addable(e);
		if (!t) return;
		busy = e.name;
		try {
			if (e.id) await seenIt({ ...t, id: e.id }, !!e.in_library, onchange);
			else await addAs(t, 'completed', onchange);
		} finally {
			busy = null;
		}
	}

	function sourceHref(s: SourceMaterial): string | null {
		if (s.id) return `/t/${s.id}`;
		if (s.anilist_id) return `/title/anilist/${s.anilist_id}`;
		if (s.openlibrary_id) return `/title/openlibrary/${s.openlibrary_id}`;
		return null;
	}

	/* A sheet goes as it came: pulled down by its top, it follows the finger,
	   and let go far enough or fast enough, it closes. */
	let pull = $state(0);
	let pulling = $state(false);
	let from = 0;
	let at = 0;
	function pullStart(e: PointerEvent) {
		if (!modal || e.button !== 0 || (e.target as HTMLElement).closest('button')) return;
		// Only the phone's sheet is pulled; a dialog's heading is for reading.
		if (!matchMedia('(max-width: 600px)').matches) return;
		pulling = true;
		from = e.clientY;
		at = performance.now();
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}
	function pullMove(e: PointerEvent) {
		if (pulling) pull = Math.max(0, e.clientY - from);
	}
	function pullEnd(e: PointerEvent) {
		if (!pulling) return;
		pulling = false;
		const fast = pull / Math.max(1, performance.now() - at) > 0.6;
		if (pull > 110 || (fast && pull > 30)) onclose();
		else pull = 0;
		(e.currentTarget as HTMLElement).releasePointerCapture?.(e.pointerId);
	}
</script>

<svelte:window onkeydown={onKey} />

{#snippet row(i: number)}
	{@const e = f.entries[i]}
	{@const mark = markOf(f, i, way)}
	{@const href = entryHref(e)}
	<li
		class="row"
		class:extra={e.role !== 'main'}
		data-mark={mark}
		aria-current={e.current ? 'page' : undefined}
	>
		<span class="stop" aria-hidden="true"
			>{#if e.role === 'main' && !universe}{e.number ?? ''}{/if}</span
		>
		{#if e.poster_path}
			<img
				class="art"
				src={img(e.poster_path, 'w92')}
				width="36"
				height="54"
				alt=""
				loading="lazy"
				decoding="async"
			/>
		{:else}
			<span class="art" aria-hidden="true"></span>
		{/if}
		<span class="text">
			{#if mark === 'here'}<span class="eyebrow">You're here</span>
			{:else if mark === 'next'}<span class="eyebrow">Up next</span>{/if}
			{#if href}
				<a class="name" {href} rel={titleRel(href)} title={e.name}>{e.name}</a>
			{:else}
				<span class="name" title={e.name}>{e.name}</span>
			{/if}
			<span class="meta">
				{FORM_LABEL[e.form]}{#if e.year}&nbsp;· {e.year}{/if}{#if e.role === 'spin-off'}&nbsp;·
					Spin-off{/if}{#if e.note}&nbsp;· {e.note}{/if}
			</span>
		</span>
		<span class="state">
			{#if e.watched}
				<span class="seen"><Icon name="check-circle" size={16} /> Seen</span>
			{:else if tickable(e)}
				<button
					class="btn"
					class:primary={e.current}
					class:on={!e.current}
					disabled={busy === e.name}
					onclick={() => markSeen(e)}
				>
					<Icon name="check" size={16} />
					Seen it
				</button>
			{:else if e.in_library}
				<span class="status-tag" data-status={e.in_library}>
					<Icon name={STATUS_ICON[e.in_library]} size={13} />
					{statusLabel(e.in_library)}
				</span>
			{:else if addable(e) && !e.this_title}
				{@const t = addable(e)}
				<button
					class="btn icon"
					aria-label="Add {e.name} to your library"
					onclick={(event) => t && addFrom(t, event.currentTarget, event, onchange)}
				>
					<Icon name="plus" size={18} />
				</button>
			{/if}
		</span>
	</li>
{/snippet}

{#snippet body()}
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		class="top"
		onpointerdown={pullStart}
		onpointermove={pullMove}
		onpointerup={pullEnd}
		onpointercancel={pullEnd}
	>
		{#if modal && glowArt}
			<div class="glow" style:--art="url({img(glowArt, 'w342')})" aria-hidden="true"></div>
		{/if}
		{#if modal}<div class="handle" aria-hidden="true"></div>{/if}
		<div class="title-row">
			<div class="titles">
				{#if modal}<span class="kicker">{universe ? 'Universe' : 'Watch order'}</span>{/if}
				<svelte:element this={modal ? 'h2' : 'h1'} id="order-title"
					>{f.name}{modal ? '' : ', in order'}</svelte:element
				>
				<p>{summary}</p>
			</div>
			{#if modal}
				<button class="btn icon ghost close" aria-label="Close" onclick={onclose}>
					<Icon name="x" size={18} />
				</button>
			{/if}
		</div>

		{#if modal && mains.length > 1}
			<div
				class="progress"
				role="img"
				aria-label="{seen} of {mains.length} watched"
				style:--done={seen / mains.length}
			>
				<i></i>
				<span>{seen}/{mains.length}</span>
			</div>
		{/if}

		{#if (universe && thread) || f.story || (universe && hasExtras && !showThread)}
			<div class="controls">
				{#if universe && thread}
					<div class="segmented" role="tablist" aria-label="What to list">
						<button
							role="tab"
							class:on={tab === 'thread'}
							aria-selected={tab === 'thread'}
							onclick={() => (tab = 'thread')}>Story thread</button
						>
						<button
							role="tab"
							class:on={tab === 'full'}
							aria-selected={tab === 'full'}
							onclick={() => (tab = 'full')}>Full order</button
						>
					</div>
				{:else if f.story}
					<div class="segmented" role="radiogroup" aria-label="Order">
						<button
							role="radio"
							class:on={way === 'release'}
							aria-checked={way === 'release'}
							onclick={() => (way = 'release')}>Release order</button
						>
						<button
							role="radio"
							class:on={way === 'story'}
							aria-checked={way === 'story'}
							onclick={() => (way = 'story')}>Story order</button
						>
					</div>
				{/if}
				{#if universe && hasExtras && !showThread}
					<button
						class="chip"
						class:on={spinOffs}
						aria-pressed={spinOffs}
						onclick={() => (spinOffs = !spinOffs)}
					>
						{#if spinOffs}<Icon name="check" size={13} />{/if}
						Include spin-offs
					</button>
				{/if}
			</div>
		{/if}
	</div>

	<div class="list" bind:this={list}>
		{#if showThread && thread}
			{#if thread.watch_first.length}
				<h3 class="eyebrow">{thread.nearest ? 'Before it' : 'Watch first'}</h3>
				<ol class="rows">
					{#each thread.watch_first as i (i)}{@render row(i)}{/each}
				</ol>
			{/if}
			{#if here >= 0}
				<h3 class="eyebrow">This title</h3>
				<ol class="rows">{@render row(here)}</ol>
			{/if}
			{#if thread.continues_in.length}
				<h3 class="eyebrow">{thread.nearest ? 'After it' : 'Continues in'}</h3>
				<ol class="rows">
					{#each thread.continues_in as i (i)}{@render row(i)}{/each}
				</ol>
			{/if}
		{:else if universe}
			{#each groups as g (g.year)}
				<details open>
					<summary>
						<Icon name="chevron-right" size={12} />
						<span class="year">{g.year}</span>
						<span class="count">{g.items.length}</span>
					</summary>
					<ol class="rows">
						{#each g.items as i (i)}{@render row(i)}{/each}
					</ol>
				</details>
			{/each}
		{:else}
			<ol class="rows">
				{#each shown.list as i (i)}{@render row(i)}{/each}
			</ol>
		{/if}

		{#if also.length}
			<h3 class="part">Also in this world</h3>
			<ol class="rows">
				{#each also as i (i)}{@render row(i)}{/each}
			</ol>
		{/if}

		{#if shown.skip.length && !showThread}
			<h3 class="part">Safe to skip</h3>
			<ol class="rows">
				{#each shown.skip as i (i)}{@render row(i)}{/each}
			</ol>
		{/if}

		{#if modal}{@render beside()}{/if}
	</div>
{/snippet}

<!-- Where the order comes from and what stands beside it: a column of its
     own on a computer's page, under the order anywhere else. -->
{#snippet links(heading: string, list: Beside[])}
	{#if list.length}
		<section class="card side">
			<h3>{heading}</h3>
			<ul>
				{#each list as l (l.label + l.name + l.line)}
					<li>
						<svelte:element
							this={l.href ? 'a' : 'span'}
							class="link"
							href={l.href}
							rel={titleRel(l.href)}
						>
							{#if l.poster}
								<img class="art" src={img(l.poster, 'w92')} alt="" loading="lazy" />
							{:else}
								<span class="art book" aria-hidden="true"><Icon name="book-open" size={16} /></span>
							{/if}
							<span class="text">
								<span class="eyebrow">{l.label}</span>
								<span class="name">{l.name}</span>
								{#if l.line}<span class="meta">{l.line}</span>{/if}
							</span>
							{#if l.href}<Icon name="chevron-right" size={16} />{/if}
						</svelte:element>
					</li>
				{/each}
			</ul>
		</section>
	{/if}
{/snippet}

{#snippet beside()}
	{@render links('Where it comes from', sources)}
	{@render links('Related', others)}
{/snippet}

{#if modal}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="scrim" transition:fade={{ duration: 120 }} onclick={onclose}></div>
	<div
		class="dialog"
		class:pulling
		role="dialog"
		aria-modal="true"
		aria-labelledby="order-title"
		tabindex="-1"
		style:--pull="{pull}px"
		use:trapFocus
		transition:fly={{ y: 24, duration: 200 }}
	>
		{@render body()}
	</div>
{:else}
	<div class="inline">
		<div class="order">{@render body()}</div>
		{#if sources.length || others.length}
			<aside class="aside">{@render beside()}</aside>
		{/if}
	</div>
{/if}

<style>
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 95;
		background: rgba(0, 0, 0, 0.55);
	}

	/* As tall as its order and no taller: three films make a small dialog,
	   the MCU a tall one whose list scrolls inside it. */
	.dialog {
		position: fixed;
		z-index: 96;
		left: 50%;
		top: 50%;
		transform: translate(-50%, -50%);
		width: min(640px, calc(100vw - 28px));
		max-height: min(780px, calc(100dvh - 48px));
		display: flex;
		flex-direction: column;
		border-radius: var(--radius-lg);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-3);
		outline: none;
		overflow: hidden;
	}

	.top {
		position: relative;
		isolation: isolate;
		flex: none;
		padding: 22px 22px 6px;
	}

	/* The title's own poster, blurred into light behind the heading and
	   fading into the sheet. */
	.glow {
		position: absolute;
		inset: -40px -40px 0;
		z-index: -1;
		background: var(--art) center 30% / cover;
		filter: blur(34px) saturate(1.5);
		opacity: 0.5;
		mask-image: linear-gradient(to bottom, #000 30%, transparent);
		-webkit-mask-image: linear-gradient(to bottom, #000 30%, transparent);
		pointer-events: none;
	}

	.kicker {
		display: block;
		margin-bottom: 2px;
		font-size: 0.7rem;
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--accent);
	}

	.progress {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-top: 12px;
		font-size: 0.74rem;
		font-weight: 650;
		color: var(--text-dim);
		font-variant-numeric: tabular-nums;
	}

	.progress i {
		position: relative;
		flex: 1;
		height: 4px;
		overflow: hidden;
		border-radius: var(--radius-pill);
		background: var(--bg-hover);
	}

	.progress i::after {
		content: '';
		position: absolute;
		inset: 0 auto 0 0;
		width: calc(var(--done) * 100%);
		border-radius: inherit;
		background: var(--accent);
	}

	.title-row {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: 12px;
	}

	.titles {
		min-width: 0;
	}

	.top h2 {
		font-size: 1.5rem;
		letter-spacing: -0.02em;
	}

	.top p {
		margin-top: 2px;
		font-size: 0.86rem;
		color: var(--text-dim);
	}

	.close {
		margin: -6px -8px 0 0;
	}

	.controls {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
		margin-top: 14px;
	}

	.dialog .list {
		flex: 1 1 auto;
		min-height: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
		padding: 8px 14px 18px;
	}

	/* A heading over rows lines up with what is inside them. */
	h3.eyebrow {
		margin: 18px 8px 4px;
	}

	.eyebrow {
		font-size: 0.72rem;
		font-weight: 700;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--text-faint);
	}

	/* The order is a path: each title a stop on one line, numbered, ticked
	   once watched, the one you are on lit. */
	.rows {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	/* A row is a card: its place, its cover, its name, and what can be done
	   with it at the end. */
	.rows {
		display: grid;
		gap: 12px;
	}

	.row {
		display: grid;
		grid-template-columns: 20px 46px minmax(0, 1fr) auto;
		align-items: center;
		gap: 12px;
		min-height: 90px;
		padding: 10px 14px;
		border: 1px solid var(--line);
		border-radius: 18px;
		background: var(--bg-elev);
		scroll-margin: 40px;
	}

	.stop {
		font-size: 0.9375rem;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
		color: var(--text-faint);
		text-align: center;
	}

	.art {
		display: block;
		width: 46px;
		height: 68px;
		border-radius: 8px;
		object-fit: cover;
		background: var(--bg-hover);
	}

	.art.book {
		display: grid;
		place-items: center;
		color: var(--text-dim);
	}

	.text {
		display: grid;
		gap: 2px;
		min-width: 0;
	}

	.eyebrow {
		font-size: 0.6875rem;
		font-weight: 600;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--text-dim);
	}

	.name {
		font-size: 0.9375rem;
		font-weight: 600;
		color: var(--text);
		text-decoration: none;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	a.name:hover {
		text-decoration: underline;
		text-underline-offset: 3px;
	}

	.meta {
		font-size: 0.75rem;
		color: var(--text-faint);
		overflow-wrap: normal;
	}

	.state {
		display: flex;
		align-items: center;
		white-space: nowrap;
	}

	.seen {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-size: 0.8125rem;
		font-weight: 600;
		color: var(--status-completed);
	}

	/* Where you are: the accent's own ground and edge. */
	.row[data-mark='here'] {
		background: var(--accent-soft);
		border-color: color-mix(in srgb, var(--accent) 60%, transparent);
	}

	.row[data-mark='here'] .eyebrow {
		color: var(--accent-tint);
	}

	.part {
		margin: 26px 0 12px;
		font-size: 1.125rem;
		font-weight: 700;
	}

	/* The panels beside the order. */
	.side {
		padding: 16px;
	}

	.side + .side {
		margin-top: 16px;
	}

	.side h3 {
		margin-bottom: 8px;
		font-size: 1rem;
		font-weight: 700;
	}

	.side ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.link {
		display: grid;
		grid-template-columns: 40px minmax(0, 1fr) auto;
		align-items: center;
		gap: 12px;
		padding: 8px 0;
		color: var(--text-dim);
		text-decoration: none;
	}

	.link .art {
		width: 40px;
		height: 60px;
	}

	a.link:hover .name {
		text-decoration: underline;
		text-underline-offset: 3px;
	}

	.dialog .side {
		margin-top: 16px;
	}

	/* A year is a small label and a count, folding its titles away. */
	details {
		border-bottom: 1px solid var(--line);
	}

	summary {
		display: flex;
		align-items: center;
		gap: 8px;
		min-height: 36px;
		padding: 0 4px;
		list-style: none;
		cursor: pointer;
		color: var(--text-dim);
		position: sticky;
		top: -6px;
		z-index: 1;
		background: var(--bg-float);
	}

	summary::-webkit-details-marker {
		display: none;
	}

	summary :global(.icon) {
		transition: transform var(--fast) var(--ease);
	}

	details[open] > summary :global(.icon) {
		transform: rotate(90deg);
	}

	.year {
		font-size: 0.86rem;
		font-weight: 700;
		color: var(--text);
	}

	.count {
		font-size: 0.78rem;
	}

	details .rows {
		padding-bottom: 6px;
	}

	/* The page at /t/{id}/order: the order with the page as its ground, and
	   on a computer what it comes from in a column beside it. */
	.inline {
		display: grid;
		gap: 24px;
	}

	.inline .top {
		padding: 0;
	}

	.inline .top h1 {
		font-size: 2.5rem;
		font-weight: 700;
		letter-spacing: 0;
		line-height: 1.15;
	}

	.inline .title-row {
		display: block;
	}

	.inline .top p {
		margin-top: 22px;
		font-size: 0.9375rem;
	}

	/* The order's switch stands on the summary's line, at its end. */
	.inline .controls {
		justify-content: flex-end;
		margin-top: -34px;
		min-height: 40px;
	}

	.inline .list {
		padding: 14px 0 0;
		overflow: visible;
	}

	.inline summary {
		top: var(--header-h);
		background: var(--bg);
	}

	@media (min-width: 1000px) {
		.inline {
			grid-template-columns: minmax(0, 820fr) minmax(0, 420fr);
			gap: 40px;
		}

		/* Level with the summary's line, under the page's name. */
		.aside {
			margin-top: 56px;
		}
	}

	@media (max-width: 760px) {
		.inline .top h1 {
			display: none;
		}

		.inline .top p {
			margin-top: 0;
			font-size: 0.8125rem;
		}

		.inline .controls {
			justify-content: flex-start;
			margin-top: 12px;
		}

		.row {
			min-height: 76px;
			border-radius: 16px;
		}
	}

	.handle {
		display: none;
		width: 42px;
		height: 4px;
		border-radius: var(--radius-pill);
		background: var(--line-strong);
		margin: -8px auto 10px;
	}

	@media (max-width: 600px) {
		.handle {
			display: block;
		}

		.dialog {
			top: auto;
			bottom: 0;
			left: 0;
			width: 100%;
			max-height: 88dvh;
			transform: translateY(var(--pull, 0px));
			border-radius: var(--radius-lg) var(--radius-lg) 0 0;
			border-width: 1px 0 0;
			transition: transform var(--slow) var(--ease);
		}

		.dialog.pulling {
			transition: none;
		}

		.top {
			padding: 18px 16px 0;
			touch-action: none;
		}

		.dialog .list {
			padding: 4px 16px calc(16px + env(safe-area-inset-bottom));
		}

		.row {
			grid-template-columns: 16px 40px minmax(0, 1fr) auto;
			gap: 10px;
			padding: 8px 12px;
		}

		.row > .art {
			width: 40px;
			height: 60px;
		}

		/* The action is a square at the row's end: its icon says it. */
		.state .btn:not(.icon) {
			width: 38px;
			height: 38px;
			min-height: 0;
			padding: 0;
			font-size: 0;
			gap: 0;
		}

		.seen {
			font-size: 0;
			gap: 0;
		}
	}

	@media (pointer: coarse) {
		.close,
		.controls :global(button),
		summary {
			min-height: 44px;
		}

		.close {
			min-width: 44px;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.dialog {
			transition: none;
		}
	}
</style>
