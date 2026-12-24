<script lang="ts">
	import { fly } from 'svelte/transition';
	import Icon from './Icon.svelte';
	import Mascot from './Mascot.svelte';
	import { toasts, type Toast } from '#lib/toast.svelte';

	async function act(toast: Toast, action = toast.action) {
		toasts.dismiss(toast.id);
		await action?.run();
	}

	// How tall the stack stands, for what shares its place (BadgeCard): a
	// celebration drawn over a toast kept Undo from being pressed.
	let tall = $state(0);

	/** The newest two, newest on top: a stack never stands taller than that. */
	const shown = $derived(toasts.items.slice(-2).reverse());
	/** What waits under them, still timing out on its own. */
	const more = $derived(Math.max(0, toasts.items.length - 2));
	$effect(() => {
		document.documentElement.style.setProperty('--toasts-tall', tall ? `${tall + 8}px` : '0px');
	});
</script>

<div class="stack" role="region" aria-label="Notifications" bind:clientHeight={tall}>
	{#each shown as toast, i (toast.id)}
		<div
			class="toast"
			class:cheer={toast.cheer}
			data-tone={toast.tone}
			transition:fly={{ y: 14, duration: 180 }}
		>
			{#if toast.cheer}<span class="pip"><Mascot pose="happy" size={52} /></span>{/if}
			<span class="message"
				>{toast.message}{#if toast.count}<b class="times"> ×{toast.count}</b>{/if}</span
			>
			{#if i === 1 && more}<span class="more" aria-label="{more} more">+{more}</span>{/if}

			{#if toast.also}
				<button class="action" onclick={() => act(toast, toast.also)}>{toast.also.label}</button>
			{/if}
			{#if toast.action}
				<button class="action" onclick={() => act(toast)}>
					<Icon name="undo" size={14} />
					{toast.action.label}
				</button>
			{/if}

			<button class="close" aria-label="Dismiss" onclick={() => toasts.dismiss(toast.id)}>
				<Icon name="x" size={14} />
			</button>
		</div>
	{/each}
</div>

<style>
	.stack {
		position: fixed;
		left: 50%;
		bottom: calc(18px + env(safe-area-inset-bottom) + var(--toast-lift, 0px));
		transform: translateX(-50%);
		display: flex;
		flex-direction: column;
		gap: 8px;
		/* Over every sheet and dialog (they stop at 301), so an Undo offered
		   inside the watch order is seen; under a pop-up's 320. */
		z-index: 310;
		pointer-events: none;
		width: min(440px, calc(100vw - 28px));
	}

	.toast {
		pointer-events: auto;
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 9px 9px 9px 14px;
		border-radius: var(--pop-radius);
		border: 1px solid var(--line-strong);
		background: var(--bg-float);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--pop-shadow);
		font-size: 0.86rem;
	}

	.toast[data-tone='error'] {
		border-color: color-mix(in srgb, var(--bad) 55%, transparent);
		background: color-mix(in srgb, var(--bad) 16%, var(--bg-float));
	}

	/* Pip jumps out over the toast's top edge. */
	.toast.cheer {
		padding-left: 8px;
	}

	.pip {
		flex: none;
		display: block;
		margin: -22px 0 -6px;
	}

	.message {
		flex: 1;
		min-width: 0;
	}

	.times {
		color: var(--text-faint);
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}

	.more {
		flex: none;
		padding: 2px 7px;
		border-radius: var(--pop-row-radius);
		background: var(--bg-hover);
		color: var(--text-dim);
		font-size: 0.72rem;
		font-weight: 600;
	}

	.action {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 5px 10px;
		border-radius: var(--pop-row-radius);
		border: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
		background: var(--accent-soft);
		color: var(--text);
		font-size: 0.78rem;
		font-weight: 650;
		cursor: pointer;
		flex: none;
	}

	.action:hover {
		background: var(--accent);
		color: var(--accent-ink);
	}

	.close {
		display: grid;
		place-items: center;
		padding: 5px;
		border: none;
		background: none;
		color: var(--text-faint);
		cursor: pointer;
		flex: none;
	}

	.close:hover {
		color: var(--text);
	}

	/* The same width the tab bar appears at, so a toast always clears it. */
	@media (max-width: 760px) {
		/* Above the tab bar, and above anything a page docks over it
		   (Search's field sets --dock-lift). */
		.stack {
			bottom: calc(78px + env(safe-area-inset-bottom) + var(--dock-lift, 0px));
		}
	}
</style>
