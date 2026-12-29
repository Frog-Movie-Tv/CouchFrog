<script lang="ts">
	import { fade, fly } from 'svelte/transition';
	import { api } from '#lib/api';
	import { plural, prettyDate } from '#lib/format';
	import { backCloses } from '#lib/layers.svelte';
	import { namesOf } from '#lib/people.svelte';
	import { portal } from '#lib/portal';
	import { toasts } from '#lib/toast.svelte';
	import type { DiaryEntry } from '#lib/types';
	import Icon from './Icon.svelte';
	import Spinner from './Spinner.svelte';

	/** Every day a film was watched, newest first, and how often without a date. */
	let {
		titleId,
		name,
		times,
		open = $bindable(false)
	}: { titleId: number; name: string; times: number; open?: boolean } = $props();

	let days = $state<DiaryEntry[] | null>(null);
	let closer: HTMLButtonElement | undefined = $state();

	// Read each time it opens, and again when a watch is added meanwhile.
	$effect(() => {
		if (!open) return;
		void times;
		const id = titleId;
		days = null;
		api
			// shortcut: the 300 newest days, the server's most; page it when a film has more
			.diary({ title_id: id, limit: 300 })
			.then((r) => {
				if (id === titleId) days = r.entries;
			})
			.catch((e) => {
				toasts.error(e);
				open = false;
			});
	});

	$effect(() => closer?.focus());

	const dated = $derived((days ?? []).reduce((n, d) => n + d.count, 0));
	/** Imports know how often, not always when. */
	const loose = $derived(Math.max(0, times - dated));

	function close() {
		open = false;
	}

	backCloses(() => open, close);
</script>

<svelte:window
	onkeydown={(e) => {
		if (open && e.key === 'Escape') {
			e.preventDefault();
			close();
		}
	}}
/>

{#if open}
	<div use:portal class="layer">
		<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
		<div class="scrim" transition:fade={{ duration: 120 }} onclick={close}></div>
		<div
			class="dialog"
			role="dialog"
			aria-modal="true"
			aria-labelledby="history-title"
			transition:fly={{ y: 16, duration: 180 }}
		>
			<button bind:this={closer} class="btn ghost small close" aria-label="Close" onclick={close}>
				<Icon name="x" size={16} />
			</button>
			<h2 id="history-title">Watch history</h2>
			<p class="muted">{name} · {plural(times, 'time')}</p>

			{#if days === null}
				<Spinner label="Reading your diary" />
			{:else}
				<ul>
					{#each days as entry (entry.day)}
						<li>
							<strong>{prettyDate(entry.day)}</strong>
							<span class="faint">
								{#if entry.count > 1}{plural(entry.count, 'time')}{/if}
								{#if entry.with?.length}with {namesOf(entry.with)}{/if}
							</span>
						</li>
					{/each}
					{#if loose}
						<li>
							<strong>Without a date</strong>
							<span class="faint">{plural(loose, 'time')}</span>
						</li>
					{/if}
				</ul>
			{/if}
		</div>
	</div>
{/if}

<style>
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 95;
		background: rgba(0, 0, 0, 0.55);
	}

	.dialog {
		position: fixed;
		z-index: 96;
		left: 50%;
		top: 50%;
		transform: translate(-50%, -50%);
		width: min(400px, calc(100vw - 28px));
		max-height: calc(100dvh - 40px);
		overflow-y: auto;
		padding: 22px;
		border-radius: var(--radius-lg);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-3);
	}

	h2 {
		padding-right: 44px;
		font-size: 1.2rem;
	}

	.muted {
		margin-top: 4px;
		font-size: 0.86rem;
	}

	ul {
		margin: 16px 0 0;
		padding: 0;
		list-style: none;
	}

	li {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 16px;
		padding: 11px 0;
		border-top: 1px solid var(--line);
		font-size: 0.92rem;
	}

	li strong {
		flex: none;
		font-weight: 600;
	}

	li .faint {
		min-width: 0;
		text-align: right;
		font-size: 0.82rem;
	}

	.close {
		position: absolute;
		top: 12px;
		right: 12px;
	}

	/* A phone gets a sheet along the bottom, in reach of a thumb. */
	@media (max-width: 600px) {
		.dialog {
			top: auto;
			bottom: 0;
			transform: translateX(-50%);
			width: 100vw;
			max-height: 88dvh;
			padding: 26px 20px calc(20px + env(safe-area-inset-bottom));
			border-radius: 20px 20px 0 0;
		}
	}
</style>
