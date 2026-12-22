<script lang="ts">
	import { goto } from '$app/navigation';
	import { browser } from '$app/env';
	import { inbox } from '#lib/inbox.svelte';
	import { session } from '#lib/session.svelte';
	import Icon from './Icon.svelte';

	/*
	 * A badge just given: its picture, its name and what it was for, on the
	 * same plain card as a toast and in the same place (the top is the update
	 * note's, which a release that brings badges shows at the same moment).
	 * The badge is the only thing on it with a colour of its own. Each is
	 * shown once on this browser (`frog.badge.shown.{username}`); it stays
	 * in the bell either way. A press opens the account's Badges.
	 */

	const SHOW_MS = 7000;

	const key = $derived(`frog.badge.shown.${session.status?.username ?? ''}`);
	let shown = $state<number | null>(null);
	let open = $state(false);

	$effect(() => {
		if (!browser) return;
		shown = Number(localStorage.getItem(key)) || null;
	});

	const fresh = $derived(inbox.badge);
	$effect(() => {
		if (!fresh || !browser || fresh.id === shown) return;
		shown = fresh.id;
		localStorage.setItem(key, String(fresh.id));
		open = true;
	});

	$effect(() => {
		if (!open) return;
		const wait = setTimeout(() => (open = false), SHOW_MS);
		return () => clearTimeout(wait);
	});

	const p = $derived(fresh?.payload ?? {});
	const many = $derived((p.count ?? 1) > 1);
	const name = $derived(many ? `${p.count} new badges` : (p.name ?? 'A new badge'));
	const line = $derived(
		many
			? (p.names ?? []).join(', ')
			: ['New badge', (p.body ?? '').replace(/\.$/, '')].filter(Boolean).join(' · ')
	);

	function view() {
		open = false;
		if (p.username) void goto(`/people/${encodeURIComponent(p.username)}/badges`);
	}
</script>

{#if open && fresh}
	<div class="wrap" role="status" aria-live="polite">
		<div class="card">
			<button class="body" onclick={view}>
				<span class="art" aria-hidden="true">
					{#if p.picture}
						<img src={p.picture} alt="" />
					{:else}
						<Icon name="crown" size={24} />
					{/if}
				</span>
				<span class="words">
					<strong>{name}</strong>
					{#if line}<span class="line">{line}</span>{/if}
				</span>
			</button>
			<button class="close" aria-label="Dismiss" onclick={() => (open = false)}>
				<Icon name="x" size={14} />
			</button>
		</div>
	</div>
{/if}

<style>
	.wrap {
		position: fixed;
		z-index: 85;
		bottom: calc(
			18px + env(safe-area-inset-bottom) + var(--toast-lift, 0px) + var(--toasts-tall, 0px)
		);
		left: 50%;
		transform: translateX(-50%);
		width: min(400px, calc(100vw - 24px));
		pointer-events: none;
	}

	.card {
		pointer-events: auto;
		display: flex;
		align-items: center;
		border-radius: var(--pop-radius);
		border: 1px solid var(--line-strong);
		background: var(--bg-float);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--pop-shadow);
		animation: card-in 220ms var(--ease) backwards;
	}

	.body {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 10px 4px 10px 12px;
		border: 0;
		background: none;
		color: inherit;
		text-align: left;
		cursor: pointer;
	}

	.art {
		flex: none;
		display: grid;
		place-items: center;
		width: 44px;
		height: 44px;
		color: var(--text-dim);
	}

	.art img {
		width: 100%;
		height: 100%;
		object-fit: contain;
	}

	.words {
		display: flex;
		flex-direction: column;
		gap: 1px;
		min-width: 0;
	}

	.words strong {
		font-size: 0.94rem;
		font-weight: 600;
		line-height: 1.3;
	}

	.line {
		font-size: 0.84rem;
		line-height: 1.35;
		color: var(--text-dim);
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	.close {
		flex: none;
		display: grid;
		place-items: center;
		width: 32px;
		height: 32px;
		margin-right: 8px;
		border: 0;
		border-radius: var(--pop-row-radius);
		background: none;
		color: var(--text-dim);
		cursor: pointer;
	}

	.close:hover {
		background: var(--bg-elev-2);
		color: var(--text);
	}

	@keyframes card-in {
		from {
			opacity: 0;
			transform: translateY(14px);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.card {
			animation: none;
		}
	}

	/* Over the phone's tab bar, and over the toasts that stand there too. */
	@media (max-width: 760px) {
		.wrap {
			bottom: calc(
				78px + env(safe-area-inset-bottom) + var(--dock-lift, 0px) + var(--toasts-tall, 0px)
			);
		}
	}
</style>
