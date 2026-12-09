<script lang="ts">
	/**
	 * The sheet that opens when something is done signed out. Once the
	 * visitor is in, what they clicked goes ahead (`lib/sign-in.svelte.ts`);
	 * closing it gives up on that one thing and leaves them where they were.
	 */
	import { NAME } from '#lib/brand';
	import { backCloses } from '#lib/layers.svelte';
	import { session } from '#lib/session.svelte';
	import { settings } from '#lib/settings.svelte';
	import { signIn } from '#lib/sign-in.svelte';
	import AuthForm, { type FormMode } from './AuthForm.svelte';
	import Icon from './Icon.svelte';
	import Mascot from './Mascot.svelte';

	backCloses(
		() => signIn.open,
		() => signIn.cancel()
	);

	async function done(_: FormMode) {
		// Their settings first, so whatever goes ahead uses their choices.
		await settings.load().catch(() => {});
		if (session.status?.hold) signIn.hold();
		else signIn.done();
	}

	function key(event: KeyboardEvent) {
		if (event.key === 'Escape' && signIn.open) signIn.cancel();
	}
</script>

<svelte:window onkeydown={key} />

{#if signIn.open}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="scrim" onclick={() => signIn.cancel()}></div>
	<div class="card sheet" role="dialog" aria-modal="true" aria-labelledby="sign-in-title">
		<button class="btn ghost small close" aria-label="Close" onclick={() => signIn.cancel()}>
			<Icon name="x" size={16} />
		</button>
		<div class="head">
			<Mascot pose="wave" size={72} />
			<h2 id="sign-in-title">
				{signIn.mode === 'up' ? `Join ${NAME}` : `Sign in to ${NAME}`}
			</h2>
			<p class="muted">
				{signIn.mode === 'up'
					? 'Make an account and it is done.'
					: 'Sign in and it is done. Nothing you picked is lost.'}
			</p>
		</div>
		{#key signIn.mode}
			<AuthForm mode={signIn.mode} onDone={done} onSwitch={(to) => (signIn.mode = to)} />
		{/key}
	</div>
{/if}

<style>
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 300;
		background: rgb(0 0 0 / 0.5);
		animation: fade 160ms var(--ease) backwards;
	}

	.sheet {
		position: fixed;
		z-index: 301;
		top: 50%;
		left: 50%;
		transform: translate(-50%, -50%);
		width: min(400px, calc(100vw - 32px));
		max-height: calc(100dvh - 48px);
		overflow-y: auto;
		display: grid;
		gap: 16px;
		padding: 26px;
		background: var(--bg-float);
		animation: open 220ms var(--spring) backwards;
	}

	.head {
		display: grid;
		justify-items: center;
		gap: 6px;
		text-align: center;
	}

	.head h2 {
		margin: 4px 0 0;
		font-size: 1.25rem;
	}

	.head p {
		margin: 0;
		font-size: 0.86rem;
	}

	.close {
		position: absolute;
		top: 10px;
		right: 10px;
	}

	@keyframes open {
		from {
			opacity: 0;
			transform: translate(-50%, -48%) scale(0.96);
		}
	}

	@keyframes fade {
		from {
			opacity: 0;
		}
	}

	@media (max-width: 760px) {
		.sheet {
			top: auto;
			bottom: 0;
			left: 0;
			transform: none;
			width: 100%;
			max-height: 92dvh;
			border-radius: var(--radius) var(--radius) 0 0;
			padding: 22px 18px calc(18px + env(safe-area-inset-bottom));
			animation-name: rise;
		}

		@keyframes rise {
			from {
				transform: translateY(24px);
				opacity: 0;
			}
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.sheet,
		.scrim {
			animation: none;
		}
	}
</style>
