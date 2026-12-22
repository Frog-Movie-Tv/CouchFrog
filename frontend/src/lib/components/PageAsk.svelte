<script lang="ts">
	import { fade, fly } from 'svelte/transition';
	import { backCloses } from '#lib/layers.svelte';
	import { besidePress } from '#lib/onscreen';
	import { pageAsk } from '#lib/page-ask.svelte';

	/*
	 * The page you are on in a book, asked beside what was pressed: a book
	 * moves by a sitting, so its one press cannot say how far by itself.
	 */
	let field = $state<HTMLInputElement>();
	let typed = $state('');

	const pending = $derived(pageAsk.pending);
	const page = $derived(Math.round(Number(typed)));
	const good = $derived(
		typed.trim() !== '' &&
			Number.isFinite(page) &&
			page >= 0 &&
			page <= (pending?.total ?? 20_000) &&
			page !== pending?.at
	);

	$effect(() => {
		if (!pending) return;
		typed = pending.at > 0 ? String(pending.at) : '';
		queueMicrotask(() => {
			field?.focus();
			field?.select();
		});
	});

	function save(event: SubmitEvent) {
		event.preventDefault();
		if (good) pageAsk.answer(page);
	}

	backCloses(
		() => !!pending,
		() => pageAsk.answer(null)
	);
</script>

<svelte:window
	onkeydown={(e) => {
		if (pending && e.key === 'Escape') {
			e.preventDefault();
			pageAsk.answer(null);
		}
	}}
/>

{#if pending}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="scrim" transition:fade={{ duration: 120 }} onclick={() => pageAsk.answer(null)}></div>

	<div
		class="ask"
		role="dialog"
		aria-modal="true"
		aria-labelledby="page-title"
		use:besidePress
		transition:fly={{ y: 8, duration: 160 }}
	>
		<form onsubmit={save}>
			<h2 id="page-title">What page are you on?</h2>
			<p class="name">{pending.name}</p>
			<label class="field">
				<span>Page</span>
				<input
					bind:this={field}
					bind:value={typed}
					type="text"
					inputmode="numeric"
					autocomplete="off"
					aria-label="Page"
				/>
				{#if pending.total}<span class="of">of {pending.total.toLocaleString()}</span>{/if}
			</label>
			<div class="buttons">
				{#if pending.total}
					<button
						type="button"
						class="btn ghost small"
						onclick={() => pageAsk.answer(pending.total)}>Finished</button
					>
				{/if}
				<button class="btn primary small" disabled={!good}>Save</button>
			</div>
		</form>
	</div>
{/if}

<style>
	.scrim {
		position: fixed;
		inset: 0;
		z-index: var(--layer-popup-scrim);
		background: rgba(0, 0, 0, 0.36);
	}

	.ask {
		position: fixed;
		z-index: var(--layer-popup);
		inset: 0;
		margin: auto;
		width: min(280px, calc(100vw - 16px));
		height: fit-content;
		padding: 14px;
		border: 1px solid var(--line-strong);
		border-radius: var(--pop-radius);
		background: var(--bg-float);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--pop-shadow);
	}

	h2 {
		font-size: 0.95rem;
	}

	.name {
		margin-top: 3px;
		overflow: hidden;
		color: var(--text-faint);
		font-size: 0.8rem;
		white-space: nowrap;
		text-overflow: ellipsis;
	}

	.field {
		display: flex;
		align-items: center;
		gap: 10px;
		margin: 14px 0;
		font-size: 0.9rem;
	}

	/* 16 px, or a phone zooms the page in on it. */
	.field input {
		width: 84px;
		height: 40px;
		padding: 0 10px;
		border: 1px solid var(--line-strong);
		border-radius: var(--pop-row-radius);
		background: var(--bg-elev-2);
		color: var(--text);
		font: inherit;
		font-size: 1rem;
		font-variant-numeric: tabular-nums;
		text-align: center;
	}

	.field input:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}

	.of {
		color: var(--text-dim);
		font-variant-numeric: tabular-nums;
	}

	.buttons {
		display: flex;
		justify-content: flex-end;
		gap: 8px;
	}
</style>
