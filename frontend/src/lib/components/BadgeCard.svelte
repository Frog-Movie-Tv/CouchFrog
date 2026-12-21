<script lang="ts">
	import { goto } from '$app/navigation';
	import { browser } from '$app/env';
	import { inbox } from '#lib/inbox.svelte';
	import { session } from '#lib/session.svelte';
	import Icon from './Icon.svelte';

	/*
	 * A badge just given, as an achievement: the badge itself over a turning
	 * light, its name and its line, rising from the foot of the screen where
	 * toasts come (the top is the update note's, which a release that brings
	 * badges shows at the same moment). Each
	 * is shown once on this browser (`frog.badge.shown.{username}`); it stays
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
	const eyebrow = $derived(
		(p.up ?? 0) > 0 ? (many ? 'Badges up' : 'Badge up') : many ? 'Badges earned' : 'Badge earned'
	);
	const name = $derived(many ? `${p.count} new badges` : (p.name ?? 'A new badge'));
	const line = $derived(many ? (p.names ?? []).join(', ') : (p.body ?? ''));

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
					<span class="rays"></span>
					{#if p.picture}
						<img src={p.picture} alt="" />
					{:else}
						<span class="plain"><Icon name="crown" size={30} filled /></span>
					{/if}
					<span class="shine"></span>
				</span>
				<span class="words">
					<span class="eyebrow">{eyebrow}</span>
					<strong>{name}</strong>
					{#if line}<span class="line">{line}</span>{/if}
				</span>
			</button>
			<button class="close" aria-label="Dismiss" onclick={() => (open = false)}>
				<Icon name="x" size={14} />
			</button>
			<span class="time" style:--show="{SHOW_MS}ms" aria-hidden="true"></span>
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
		width: min(420px, calc(100vw - 24px));
		pointer-events: none;
	}

	.card {
		position: relative;
		pointer-events: auto;
		display: flex;
		align-items: center;
		overflow: hidden;
		border-radius: var(--radius-lg, 22px);
		border: 1px solid color-mix(in srgb, #f6c453 45%, var(--line-strong));
		background:
			radial-gradient(120% 140% at 0% 50%, rgb(246 196 83 / 0.22), transparent 55%), var(--bg-float);
		backdrop-filter: var(--frost);
		box-shadow:
			0 18px 50px -18px rgb(0 0 0 / 0.7),
			0 0 0 1px rgb(255 255 255 / 0.04) inset;
		animation: card-in 520ms cubic-bezier(0.2, 0.9, 0.25, 1.2) backwards;
	}

	.body {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 12px 8px 14px 12px;
		border: 0;
		background: none;
		color: inherit;
		text-align: left;
		cursor: pointer;
	}

	.art {
		position: relative;
		flex: none;
		display: grid;
		place-items: center;
		width: 72px;
		height: 72px;
	}

	.rays {
		position: absolute;
		inset: -14px;
		border-radius: 50%;
		background: repeating-conic-gradient(
			from 0deg,
			rgb(246 196 83 / 0.35) 0deg 8deg,
			transparent 8deg 22deg
		);
		mask-image: radial-gradient(circle, #000 30%, transparent 70%);
		animation: turn 9s linear infinite;
	}

	.art img,
	.plain {
		position: relative;
		width: 64px;
		height: 64px;
		object-fit: contain;
		filter: drop-shadow(0 6px 14px rgb(0 0 0 / 0.55));
		animation: pop 700ms cubic-bezier(0.2, 0.9, 0.25, 1.35) 120ms backwards;
	}

	.plain {
		display: grid;
		place-items: center;
		border-radius: 50%;
		background: radial-gradient(circle at 35% 30%, #ffe08a, #c58a19);
		color: #3a2500;
	}

	/* One sweep of light across the badge as it lands. */
	.shine {
		position: absolute;
		inset: 4px;
		border-radius: 50%;
		overflow: hidden;
		background: linear-gradient(
			115deg,
			transparent 35%,
			rgb(255 255 255 / 0.55) 50%,
			transparent 65%
		);
		background-size: 250% 100%;
		background-position: 120% 0;
		animation: sweep 1100ms ease-out 500ms both;
		mix-blend-mode: overlay;
	}

	.words {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}

	.eyebrow {
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: #f6c453;
	}

	.words strong {
		font-size: 1.02rem;
		line-height: 1.25;
	}

	.line {
		font-size: 0.84rem;
		color: var(--text-dim);
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	.close {
		align-self: flex-start;
		flex: none;
		display: grid;
		place-items: center;
		width: 32px;
		height: 32px;
		margin: 8px 8px 0 0;
		border: 0;
		border-radius: 50%;
		background: none;
		color: var(--text-dim);
		cursor: pointer;
	}

	.close:hover {
		background: var(--bg-elev-2);
		color: var(--text);
	}

	/* How long it stays, as a thin gold line running out. */
	.time {
		position: absolute;
		left: 0;
		bottom: 0;
		height: 2px;
		width: 100%;
		background: #f6c453;
		transform-origin: left;
		animation: run-out var(--show) linear both;
		opacity: 0.7;
	}

	@keyframes card-in {
		from {
			opacity: 0;
			transform: translateY(24px) scale(0.96);
		}
	}

	@keyframes pop {
		from {
			opacity: 0;
			transform: scale(0.3) rotate(-25deg);
		}
	}

	@keyframes turn {
		to {
			transform: rotate(1turn);
		}
	}

	@keyframes sweep {
		to {
			background-position: -120% 0;
		}
	}

	@keyframes run-out {
		to {
			transform: scaleX(0);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.card,
		.rays,
		.art img,
		.plain,
		.shine {
			animation: none;
		}

		.shine {
			display: none;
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
