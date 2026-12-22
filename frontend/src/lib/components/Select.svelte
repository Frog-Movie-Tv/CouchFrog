<script lang="ts">
	import { backCloses } from '#lib/layers.svelte';
	import { dropFrom } from '#lib/onscreen';
	import { portal } from '#lib/portal';
	import Icon, { type IconName } from './Icon.svelte';

	interface Option {
		value: string;
		label: string;
		hint?: string;
		/** Drawn before the label, in the trigger and the list. */
		icon?: IconName;
		/** The icon's colour, when it has one of its own (a status). */
		tone?: string;
		/** How many this choice leaves (a filter's titles), drawn at the row's end. */
		count?: number | null;
	}

	interface Props {
		value: string;
		options: Option[];
		onchange: (value: string) => void;
		/** Announced to screen readers and used as the tooltip. */
		label: string;
		compact?: boolean;
		full?: boolean;
		/** Drawn in the field when the chosen option has no icon of its own. */
		icon?: IconName;
		/** A sort's direction, offered as the menu's last two rows. */
		order?: 'asc' | 'desc';
		onorder?: (order: 'asc' | 'desc') => void;
		/** What the two directions are called for this sort ("A to Z"). */
		orderLabels?: { desc: string; asc: string };
		/** Which direction is listed first: the sort's own, A to Z for names. */
		orderFirst?: 'asc' | 'desc';
	}

	let {
		value,
		options,
		onchange,
		label,
		compact = false,
		full = false,
		icon,
		order,
		onorder,
		orderLabels = { desc: 'Newest first', asc: 'Oldest first' },
		orderFirst = 'desc'
	}: Props = $props();

	type Row = { kind: 'option'; option: Option } | { kind: 'order'; order: 'asc' | 'desc' };
	const rows = $derived<Row[]>([
		...options.map((option) => ({ kind: 'option' as const, option })),
		...(order && onorder
			? (orderFirst === 'asc' ? (['asc', 'desc'] as const) : (['desc', 'asc'] as const)).map(
					(o) => ({ kind: 'order' as const, order: o })
				)
			: [])
	]);

	let open = $state(false);
	// Back closes it on a phone, as Esc does on a computer.
	backCloses(
		() => open,
		() => (open = false)
	);
	let root: HTMLDivElement | undefined = $state();
	let trigger: HTMLButtonElement | undefined = $state();
	let list: HTMLUListElement | undefined = $state();
	let cursor = $state(0);
	/**
	 * Inside a panel (the filters, a dialog) the list opens in place, under
	 * its field, and the panel scrolls; anywhere else it floats over the page
	 * as a menu, so opening it moves nothing.
	 */
	let floating = $state(true);

	const current = $derived(options.find((o) => o.value === value) ?? options[0]);

	function toggle() {
		open = !open;
		if (open) floating = !root?.closest('[role="dialog"]');
		if (open)
			cursor = Math.max(
				0,
				options.findIndex((o) => o.value === value)
			);
	}

	function pick(option: Option) {
		open = false;
		trigger?.focus();
		if (option.value !== value) onchange(option.value);
	}

	function choose(row: Row) {
		if (row.kind === 'option') return pick(row.option);
		open = false;
		trigger?.focus();
		if (row.order !== order) onorder?.(row.order);
	}

	const chosen = (row: Row) =>
		row.kind === 'option' ? row.option.value === value : row.order === order;

	/**
	 * Opened where the chosen row is. In place, it is about six rows tall and
	 * a field near the foot of the screen brings its list into view; floating,
	 * `dropFrom` sizes it to the screen.
	 */
	function opened(node: HTMLUListElement) {
		const at = () => {
			const on = node.querySelector<HTMLElement>('[aria-selected="true"]');
			if (on) node.scrollTop = on.offsetTop - node.clientHeight / 2 + on.offsetHeight / 2;
		};
		at();
		requestAnimationFrame(() => {
			at();
			if (!floating) node.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
		});
	}

	/** The row under the keyboard stays in sight as it moves. */
	$effect(() => {
		if (!open || !list) return;
		list.querySelectorAll('[role="option"]')[cursor]?.scrollIntoView({ block: 'nearest' });
	});

	function onKey(event: KeyboardEvent) {
		if (!open) {
			if (event.key === 'ArrowDown' || event.key === 'Enter' || event.key === ' ') {
				event.preventDefault();
				toggle();
			}
			return;
		}

		if (event.key === 'Escape') {
			event.preventDefault();
			// Only the list closes, not the sheet or dialog it was opened from.
			event.stopPropagation();
			open = false;
		} else if (event.key === 'ArrowDown') {
			event.preventDefault();
			cursor = (cursor + 1) % rows.length;
		} else if (event.key === 'ArrowUp') {
			event.preventDefault();
			cursor = (cursor - 1 + rows.length) % rows.length;
		} else if (event.key === 'Enter' || event.key === ' ') {
			event.preventDefault();
			choose(rows[cursor]);
		} else if (event.key === 'Tab') {
			open = false;
		}
	}
