<script lang="ts">
	import { backCloses } from '#lib/layers.svelte';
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
	}

	let { value, options, onchange, label, compact = false, full = false }: Props = $props();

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

	const current = $derived(options.find((o) => o.value === value) ?? options[0]);

	function toggle() {
		open = !open;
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

	/**
	 * The list opens in place, under its field, and pushes what follows down:
	 * nothing it sits in can cut it off, and inside a sheet it scrolls with the
	 * sheet. It is about six rows tall and scrolls inside past that, opened
	 * where the chosen row is.
	 */
	function opened(node: HTMLUListElement) {
		const chosen = node.querySelector<HTMLElement>('[aria-selected="true"]');
		if (chosen) node.scrollTop = chosen.offsetTop - node.clientHeight / 2 + chosen.offsetHeight / 2;
		// A field near the foot of the screen brings its list into view.
		requestAnimationFrame(() => node.scrollIntoView({ block: 'nearest', behavior: 'smooth' }));
	}

	/** The row under the keyboard stays in sight as it moves. */
	$effect(() => {
		if (!open || !list) return;
		list.children[cursor]?.scrollIntoView({ block: 'nearest' });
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
			cursor = (cursor + 1) % options.length;
		} else if (event.key === 'ArrowUp') {
			event.preventDefault();
			cursor = (cursor - 1 + options.length) % options.length;
		} else if (event.key === 'Enter' || event.key === ' ') {
			event.preventDefault();
			pick(options[cursor]);
		} else if (event.key === 'Tab') {
			open = false;
		}
	}
</script>

<svelte:window
	onclick={(e) => {
		if (open && root && !root.contains(e.target as Node)) open = false;
	}}
/>

<div class="select" class:compact class:full class:open bind:this={root}>
	<button
		type="button"
		class="trigger"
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
			>{/if}
		<span class="current">{current?.label ?? ''}</span>
		<span class="arrow"><Icon name="chevron-down" size={15} /></span>
	</button>

	{#if open}
		<ul
			class="list"
			bind:this={list}
			use:opened
			role="listbox"
			aria-label={label}
			tabindex="-1"
			onkeydown={onKey}
		>
			{#each options as option, i (option.value)}
				<li>
					<button
						type="button"
						class="option"
						class:on={option.value === value}
						class:cursor={i === cursor}
						role="option"
						aria-selected={option.value === value}
						onmouseenter={() => (cursor = i)}
						onclick={() => pick(option)}
					>
						{#if option.icon}<span class="tone" style:color={option.tone}
								><Icon name={option.icon} size={16} /></span
							>{/if}
						<span class="text">
							{option.label}
							{#if option.hint}<small>{option.hint}</small>{/if}
						</span>
						{#if option.count != null}<span class="count">{option.count.toLocaleString()}</span
							>{/if}
					</button>
				</li>
			{/each}
		</ul>
	{/if}
</div>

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
	.open .trigger {
		border-color: var(--accent);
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

	/* About six rows, then it scrolls; the half row at its foot says there is more. */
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
		border-radius: var(--radius-sm);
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

		.list {
			max-height: calc(6.5 * 42px);
		}
	}

	@keyframes unfold {
		from {
			opacity: 0;
			translate: 0 -4px;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.list {
			animation: none;
		}
	}
</style>
