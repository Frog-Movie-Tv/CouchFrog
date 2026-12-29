<!--
	A shelf as a plain list: each title's name, year and how long it is, and
	nothing else. No covers, no ledge, no totals. What is finished is dimmed,
	with a tick.
-->
<script lang="ts">
	import { year } from '#lib/format';
	import { contextMenu, type MenuSource } from '#lib/menu.svelte';
	import { lengthOn } from '#lib/shelf-words';
	import { titleHref } from '#lib/titles';
	import type { Length, LibraryItem } from '#lib/types';
	import Icon from './Icon.svelte';

	interface Props {
		items: LibraryItem[];
		lengths: Record<string, Length>;
		isSeen: (item: LibraryItem) => boolean;
		menuFor: (item: LibraryItem) => MenuSource | undefined;
	}

	let { items, lengths, isSeen, menuFor }: Props = $props();
</script>

<ul>
	{#each items as item (item.id)}
		{@const seen = isSeen(item)}
		<li>
			<a href={titleHref(item)} class:seen use:contextMenu={menuFor(item)}>
				<span class="name">
					{item.name}
					{#if seen}<Icon name="check" size={13} /><span class="sr">Finished</span>{/if}
				</span>
				<span class="year">{year(item.release_date)}</span>
				<span class="long">{lengthOn(item, lengths[String(item.id)])}</span>
			</a>
		</li>
	{/each}
</ul>

<style>
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}

	li + li {
		border-top: 1px solid var(--line);
	}

	a {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 4ch 12ch;
		align-items: baseline;
		gap: 24px;
		padding: 13px 10px;
		border-radius: var(--radius-sm);
		color: var(--text);
		text-decoration: none;
		transition: background-color var(--fast) var(--ease);
	}

	a:hover {
		background: color-mix(in srgb, var(--text) 5%, transparent);
	}

	.name {
		font-weight: 600;
		line-height: 1.35;
	}

	.name :global(.icon) {
		display: inline-block;
		margin-left: 5px;
		vertical-align: -1px;
		color: var(--status-completed);
	}

	.year,
	.long {
		color: var(--text-dim);
		font-size: 0.875rem;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}

	.long {
		text-align: right;
	}

	.seen .name {
		color: var(--text-faint);
		font-weight: 500;
	}

	.seen .year,
	.seen .long {
		color: var(--text-faint);
	}

	.sr {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}

	@media (max-width: 760px) {
		a {
			gap: 12px;
			padding: 13px 2px;
			grid-template-columns: minmax(0, 1fr) 4ch minmax(7ch, auto);
		}
	}
</style>
