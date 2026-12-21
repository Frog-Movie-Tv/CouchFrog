<script lang="ts">
	import { api } from '#lib/api';
	import { toasts } from '#lib/toast.svelte';
	import type { LibraryItem } from '#lib/types';

	/*
	 * How far into a manga or a book, as a panel: the chapter you are on,
	 * typed over to change it, how many there are and a bar of the way
	 * through. The step forward is the page's filled button ("Chapter 13
	 * read"); a typed count is saved a moment after the last key, so a few
	 * corrections are one request. A book's chapters are counted by its
	 * readers, not Open Library, so its total can be set here, for everyone
	 * reading it.
	 */

	interface Props {
		item: LibraryItem;
		onchange: (item: LibraryItem) => void;
	}

	let { item, onchange }: Props = $props();

	/** What the counter shows, ahead of the server while taps are waiting. */
	let count = $state(0);
	let pending = 0;
	$effect(() => {
		if (!pending) count = item.watched_episodes;
	});

	const total = $derived(item.total_episodes > 0 ? item.total_episodes : null);
	const filled = $derived(total ? Math.min(100, (count / total) * 100) : 0);

	let timer: ReturnType<typeof setTimeout> | undefined;

	function set(next: number) {
		const held = Math.max(0, Math.min(total ?? Number.MAX_SAFE_INTEGER, Math.round(next)));
		if (!Number.isFinite(held) || held === count) return;
		count = held;
		pending += 1;
		clearTimeout(timer);
		timer = setTimeout(save, 450);
	}

	const book = $derived(item.kind === 'book');
	/** What one step is called: a comic is read by the issue. */
	const part = $derived(item.kind === 'comic' ? 'Issue' : 'Chapter');
	let editingTotal = $state(false);

	async function setTotal(raw: string) {
		if (!editingTotal) return;
		editingTotal = false;
		const n = raw.trim() === '' ? null : Math.round(Number(raw));
		if (n !== null && (!Number.isFinite(n) || n < 1)) return;
		if (n === (total ?? null)) return;
		try {
			await api.setChapters(item.id, n);
			onchange((await api.title(item.id)).item);
		} catch (e) {
			toasts.error(e);
		}
	}

	async function save() {
		const sent = count;
		try {
			const { item: updated } = await api.track(item.id, { progress: sent });
			pending = 0;
			onchange(updated);
		} catch (e) {
			pending = 0;
			count = item.watched_episodes;
			toasts.error(e);
		}
	}
</script>

<div class="chapters card">
	<div class="line">
		<!-- The chapter reads as words; its number is a field, and for a book
		     the total beside it is set by tapping it. -->
		<span class="count" role="group" aria-label="{part}s read">
			<span>{part}</span>
			<input
				type="number"
				inputmode="numeric"
				min="0"
				max={total ?? undefined}
				value={count}
				style:width="{String(count).length + 0.6}ch"
				aria-label="{part}s read"
				onchange={(e) => set(Number(e.currentTarget.value))}
				onkeydown={(e) => {
					if (e.key === 'Enter') e.currentTarget.blur();
				}}
			/>
			{#if book && editingTotal}
				<span>of</span>
				<!-- svelte-ignore a11y_autofocus -->
				<input
					class="total-field"
					type="number"
					inputmode="numeric"
					min="1"
					max="2000"
					value={total ?? ''}
					autofocus
					aria-label="Chapters in the book"
					onblur={(e) => setTotal(e.currentTarget.value)}
					onkeydown={(e) => {
						if (e.key === 'Enter') e.currentTarget.blur();
						if (e.key === 'Escape') editingTotal = false;
					}}
				/>
			{:else if book}
				<button
					class="total"
					title={total
						? 'Change how many chapters the book has'
						: 'Set how many chapters the book has'}
					onclick={() => (editingTotal = true)}
				>
					of {total ?? '?'}
				</button>
			{:else if total}<span>of {total}</span>{/if}
		</span>
		{#if total}<span class="percent">{Math.round(filled)}%</span>{/if}
	</div>
	{#if total}
		<span class="bar" aria-hidden="true"><i style:width="{filled}%"></i></span>
	{/if}
</div>

<style>
	.chapters {
		display: flex;
		flex-direction: column;
		gap: 10px;
		padding: 16px;
	}

	.line {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 12px;
	}

	.count {
		display: inline-flex;
		align-items: baseline;
		gap: 5px;
		min-width: 0;
		font-size: 1rem;
		font-weight: 600;
		line-height: 1.2;
		font-variant-numeric: tabular-nums;
	}

	.percent {
		flex: none;
		color: var(--text-dim);
		font-size: 0.875rem;
		font-variant-numeric: tabular-nums;
	}

	.bar {
		display: block;
		height: 6px;
		border-radius: 3px;
		background: var(--line-strong);
		overflow: hidden;
	}

	.bar i {
		display: block;
		height: 100%;
		border-radius: 3px;
		background: var(--accent);
		transition: width 260ms var(--ease);
	}

	/* The number is a field that reads as the words around it until it is
	   pointed at or typed in. */
	.count input {
		min-width: 1.6ch;
		padding: 0;
		border: none;
		border-bottom: 1px dotted var(--text-faint);
		border-radius: 0;
		background: none;
		color: var(--text);
		font: inherit;
		text-align: center;
		-moz-appearance: textfield;
		appearance: textfield;
	}

	.count input.total-field {
		width: 4ch;
	}

	.count input:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
		border-bottom-color: transparent;
	}

	.count input::-webkit-inner-spin-button,
	.count input::-webkit-outer-spin-button {
		-webkit-appearance: none;
		margin: 0;
	}

	/* A book's total, which its readers set: reads as words, opens on a tap. */
	.total {
		padding: 0;
		border: none;
		border-bottom: 1px dotted var(--text-faint);
		background: none;
		color: inherit;
		font: inherit;
		cursor: pointer;
	}

	.total:hover {
		color: var(--accent-tint);
	}

	@media (prefers-reduced-motion: reduce) {
		.bar i {
			transition: none;
		}
	}
</style>
