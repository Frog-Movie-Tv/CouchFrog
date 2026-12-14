<script lang="ts">
	import { api } from '#lib/api';
	import { toasts } from '#lib/toast.svelte';
	import type { LibraryItem } from '#lib/types';
	import Icon from './Icon.svelte';

	/*
	 * How far into a manga or a book: chapters read, a step either way or
	 * typed. Taps count up at once and are saved together a moment after the
	 * last one, so reading through ten chapters is ten taps and one request.
	 * A book's chapters are counted by its readers, not Open Library, so its
	 * total can be set here, for everyone reading it.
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

<div class="chapters">
	{#if total}
		<span class="bar" aria-hidden="true"><i style:width="{filled}%"></i></span>
	{/if}
	<!-- One control: a step either way, the chapter typed in the middle, and
	     for a book the total beside it, set by tapping it. -->
	<div class="stepper" role="group" aria-label="Chapters read">
		<button
			class="step"
			aria-label="One chapter fewer"
			disabled={count <= 0}
			onclick={() => set(count - 1)}
		>
			<Icon name="minus" size={16} />
		</button>
		<span class="count">
			<span class="faint">Ch.</span>
			<input
				type="number"
				inputmode="numeric"
				min="0"
				max={total ?? undefined}
				value={count}
				aria-label="Chapters read"
				onchange={(e) => set(Number(e.currentTarget.value))}
				onkeydown={(e) => {
					if (e.key === 'Enter') e.currentTarget.blur();
				}}
			/>
			{#if book && editingTotal}
				<span class="faint">of</span>
				<!-- svelte-ignore a11y_autofocus -->
				<input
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
			{:else if total}<span class="faint">of {total}</span>{/if}
		</span>
		<button
			class="step"
			aria-label="One more chapter"
			disabled={total !== null && count >= total}
			onclick={() => set(count + 1)}
		>
			<Icon name="plus" size={16} />
		</button>
	</div>
</div>

<style>
	.chapters {
		display: flex;
		flex-direction: column;
		gap: 10px;
		max-width: 420px;
	}

	.bar {
		display: block;
		height: 4px;
		border-radius: var(--radius-pill);
		background: color-mix(in srgb, var(--text) 14%, transparent);
		overflow: hidden;
	}

	.bar i {
		display: block;
		height: 100%;
		background: var(--accent);
		transition: width 260ms var(--ease);
	}

	.stepper {
		display: inline-flex;
		align-items: stretch;
		align-self: flex-start;
		height: 40px;
		border: 1px solid var(--line);
		border-radius: var(--radius-pill);
		background: var(--bg-elev);
		background-image: var(--grain);
		overflow: hidden;
	}

	.step {
		display: grid;
		place-items: center;
		width: 42px;
		border: none;
		background: none;
		color: var(--text);
		cursor: pointer;
		transition: background-color var(--fast) var(--ease);
	}

	.step:hover:not(:disabled) {
		background: color-mix(in srgb, var(--text) 8%, transparent);
	}

	.step:disabled {
		color: var(--text-faint);
		cursor: default;
	}

	.count {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		padding-inline: 10px;
		border-inline: 1px solid var(--line);
		font-size: 0.9rem;
		font-variant-numeric: tabular-nums;
	}

	.count input {
		width: 3.4em;
		padding: 3px 2px;
		border: none;
		border-radius: var(--radius-sm);
		background: none;
		color: var(--text);
		font: inherit;
		font-weight: 700;
		text-align: center;
		-moz-appearance: textfield;
		appearance: textfield;
	}

	.count input:focus-visible {
		outline: 2px solid var(--accent);
	}

	.count input::-webkit-inner-spin-button,
	.count input::-webkit-outer-spin-button {
		-webkit-appearance: none;
		margin: 0;
	}

	/* A book's total, which its readers set: reads as words, opens on a tap. */
	.total {
		padding: 3px 4px;
		border: none;
		border-bottom: 1px dotted var(--text-faint);
		background: none;
		color: var(--text-dim);
		font: inherit;
		cursor: pointer;
	}

	.total:hover {
		color: var(--text);
	}

	@media (prefers-reduced-motion: reduce) {
		.bar i {
			transition: none;
		}
	}
</style>
