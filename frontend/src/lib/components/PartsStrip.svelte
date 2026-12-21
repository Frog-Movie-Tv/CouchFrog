<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import { localDay } from '#lib/day';
	import type { Franchise } from '#lib/types';
	import { entryHref, partLine, partsAround, partWhen } from '#lib/watch-order';

	/**
	 * What goes before a title and what comes after it, right under its
	 * buttons: the part before and whether it is seen, this one, and the next
	 * with its day while that is still to come. A film with follow-ups (Dune)
	 * or a show with them says so without the whole order being opened, which
	 * the strip's link still does.
	 */
	let { franchise: f, onopen }: { franchise: Franchise; onopen: () => void } = $props();

	const parts = $derived(partsAround(f));
	const today = localDay();
	const line = $derived(f.shape === 'universe' ? null : partLine(f));

	/** A part under its series' name says only its own: "Part Two", not
	 *  "Dune: Part Two" three times in a row. */
	function short(name: string): string {
		const lead = `${f.name}: `;
		return name.startsWith(lead) && name.length > lead.length ? name.slice(lead.length) : name;
	}
</script>

{#snippet part(i: number, where: 'before' | 'here' | 'next')}
	{@const e = f.entries[i]}
	{@const href = where === 'here' ? null : entryHref(e)}
	{@const when = partWhen(e, today)}
	<svelte:element
		this={href ? 'a' : 'div'}
		class="part"
		class:here={where === 'here'}
		class:seen={e.watched && where !== 'here'}
		href={href ?? undefined}
		aria-current={where === 'here' ? 'page' : undefined}
	>
		<span class="where">
			{#if e.watched && where === 'before'}<Icon name="check-circle" size={12} filled />{/if}
			{where === 'before' ? 'Before' : where === 'here' ? 'This one' : 'Next'}
		</span>
		<span class="name" title={e.name}>{short(e.name)}</span>
		<span class="when" class:soon={where === 'next' && !!e.date && e.date.slice(0, 10) >= today}>
			{when}{#if e.watched && where !== 'here'}&nbsp;· seen{/if}
		</span>
	</svelte:element>
{/snippet}

{#if parts}
	<section class="parts" aria-label="Before and after this title">
		<div class="head">
			<span class="eyebrow"
				>{f.name}{#if line}&nbsp;· {line}{/if}</span
			>
			<button class="open hit" onclick={onopen}>Watch order</button>
		</div>
		<div class="row" class:two={parts.before === null || parts.next === null}>
			{#if parts.before !== null}{@render part(parts.before, 'before')}{/if}
			{@render part(parts.here, 'here')}
			{#if parts.next !== null}{@render part(parts.next, 'next')}{/if}
		</div>
	</section>
{/if}

<style>
	/* A panel as wide as the column it stands in. */
	.parts {
		display: grid;
		gap: 10px;
		width: 100%;
		padding: 14px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
		text-shadow: none;
	}

	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		min-width: 0;
	}

	.eyebrow {
		min-width: 0;
		overflow: hidden;
		color: var(--text-faint);
		font-size: 0.6875rem;
		font-weight: 600;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.open {
		flex: none;
		padding: 0;
		border: 0;
		background: none;
		color: var(--accent);
		font-size: 0.8125rem;
		font-weight: 600;
		cursor: pointer;
	}

	.open:hover {
		text-decoration: underline;
	}

	.row {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 10px;
	}

	.row.two {
		grid-template-columns: repeat(2, minmax(0, 1fr));
	}

	.part {
		display: grid;
		align-content: start;
		gap: 3px;
		min-width: 0;
		padding: 12px;
		border: 1px solid var(--line);
		border-radius: var(--radius-sm);
		background: var(--bg-elev);
		color: var(--text);
		text-decoration: none;
		transition:
			border-color var(--fast) var(--ease),
			background var(--fast) var(--ease);
	}

	a.part:hover {
		border-color: var(--line-strong);
		background: var(--bg-hover);
	}

	.part.here {
		border-color: color-mix(in srgb, var(--accent) 70%, transparent);
		background: color-mix(in srgb, var(--accent) 20%, transparent);
	}

	.where {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		font-size: 0.625rem;
		font-weight: 600;
		line-height: 1.2;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--text-faint);
		overflow-wrap: normal;
	}

	.here .where {
		color: var(--accent-tint);
	}

	.seen .where {
		color: var(--status-completed);
	}

	.name {
		font-size: 1rem;
		font-weight: 600;
		line-height: 1.2;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.when {
		font-size: 0.75rem;
		line-height: 1.25;
		color: var(--text-faint);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	@media (max-width: 760px) {
		.parts {
			padding: 12px;
			border-radius: 18px;
		}

		.row {
			gap: 8px;
		}

		.part {
			padding: 9px 10px;
			border-radius: var(--radius-btn);
		}

		.name {
			font-size: 0.875rem;
		}

		.when {
			font-size: 0.6875rem;
			color: var(--text-dim);
		}

		/* Still to come: its day is the thing to read. */
		.when.soon {
			color: var(--accent-tint);
		}
	}
</style>
