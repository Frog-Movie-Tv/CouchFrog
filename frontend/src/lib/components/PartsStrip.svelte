<script lang="ts">
	import { titleRel } from '#lib/titles';
	import { img } from '#lib/api';
	import Icon from '#lib/components/Icon.svelte';
	import { localDay } from '#lib/day';
	import type { Franchise } from '#lib/types';
	import { entryHref, partLine, partsAround, partWhen, progress } from '#lib/watch-order';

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
	/** How much of the main line is seen, for the bar under the name. */
	const share = $derived(f.shape === 'universe' ? null : progress(f));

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
	{@const seen = e.watched && where !== 'here'}
	<svelte:element
		this={href ? 'a' : 'div'}
		class="part"
		class:here={where === 'here'}
		class:seen
		href={href ?? undefined}
		rel={titleRel(href)}
		aria-current={where === 'here' ? 'page' : undefined}
	>
		<span class="art">
			{#if e.poster_path}
				<img src={img(e.poster_path, 'w92')} alt="" loading="lazy" decoding="async" />
			{/if}
			{#if seen}
				<span class="tick" title="Seen"><Icon name="check" size={11} /></span>
			{:else if e.number !== null && f.shape !== 'universe' && e.role === 'main'}
				<span class="n">{e.number}</span>
			{/if}
		</span>
		<span class="text">
			<span class="where"
				>{where === 'before' ? 'Before' : where === 'here' ? 'You are here' : 'Next'}</span
			>
			<span class="name" title={e.name}>{short(e.name)}</span>
			<span class="when" class:soon={where === 'next' && !!e.date && e.date.slice(0, 10) >= today}>
				{when}{#if seen}&nbsp;· seen{/if}
			</span>
		</span>
		{#if href}<Icon name="chevron-right" size={14} />{/if}
	</svelte:element>
{/snippet}

{#if parts}
	<section class="parts" aria-label="Before and after this title">
		<div class="head">
			<span class="eyebrow"
				>{f.name}{#if line}&nbsp;· {line}{/if}</span
			>
			{#if share !== null && f.mains > 1}
				<span class="bar" title="{f.watched_mains} of {f.mains} seen">
					<span style:width="{Math.round(share * 100)}%"></span>
				</span>
			{/if}
			<button class="open" onclick={onopen}>
				Whole order <Icon name="chevron-right" size={13} />
			</button>
		</div>
		<div class="row" class:two={parts.before === null || parts.next === null}>
			{#if parts.before !== null}{@render part(parts.before, 'before')}{/if}
			{@render part(parts.here, 'here')}
			{#if parts.next !== null}{@render part(parts.next, 'next')}{/if}
		</div>
	</section>
{/if}

<style>
	/* A panel as wide as the column it stands in: the parts as small covers
	   with their place, the one you are on lit in the accent. */
	.parts {
		display: grid;
		gap: 12px;
		width: 100%;
		padding: 14px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
		box-shadow: var(--lift);
		text-shadow: none;
	}

	.head {
		display: flex;
		align-items: center;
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

	.bar {
		flex: 1;
		min-width: 40px;
		max-width: 160px;
		height: 4px;
		border-radius: 2px;
		background: var(--bg-elev-2);
		overflow: hidden;
	}

	.bar span {
		display: block;
		height: 100%;
		border-radius: inherit;
		background: var(--status-completed);
	}

	.open {
		flex: none;
		display: inline-flex;
		align-items: center;
		gap: 2px;
		margin-left: auto;
		min-height: 28px;
		padding: 0 6px 0 10px;
		border: 1px solid var(--line);
		border-radius: var(--pop-row-radius);
		background: none;
		color: var(--text);
		font-size: 0.75rem;
		font-weight: 600;
		cursor: pointer;
		transition: border-color var(--fast) var(--ease);
	}

	.open:hover {
		border-color: var(--line-strong);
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
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
		padding: 8px 10px 8px 8px;
		border: 1px solid var(--line);
		border-radius: var(--radius-sm);
		background: var(--bg-elev);
		color: var(--text);
		text-decoration: none;
		transition:
			border-color var(--fast) var(--ease),
			background var(--fast) var(--ease);
	}

	.part > :global(.icon) {
		flex: none;
		margin-left: auto;
		color: var(--text-faint);
	}

	a.part:hover {
		border-color: var(--line-strong);
		background: var(--bg-hover);
	}

	.part.here {
		border-color: color-mix(in srgb, var(--accent) 70%, transparent);
		background: color-mix(in srgb, var(--accent) 16%, transparent);
	}

	.art {
		position: relative;
		flex: none;
		width: 40px;
		aspect-ratio: 2 / 3;
		border-radius: 5px;
		background: var(--bg-elev-2);
		overflow: hidden;
	}

	.art img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.seen .art img {
		opacity: 0.55;
	}

	/* Its place on the line, or a tick once it is seen, on the cover's corner. */
	.n,
	.tick {
		position: absolute;
		left: 3px;
		bottom: 3px;
		display: grid;
		place-items: center;
		min-width: 17px;
		height: 17px;
		padding: 0 4px;
		border-radius: 5px;
		background: rgba(5, 6, 11, 0.78);
		color: #fff;
		font-size: 0.625rem;
		font-weight: 700;
		line-height: 1;
	}

	.here .n {
		background: var(--accent);
		color: var(--accent-ink, #fff);
	}

	.tick {
		padding: 0;
		background: var(--status-completed);
		color: var(--status-on, #fff);
	}

	.text {
		display: grid;
		gap: 2px;
		min-width: 0;
	}

	.where {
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

	.name {
		font-size: 0.9375rem;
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

	/* Still to come: its day is the thing to read. */
	.when.soon {
		color: var(--accent-tint);
	}

	/* A phone lists the parts one under another, each a row to press. */
	@media (max-width: 760px) {
		.parts {
			gap: 10px;
			padding: 12px;
			border-radius: 18px;
		}

		.row,
		.row.two {
			grid-template-columns: minmax(0, 1fr);
			gap: 6px;
		}

		.part {
			padding: 6px 10px 6px 6px;
			border-radius: var(--radius-btn);
		}

		.art {
			width: 32px;
		}

		.text {
			grid-template-columns: auto minmax(0, 1fr);
			column-gap: 8px;
			align-items: baseline;
		}

		.where {
			grid-column: 1 / -1;
		}

		.name {
			font-size: 0.875rem;
		}

		.when {
			font-size: 0.6875rem;
			color: var(--text-dim);
		}

		.bar {
			max-width: 90px;
		}
	}
</style>
