<script lang="ts">
	/**
	 * The link in the confirmation email. It works signed in or out, on any
	 * device: the code alone says which account it is for.
	 */
	import { NAME, pageTitle } from '#lib/brand';
	import { page } from '$app/state';
	import { api } from '#lib/api';
	import Mascot from '#lib/components/Mascot.svelte';
	import { session } from '#lib/session.svelte';

	const code = $derived(page.url.searchParams.get('code') ?? '');
	let phase = $state<'working' | 'done' | 'failed'>('working');
	let message = $state('');
	let email = $state('');

	$effect(() => {
		if (!code) {
			phase = 'failed';
			message = 'This link is missing its code. Open it from the email again.';
			return;
		}
		api
			.verifyEmail(code)
			.then(async (r) => {
				email = r.email;
				phase = 'done';
				await session.refresh();
			})
			.catch((e) => {
				phase = 'failed';
				message = e instanceof Error ? e.message : 'Something went wrong';
			});
	});
</script>

<svelte:head>
	<title>{pageTitle('Confirm your email')}</title>
</svelte:head>

<div class="screen">
	<div class="card panel">
		<Mascot pose={phase === 'failed' ? 'lost' : 'wave'} size={96} />
		{#if phase === 'working'}
			<h1>Confirming…</h1>
		{:else if phase === 'done'}
			<h1>Email confirmed</h1>
			<p class="muted">{email} is yours on {NAME}.</p>
			<a class="btn primary" href={session.authenticated ? '/' : '/login'}>
				{session.authenticated ? 'Go home' : 'Sign in'}
			</a>
		{:else}
			<h1>This link did not work</h1>
			<p class="muted">{message}</p>
			<a class="btn" href={session.authenticated ? '/settings#account' : '/login'}>
				{session.authenticated ? 'Send a new one from Settings' : 'Sign in'}
			</a>
		{/if}
	</div>
</div>

<style>
	.screen {
		min-height: 100dvh;
		display: grid;
		place-items: center;
		padding: 24px;
	}

	.panel {
		width: min(100%, 390px);
		padding: 30px;
		display: grid;
		justify-items: center;
		gap: 12px;
		text-align: center;
	}

	h1 {
		margin: 0;
		font-size: 1.4rem;
	}

	p {
		margin: 0;
	}
</style>
