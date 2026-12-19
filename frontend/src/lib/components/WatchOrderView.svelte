<script lang="ts">
	import { onMount } from 'svelte';
	import { fade, fly } from 'svelte/transition';
	import { img } from '#lib/api';
	import Icon from '#lib/components/Icon.svelte';
	import { backCloses } from '#lib/layers.svelte';
	import { trapFocus } from '#lib/trap';
	import type { Franchise, SourceMaterial } from '#lib/types';
	import { STATUS_ICON, statusLabel } from '#lib/types';
	import {
		byYear,
		entryHref,
		FORM_LABEL,
		MARK_LABEL,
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
		onclose = () => {}
	}: { franchise: Franchise; modal?: boolean; onclose?: () => void } = $props();

	const universe = $derived(f.shape === 'universe');
	let way = $state<Way>('release');
	let spinOffs = $state(false);
	let tab = $state<'thread' | 'full'>('thread');
	const hasExtras = $derived(f.entries.some((e) => e.role === 'spin-off' || e.role === 'special'));
	const shown = $derived(rows(f, way, spinOffs));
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
		if (modal && event.key === 'Escape') {
			event.preventDefault();
			onclose();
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
		<span class="stop" aria-hidden={mark === 'watched' ? undefined : true}>
			{#if mark === 'watched'}<Icon
					name="check"
					size={12}
				/>{:else if e.role === 'main' && !universe}{e.number ?? ''}{/if}
		</span>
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
			{#if href}
				<a class="name" {href} title={e.name}>{e.name}</a>
			{:else}
				<span class="name" title={e.name}>{e.name}</span>
			{/if}
			<span class="meta">
				{FORM_LABEL[e.form]}{#if e.year}&nbsp;· {e.year}{/if}{#if e.role === 'spin-off'}&nbsp;·
					Spin-off{/if}{#if e.note}&nbsp;· {e.note}{/if}
			</span>
		</span>
		<span class="state">
			{#if mark}
				<span class="mark">{MARK_LABEL[mark]}</span>
			{:else if e.in_library}
				<span class="status-tag" data-status={e.in_library}>
					<Icon name={STATUS_ICON[e.in_library]} size={13} />
					{statusLabel(e.in_library)}
				</span>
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
				<span class="kicker">{universe ? 'Universe' : 'Watch order'}</span>
				<h2 id="order-title">{f.name}</h2>
				<p>{summary}</p>
			</div>
			{#if modal}
				<button class="btn icon ghost close" aria-label="Close" onclick={onclose}>
					<Icon name="x" size={18} />
				</button>
			{/if}
		</div>

		{#if mains.length > 1}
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

		{#if (universe && thread) || f.story || (hasExtras && !showThread)}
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
				{#if hasExtras && !showThread}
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

		{#if shown.skip.length && !showThread}
			<h3 class="eyebrow">Safe to skip</h3>
			<ol class="rows">
				{#each shown.skip as i (i)}{@render row(i)}{/each}
			</ol>
		{/if}

		{#if f.source_material.length}
			<h3 class="eyebrow">Source material</h3>
			<ul class="rows sources">
				{#each f.source_material as s (s.name + s.form)}
					{@const href = sourceHref(s)}
					<li class="row source">
						<span class="stop"></span>
						<span class="art book" aria-hidden="true"><Icon name="book-open" size={16} /></span>
						<span class="text">
							{#if href}<a class="name" {href}>{s.name}</a>{:else}<span class="name">{s.name}</span
								>{/if}
							<span class="meta"
								><span class="form">{s.form}</span>{#if s.year}&nbsp;· {s.year}{/if}</span
							>
						</span>
					</li>
				{/each}
			</ul>
		{/if}
	</div>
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
	<div class="inline">{@render body()}</div>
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

	.eyebrow {
		margin: 18px 8px 4px;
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

	.row {
		position: relative;
		display: grid;
		grid-template-columns: 26px 40px minmax(0, 1fr) auto;
		align-items: center;
		gap: 14px;
		padding: 8px 10px;
		border-radius: 14px;
		scroll-margin: 40px;
		transition: background var(--fast) var(--ease);
	}

	.row:hover {
		background: var(--bg-hover);
	}

	/* The line between stops, through the middle of each number. */
	.row::before {
		content: '';
		position: absolute;
		left: 22px;
		top: 0;
		bottom: 0;
		width: 2px;
		background: var(--line-strong);
	}

	.rows > .row:first-child::before {
		top: 50%;
	}

	.rows > .row:last-child::before {
		bottom: 50%;
	}

	.rows > .row:only-child::before {
		content: none;
	}

	.stop {
		position: relative;
		display: grid;
		place-items: center;
		width: 26px;
		height: 26px;
		border-radius: 50%;
		border: 2px solid var(--line-strong);
		background: var(--bg-float);
		font-size: 0.74rem;
		font-weight: 750;
		font-variant-numeric: tabular-nums;
		color: var(--text-dim);
	}

	.row.extra .stop {
		width: 14px;
		height: 14px;
		justify-self: center;
	}

	.row[data-mark='watched'] .stop {
		border-color: transparent;
		background: color-mix(in srgb, var(--accent) 30%, var(--bg-float));
		color: var(--text);
	}

	.row[data-mark='next'] .stop {
		border-color: var(--accent);
		color: var(--accent);
	}

	.art {
		display: block;
		width: 40px;
		height: 60px;
		border-radius: 7px;
		object-fit: cover;
		background: var(--bg-hover);
		box-shadow: 0 4px 12px -4px rgb(0 0 0 / 0.45);
	}

	.row.extra .art {
		width: 32px;
		height: 48px;
		justify-self: end;
	}

	.art.book {
		display: grid;
		place-items: center;
		height: 36px;
		color: var(--text-dim);
	}

	.text {
		display: grid;
		gap: 2px;
		min-width: 0;
	}

	.name {
		font-size: 0.92rem;
		font-weight: 650;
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

	.row.extra .name {
		font-weight: 600;
		color: var(--text-dim);
	}

	.meta {
		font-size: 0.78rem;
		color: var(--text-dim);
		overflow-wrap: normal;
	}

	.form::first-letter {
		text-transform: uppercase;
	}

	.state {
		font-size: 0.8rem;
		white-space: nowrap;
	}

	.mark {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		font-weight: 650;
		color: var(--text-dim);
	}

	/* Where you are: its stop filled, a soft ground with an edge of the
	   accent, and the label as a pill, so a long order shows it at once. */
	.row[data-mark='here'] {
		background: var(--accent-soft);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 35%, transparent);
	}

	.row[data-mark='here'] .stop {
		border-color: transparent;
		background: color-mix(in srgb, var(--accent), #000 var(--accent-deepen, 0%));
		color: var(--accent-ink);
	}

	.row[data-mark='here'] .mark {
		padding: 3px 10px;
		border-radius: var(--radius-pill);
		background: color-mix(in srgb, var(--accent), #000 var(--accent-deepen, 0%));
		color: var(--accent-ink);
	}

	.row[data-mark='next'] .mark {
		color: var(--accent);
	}

	.row[data-mark='watched'] .name {
		color: var(--text-dim);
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

	/* The page at /t/{id}/order: the same order with the page as its ground. */
	.inline .top {
		padding: 0;
	}

	.inline .top h2 {
		font-size: 1.6rem;
	}

	.inline .list {
		padding-top: 8px;
	}

	.inline summary {
		top: var(--header-h);
		background: var(--bg);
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
			grid-template-columns: 26px 34px minmax(0, 1fr);
			gap: 4px 12px;
			min-height: 60px;
			padding: 6px 8px;
		}

		.row::before {
			left: 20px;
		}

		.art {
			width: 34px;
			height: 51px;
		}

		.state {
			grid-column: 3;
		}

		.state:empty {
			display: none;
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
