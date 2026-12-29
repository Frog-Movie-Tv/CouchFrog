<script lang="ts">
	/** Home's rows, arranged where you see them move. */
	import { backCloses } from '#lib/layers.svelte';
	import { fade, fly } from 'svelte/transition';
	import HomeOrder from './HomeOrder.svelte';

	let { onclose }: { onclose: () => void } = $props();

	let dialog: HTMLElement | undefined = $state();
	$effect(() => dialog?.focus());

	// Open for as long as it is shown; Back closes it.
	backCloses(
		() => true,
		() => onclose()
	);
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && onclose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" transition:fade={{ duration: 120 }} onclick={onclose}></div>

<div
	class="dialog"
	role="dialog"
	aria-modal="true"
	aria-labelledby="edit-home-title"
	tabindex="-1"
	bind:this={dialog}
	transition:fly={{ y: 16, duration: 180 }}
>
	<header>
		<h2 id="edit-home-title">Edit Home</h2>
		<button class="btn primary small" onclick={onclose}>Done</button>
	</header>
	<HomeOrder />
</div>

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
		width: min(460px, calc(100vw - 28px));
		max-height: 88dvh;
		overflow-y: auto;
		overscroll-behavior: contain;
		padding: 22px;
		border-radius: var(--radius-lg);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-3);
		outline: none;
	}

	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		margin-bottom: 16px;
	}

	h2 {
		font-size: 1.2rem;
	}

	/* A phone gets a sheet along the bottom, in reach of a thumb. */
	@media (max-width: 600px) {
		.dialog {
			top: auto;
			bottom: 0;
			transform: translateX(-50%);
			width: 100vw;
			padding: 22px 20px calc(20px + env(safe-area-inset-bottom));
			border-radius: 20px 20px 0 0;
		}
	}
</style>
