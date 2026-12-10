<script lang="ts">
	/**
	 * Over every page while the account owes a confirmed email
	 * (`session.status.hold`, `signup::hold` on the server): first the address,
	 * then opening the link sent to it. It cannot be closed, since until then
	 * the server refuses anything the account asks to change. Signing out is
	 * the one other way off it.
	 */
	import { api } from '#lib/api';
	import Icon from '#lib/components/Icon.svelte';
	import { session } from '#lib/session.svelte';
	import { settings } from '#lib/settings.svelte';
	import { signIn } from '#lib/sign-in.svelte';
	import { toasts } from '#lib/toast.svelte';
	import { fade, fly } from 'svelte/transition';

	const hold = $derived(session.authenticated ? (session.status?.hold ?? null) : null);
	const waiting = $derived(hold?.email ?? null);

	let changing = $state(false);
	let email = $state('');
	let password = $state('');
	let busy = $state(false);
	let sent = $state(false);
	let input: HTMLInputElement | undefined = $state();

	const asking = $derived(hold !== null && (waiting === null || changing));

	$effect(() => {
		if (asking) input?.focus();
	});

	// What a visitor clicked before signing up goes ahead once the hold lifts,
	// and so do settings changed meanwhile.
	let wasHeld = false;
	$effect(() => {
		if (hold) wasHeld = true;
		else if (wasHeld && session.authenticated) {
			wasHeld = false;
			void settings.flush();
			signIn.done();
		}
	});

	function signOut() {
		signIn.cancel();
		void session.logout();
	}

	async function give(event: SubmitEvent) {
		event.preventDefault();
		if (!email.trim() || !password) return;
		busy = true;
		try {
			await api.setEmail(email.trim(), password);
			password = '';
			changing = false;
			sent = false;
			await session.refresh();
		} catch (e) {
			toasts.error(e);
		} finally {
			busy = false;
		}
	}

	async function resend() {
		busy = true;
		try {
			await api.resendVerification();
			sent = true;
		} catch (e) {
			toasts.error(e);
		} finally {
			busy = false;
		}
	}

	// The link is usually opened in another tab or on the phone: coming back
	// here asks the server again, so the sheet lifts by itself.
	function back() {
		if (hold && document.visibilityState === 'visible') void session.refresh();
	}
</script>

<svelte:window onfocus={back} />
<svelte:document onvisibilitychange={back} />

{#if hold}
	<div class="scrim" transition:fade={{ duration: 120 }}></div>
	<div
		class="dialog"
		role="dialog"
		aria-modal="true"
		aria-labelledby="hold-title"
		transition:fly={{ y: 16, duration: 180 }}
	>
		<span class="tile" aria-hidden="true"><Icon name="envelope" size={22} /></span>
		{#if asking}
			<form onsubmit={give}>
				<h2 id="hold-title">Add your email</h2>
				<p class="faint">
					Every account has one. It gets you back in if you forget your password, and confirms it's
					you.
				</p>
				<label class="field">
					<span>Email</span>
					<input
						bind:this={input}
						class="input"
						type="email"
						autocomplete="email"
						autocapitalize="none"
						spellcheck="false"
						bind:value={email}
						required
					/>
				</label>
				<label class="field">
					<span>Password</span>
					<input
						class="input"
						type="password"
						autocomplete="current-password"
						bind:value={password}
						required
					/>
				</label>
				<div class="actions">
					{#if changing}
						<button type="button" class="btn ghost" onclick={() => (changing = false)}
							>Cancel</button
						>
					{:else}
						<button type="button" class="btn ghost" onclick={signOut}>Sign out</button>
					{/if}
					<button class="btn primary" disabled={busy || !email.trim() || !password}>Continue</button
					>
				</div>
			</form>
		{:else}
			<h2 id="hold-title">Check your email</h2>
			<p class="faint">
				{sent ? 'Sent again. ' : ''}Open the link sent to <strong>{waiting}</strong> to carry on.
			</p>
			<div class="actions">
				<button class="btn ghost" onclick={signOut}>Sign out</button>
				<button class="btn ghost" onclick={() => ((changing = true), (email = waiting ?? ''))}
					>Change email</button
				>
				<button class="btn" disabled={busy || sent} onclick={resend}>Send again</button>
			</div>
		{/if}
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
		width: min(420px, calc(100vw - 28px));
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 14px;
		padding: 22px;
		border-radius: var(--radius-lg);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-3);
	}

	.tile {
		display: grid;
		place-items: center;
		width: 44px;
		height: 44px;
		border-radius: var(--radius);
		background: var(--bg-elev-2);
		color: var(--accent);
	}

	h2 {
		font-size: 1.2rem;
	}

	p {
		font-size: 0.92rem;
		overflow-wrap: anywhere;
	}

	p strong {
		color: var(--text);
	}

	form {
		display: flex;
		flex-direction: column;
		gap: 14px;
		width: 100%;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: 8px;
		width: 100%;
	}
</style>
