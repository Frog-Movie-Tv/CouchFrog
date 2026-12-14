<script lang="ts">
	import { img } from '#lib/api';
	import Icon from '#lib/components/Icon.svelte';
	import type { Franchise } from '#lib/types';
	import {
		besideLine,
		cardEntries,
		entryHref,
		FORM_LABEL,
		MARK_LABEL,
		markOf,
		progress,
		standing
	} from '#lib/watch-order';

	/**
	 * Where this title sits in its franchise, under the synopsis: a few entries
	 * around it with your progress, or in a big universe what to see before
	 * and after it. The whole order opens from its button.
	 */
	let { franchise: f, onopen }: { franchise: Franchise; onopen: () => void } = $props();

	const universe = $derived(f.shape === 'universe');
	const bits = $derived(standing(f));
	const shown = $derived(universe ? [] : cardEntries(f));
	const beside = $derived(besideLine(f));
	const share = $derived(progress(f));
	const thread = $derived(f.thread);
</script>

{#snippet entry(i: number)}
	{@const e = f.entries[i]}
	{@const mark = markOf(f, i)}
	{@const href = entryHref(e)}
	<li data-mark={mark}>
		<svelte:element
			this={href ? 'a' : 'div'}
			class="entry"
			href={href ?? undefined}
			title={e.name}
			aria-current={e.current ? 'page' : undefined}
		>
			{#if e.poster_path}
				<img
					class="art"
					src={img(e.poster_path, 'w92')}
					width="46"
					height="69"
					alt=""
					loading="lazy"
					decoding="async"
				/>
			{:else}
				<span class="art" aria-hidden="true"></span>
			{/if}
			<span class="text">
				<span class="name">
					{#if e.number !== null && !universe && e.role === 'main'}<span class="n">{e.number}</span
						>{/if}{e.name}
				</span>
				<span class="meta">
					{FORM_LABEL[e.form]}{#if e.year}&nbsp;· {e.year}{/if}
				</span>
				{#if mark}
					<span class="mark">
						{#if mark === 'watched'}<span class="tick"><Icon name="check" size={10} /></span>{/if}
						{MARK_LABEL[mark]}
					</span>
				{/if}
			</span>
		</svelte:element>
	</li>
{/snippet}

<section class="block order" aria-labelledby="order-name">
	<div class="section-head">
		<h2 id="order-name">{f.name}</h2>
		<p class="standing">
			{#each bits as bit, i (bit)}{#if i > 0}<span class="dot" aria-hidden="true">
						·
					</span>{/if}<span>{bit}</span>{/each}
		</p>
	</div>

	<div class="card pane">
		{#if !universe && f.watched_mains > 0}
			<div
				class="bar"
				role="progressbar"
				aria-label="Watched of {f.name}"
				aria-valuemin={0}
				aria-valuemax={f.mains}
				aria-valuenow={f.watched_mains}
			>
				<span style:width="{Math.round(share * 100)}%"></span>
			</div>
		{/if}

		{#if universe && thread}
			<div class="thread">
				{#if thread.watch_first.length}
					<div class="group">
						<h3 class="eyebrow">{thread.nearest ? 'Before it' : 'Watch first'}</h3>
						<ol class="entries">
							{#each thread.watch_first as i (i)}{@render entry(i)}{/each}
						</ol>
					</div>
				{/if}
				{#if thread.continues_in.length}
					<div class="group">
						<h3 class="eyebrow">{thread.nearest ? 'After it' : 'Continues in'}</h3>
						<ol class="entries">
							{#each thread.continues_in as i (i)}{@render entry(i)}{/each}
						</ol>
					</div>
				{/if}
			</div>
		{:else if shown.length}
			<ol class="entries" aria-label="Around this title">
				{#each shown as i (i)}{@render entry(i)}{/each}
			</ol>
		{/if}

		<div class="foot" class:lone={universe || !beside.source}>
			{#if !universe && beside.source}
				<p class="beside">Based on {beside.source}</p>
			{/if}
			<button class="btn ghost small open" onclick={onopen}>
				<Icon name="list" size={15} />
				{universe ? 'Full order' : 'View watch order'}
			</button>
		</div>
	</div>
</section>

<style>
	.section-head {
		align-items: baseline;
		flex-wrap: wrap;
		gap: 2px 16px;
	}

	.standing {
		font-size: 0.86rem;
		color: var(--text-dim);
		overflow-wrap: normal;
	}

	.dot {
		margin: 0 0.4em;
		color: var(--text-faint);
	}

	/* The section's distance from the next, as every section on the page. */
	.order {
		margin-bottom: var(--section-gap, 48px);
	}

	/* With nothing to say beside it, the button sits at the end of the
	   entries' row rather than on a row of its own. */
	@media (min-width: 601px) {
		.pane:has(> .foot.lone) {
			grid-template-columns: minmax(0, 1fr) auto;
			align-items: end;
		}

		.pane:has(> .foot.lone) > .bar {
			grid-column: 1 / -1;
		}
	}

	.pane {
		display: grid;
		gap: 14px;
		padding: 16px 18px;
		min-width: 0;
	}

	.bar {
		height: 3px;
		border-radius: var(--radius-pill);
		background: var(--line);
		overflow: hidden;
	}

	.bar span {
		display: block;
		height: 100%;
		border-radius: inherit;
		background: var(--accent);
	}

	/* Entries side by side with no box of their own; a hover is the only
	   ground under one, as a row of episodes has. */
	.entries {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
		gap: 6px 16px;
	}

	.entry {
		display: flex;
		gap: 12px;
		margin: -6px;
		padding: 6px;
		border-radius: var(--radius-sm);
		color: inherit;
		text-decoration: none;
		transition: background var(--fast) var(--ease);
	}

	a.entry:hover {
		background: var(--bg-hover);
	}

	.art {
		flex: none;
		display: block;
		width: 46px;
		height: 69px;
		border-radius: 6px;
		object-fit: cover;
		background: var(--bg-hover);
	}

	.text {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
		padding-top: 2px;
	}

	.name {
		font-size: 0.9rem;
		font-weight: 650;
		line-height: 1.3;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
		overflow-wrap: normal;
	}

	.n {
		margin-right: 6px;
		color: var(--text-dim);
		font-variant-numeric: tabular-nums;
	}

	.meta {
		font-size: 0.78rem;
		color: var(--text-dim);
	}

	.mark {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		margin-top: 2px;
		font-size: 0.78rem;
		font-weight: 650;
		color: var(--text-dim);
	}

	/* Watched is the episode list's tick; where you are and what is next
	   take the accent, so the eye finds them along the row. */
	.tick {
		display: inline-grid;
		place-items: center;
		width: 15px;
		height: 15px;
		border-radius: 50%;
		background: var(--accent);
		color: var(--accent-ink);
	}

	[data-mark='here'] .mark,
	[data-mark='next'] .mark,
	[data-mark='here'] .n {
		color: var(--accent);
	}

	[data-mark='watched'] .name {
		color: var(--text-dim);
	}

	.thread {
		display: grid;
		gap: 16px;
	}

	/* Grid children may shrink below their content: a row that scrolls
	   sideways on a phone otherwise widened the card, and the page with it. */
	.pane > *,
	.thread > *,
	.group {
		min-width: 0;
	}

	.thread .eyebrow {
		margin-bottom: 10px;
		font-size: 0.84rem;
	}

	.foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px 16px;
		flex-wrap: wrap;
	}

	.beside {
		font-size: 0.84rem;
		color: var(--text-dim);
		min-width: 0;
	}

	/* A phone: the row scrolls sideways, each entry most of the width, so
	   the page itself never does. */
	@media (max-width: 600px) {
		.pane {
			padding: 14px;
		}

		.entries {
			grid-template-columns: none;
			grid-auto-flow: column;
			grid-auto-columns: 78%;
			overflow-x: auto;
			scroll-snap-type: x mandatory;
			scroll-padding-inline: 6px;
			padding: 6px;
			margin: -6px;
			scrollbar-width: none;
		}

		.entries::-webkit-scrollbar {
			display: none;
		}

		.entries > li {
			scroll-snap-align: start;
		}

		.entry {
			margin: 0;
		}
	}

	/* A finger's reach on any touch screen, a tablet's included. */
	@media (pointer: coarse) {
		.entry,
		.open {
			min-height: 44px;
		}
	}
</style>
