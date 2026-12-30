<script lang="ts">
	import { untrack } from 'svelte';
	import { api } from '#lib/api';
	import { titleHref, titleRel } from '#lib/titles';
	import type { ComicUniverse } from '#lib/types';
	import Icon from './Icon.svelte';

	/*
	 * The universe a comic is set in, and every series in it in the order
	 * they began: the comic's reading order, as a franchise is a film's watch
	 * order. A universe too large to read in order (Marvel's main one holds
	 * thousands of series) has none, and nothing shows. Opens folded around
	 * this series; the whole order is a press away.
	 */
	let { titleId }: { titleId: number } = $props();

	const AGAIN = [2000, 4000, 8000, 16000];
	/** Series shown either side of this one while folded. */
	const AROUND = 3;

	let found = $state<ComicUniverse | null>(null);
	let whole = $state(false);

	$effect(() => {
		const id = titleId;
		let gone = false;
		let timer: ReturnType<typeof setTimeout> | undefined;
		untrack(() => {
			found = null;
			whole = false;
		});
		const ask = (tries: number) => {
			api
				.comicUniverse(id)
				.then((res) => {
					if (gone) return;
					found = res.order;
					if (res.pending && tries < AGAIN.length) {
						timer = setTimeout(() => ask(tries + 1), AGAIN[tries]);
					}
				})
				.catch(() => {
					// An extra: the page is whole without it.
				});
		};
		ask(0);
		return () => {
			gone = true;
			clearTimeout(timer);
		};
	});

	const series = $derived(found?.series ?? []);
	const at = $derived(found?.at ?? 0);
	const shown = $derived.by(() => {
		if (whole || series.length <= AROUND * 2 + 2) return series.map((s, i) => ({ s, i }));
		const from = Math.max(0, Math.min(at - AROUND, series.length - (AROUND * 2 + 1)));
		return series.slice(from, from + AROUND * 2 + 1).map((s, i) => ({ s, i: from + i }));
	});
	const folded = $derived(shown.length < series.length);

	function years(from: number | null, to: number | null): string {
		if (!from) return '';
		if (!to || to === from) return to === from ? String(from) : `${from}-`;
		return `${from}-${to}`;
	}
</script>

{#if found && series.length > 1}
	<section class="universe card" aria-labelledby="universe-title">
		<header>
			<span class="kicker">Reading order</span>
			<h2 id="universe-title">
				{found.universe.name}
				{#if found.universe.designation}
					<span class="earth">· {found.universe.designation}</span>
				{/if}
			</h2>
			<p class="sub">
				{series.length} series{#if found.universe.publisher}&nbsp;from {found.universe
						.publisher}{/if}, in the order they began.
			</p>
		</header>
		<ol class="order">
			{#each shown as { s, i } (s.metron_id)}
				{@const href = titleHref({ id: s.id, metron_id: s.metron_id })}
				<li class:here={s.here}>
					<span class="step">{i + 1}</span>
					{#if s.here}
						<span class="name">{s.name}<span class="you">This series</span></span>
					{:else}
						<a class="name" {href} rel={titleRel(href)}>{s.name}</a>
					{/if}
					<span class="facts">
						{years(s.year_began, s.year_end)}{#if s.issue_count}<span class="dot" aria-hidden="true"
								>·</span
							>{s.issue_count} issue{s.issue_count === 1 ? '' : 's'}{/if}
					</span>
				</li>
			{/each}
		</ol>
		{#if folded || whole}
			<button class="btn ghost small more" onclick={() => (whole = !whole)}>
				<Icon name={whole ? 'chevron-up' : 'chevron-down'} size={14} />
				{whole ? 'Show less' : `All ${series.length} series`}
			</button>
		{/if}
	</section>
{/if}

<style>
	.universe {
		margin-bottom: var(--section-gap);
		padding: 20px 22px;
	}
	header {
		margin-bottom: 14px;
	}
	.kicker {
		display: block;
		font-size: 0.74rem;
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--accent-text, var(--accent));
	}
	h2 {
		margin: 4px 0 2px;
		font-size: 1.25rem;
	}
	.earth {
		color: var(--text-dim);
		font-weight: 500;
	}
	.sub {
		margin: 0;
		color: var(--text-dim);
		font-size: 0.88rem;
	}
	.order {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 2px;
	}
	li {
		display: grid;
		grid-template-columns: 2rem minmax(0, 1fr) auto;
		align-items: center;
		gap: 12px;
		padding: 9px 10px;
		border-radius: 10px;
	}
	li.here {
		background: color-mix(in srgb, var(--accent) 14%, transparent);
		box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent) 35%, transparent) inset;
	}
	.step {
		display: grid;
		place-items: center;
		width: 1.75rem;
		height: 1.75rem;
		border-radius: 8px;
		background: var(--bg-raised);
		color: var(--text-dim);
		font-size: 0.8rem;
		font-weight: 700;
		font-variant-numeric: tabular-nums;
	}
	.here .step {
		background: var(--accent);
		color: var(--accent-ink, #fff);
	}
	.name {
		min-width: 0;
		font-weight: 600;
		color: var(--text);
		text-decoration: none;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	a.name:hover {
		text-decoration: underline;
	}
	.you {
		margin-left: 8px;
		font-size: 0.74rem;
		font-weight: 600;
		color: var(--accent-text, var(--accent));
	}
	.facts {
		color: var(--text-dim);
		font-size: 0.84rem;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.dot {
		margin: 0 6px;
	}
	.more {
		margin-top: 12px;
	}
	@media (max-width: 600px) {
		.universe {
			padding: 16px;
		}
		li {
			grid-template-columns: 1.75rem minmax(0, 1fr);
			row-gap: 2px;
		}
		.facts {
			grid-column: 2;
		}
	}
</style>