</script>

<svelte:window
	onclick={(e) => {
		if (!open) return;
		const t = e.target as Node;
		if (root?.contains(t) || list?.contains(t)) return;
		open = false;
	}}
/>

{#snippet rowsOf()}
	{#each rows as row, i (row.kind === 'option' ? 'o' + row.option.value : 'd' + row.order)}
		{#if row.kind === 'order' && row.order === orderFirst}
			<li class="rule" role="presentation"></li>
		{/if}
		<li role="presentation">
			<button
				type="button"
				class="option"
				class:on={chosen(row)}
				class:cursor={i === cursor}
				role="option"
				aria-selected={chosen(row)}
				onmouseenter={() => (cursor = i)}
				onclick={() => choose(row)}
			>
				{#if row.kind === 'option'}
					{#if row.option.icon}<span class="tone" style:color={row.option.tone}
							><Icon name={row.option.icon} size={16} /></span
						>{/if}
					<span class="text">
						{row.option.label}
						{#if row.option.hint}<small>{row.option.hint}</small>{/if}
					</span>
					{#if row.option.count != null}<span class="count"
							>{row.option.count.toLocaleString()}</span
						>{/if}
				{:else}
					<span class="tone"
						><Icon name={row.order === 'desc' ? 'arrow-down' : 'arrow-up'} size={15} /></span
					>
					<span class="text">{orderLabels[row.order]}</span>
				{/if}
				{#if floating}<span class="tick" aria-hidden="true"
						>{#if chosen(row)}<Icon name="check" size={15} />{/if}</span
					>{/if}
			</button>
		</li>
	{/each}
{/snippet}

<div class="select" class:compact class:full class:open={open && !floating} bind:this={root}>
	<button
		type="button"
		class="trigger"
		class:lit={open}
		bind:this={trigger}
		aria-haspopup="listbox"
		aria-expanded={open}
		aria-label={current ? `${label}: ${current.label}` : label}
		title={label}
		onclick={toggle}
		onkeydown={onKey}
	>
		{#if current?.icon}<span class="tone" style:color={current.tone}
				><Icon name={current.icon} size={16} /></span
			>{:else if icon}<span class="tone lead"><Icon name={icon} size={16} /></span>{/if}
		<span class="current">{current?.label ?? ''}</span>
		<span class="arrow"><Icon name="chevron-down" size={15} /></span>
	</button>

	{#if open && !floating}
		<ul
			class="list"
			bind:this={list}
			use:opened
			role="listbox"
			aria-label={label}
			tabindex="-1"
			onkeydown={onKey}
		>
			{@render rowsOf()}
		</ul>
	{/if}
</div>

{#if open && floating}
	<!-- Over the page, at the end of it: nothing it sits in can cut it off. -->
	<div class="layer" data-popup use:portal>
		<ul
			class="list menu"
			bind:this={list}
			use:dropFrom={{ anchor: trigger, away: () => (open = false) }}
			use:opened
			role="listbox"
			aria-label={label}
			tabindex="-1"
			onkeydown={onKey}
		>
			{@render rowsOf()}
		</ul>
	</div>
{/if}

<style>
	.tone {
		display: inline-flex;
		flex: none;
	}

	/* A styled list rather than a native select: the native control cannot be
	   themed on any platform, so one dropdown looked like Windows and the rest
	   of the app looked like Frog. */
	.select {
		position: relative;
		display: inline-flex;
		flex-direction: column;
		gap: 4px;
		min-width: 0;
		vertical-align: top;
	}

	.select.full {
		display: flex;
		width: 100%;
	}

	.trigger {
		display: inline-flex;
		align-items: center;
		justify-content: space-between;
		gap: 10px;
		width: 100%;
		padding: 9px 13px;
		border-radius: var(--radius-sm);
		border: 1px solid var(--line-strong);
		background: transparent;
		color: var(--text);
		font-size: 0.88rem;
		font-weight: 550;
		cursor: pointer;
		white-space: nowrap;
		transition: border-color var(--fast) var(--ease);
	}

	.trigger > :global(svg),
	.arrow {
		flex: none;
		display: inline-flex;
		color: var(--text-dim);
		transition: rotate var(--fast) var(--ease);
	}

	.open .arrow {
		rotate: 180deg;
	}

	.trigger:hover,
	.trigger.lit {
		border-color: var(--accent);
	}

	.trigger.lit .arrow {
		rotate: 180deg;
	}

	.lead {
		color: var(--text-dim);
	}

	/* A row that names its select a container (`container: select`) and
	   leaves it too little room for a word: the icon and the arrow only. */
	@container select (max-width: 116px) {
		.current {
			display: none;
		}

		.trigger {
			justify-content: center;
		}
	}

	.compact .trigger {
		padding: 6px 10px;
		font-size: 0.8rem;
	}

	@media (max-width: 760px) {
		.trigger {
			min-height: 44px;
		}
	}

	.current {
		flex: 1;
		/* Shrinks to its ellipsis, so the arrow beside it never leaves the
		   button, however little room the row gives it. */
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		text-align: start;
	}

	/* In place: about six rows, then it scrolls; the half row at its foot
	   says there is more. */
	.list {
		list-style: none;
		margin: 0;
		padding: 2px;
		min-width: 100%;
		max-height: calc(6.5 * 36px);
		overflow-y: auto;
		overscroll-behavior: contain;
		scrollbar-width: thin;
		display: grid;
		gap: 2px;
		animation: unfold 200ms var(--ease) backwards;
	}

	.option {
		display: flex;
		align-items: center;
		gap: 9px;
		width: 100%;
		min-height: 34px;
		padding: 6px 11px;
		border: none;
		border-radius: var(--pop-row-radius);
		background: none;
		color: var(--text-dim);
		font-size: 0.86rem;
		text-align: left;
		cursor: pointer;
		white-space: nowrap;
	}

	/* The row under the pointer or the keyboard. A touch screen has neither:
	   a row the list slid under the finger as it opened stayed lit. */
	@media (hover: hover) {
		.option.cursor {
			background: var(--bg-hover);
			color: var(--text);
		}
	}

	.option.on {
		background: var(--accent-soft);
		color: var(--text);
		font-weight: 600;
	}

	.rule {
		height: 1px;
		margin: 4px 8px;
		background: var(--line);
	}

	/* Floating: a menu over the page, as tall as its rows up to what the
	   screen has room for (dropFrom), the chosen row ticked. */
	.layer {
		position: relative;
		z-index: var(--layer-popup);
	}

	.menu {
		position: fixed;
		top: 0;
		left: 0;
		width: max-content;
		min-width: 0;
		max-height: 440px;
		padding: var(--pop-pad);
		border-radius: var(--pop-radius);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--pop-shadow);
		animation: drop 160ms var(--ease) backwards;
	}

	.menu:global([data-up='true']) {
		animation-name: rise;
	}

	.menu .option.on {
		background: none;
		color: var(--text);
	}

	.tick {
		flex: none;
		display: inline-flex;
		width: 15px;
		margin-left: 6px;
		color: var(--accent);
	}

	.text {
		flex: 1;
		display: flex;
		flex-direction: column;
		gap: 1px;
		min-width: 0;
	}

	.count {
		flex: none;
		color: var(--text-faint);
		font-size: 0.78rem;
		font-weight: 500;
		font-variant-numeric: tabular-nums;
	}

	.on .count {
		color: var(--text);
	}

	small {
		font-size: 0.74rem;
		color: var(--text-faint);
		font-weight: 400;
	}

	@media (max-width: 760px) {
		.option {
			min-height: 40px;
		}

		.list:not(.menu) {
			max-height: calc(6.5 * 42px);
		}
	}

	@keyframes drop {
		from {
			opacity: 0;
			translate: 0 -6px;
		}
	}

	@keyframes rise {
		from {
			opacity: 0;
			translate: 0 6px;
		}
	}

	@keyframes unfold {
		from {
			opacity: 0;
			translate: 0 -4px;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.list,
		.menu {
			animation: none;
		}
	}
</style>
