<script lang="ts">
	import { NAME, TONE, pageTitle, wordParts } from '#lib/brand';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import AuthForm, { type FormMode } from '#lib/components/AuthForm.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Mascot from '#lib/components/Mascot.svelte';
	import { session } from '#lib/session.svelte';

	/** Sign-in and sign-up share this screen; /signup opens it on the second. */
	let { up = false }: { up?: boolean } = $props();

	const setup = $derived(session.needsSetup);
	/** The name as the logo writes it: its second half in the frog's green. */
	const [first, wordSecond] = wordParts(NAME);
	const second = TONE === 'two' ? wordSecond : '';
	const plain = TONE === 'two' ? '' : wordSecond;
	const mode = $derived<FormMode>(setup ? 'setup' : up ? 'up' : 'in');
	const next = $derived.by(() => {
		const asked = page.url.searchParams.get('next') ?? '/';
		return asked.startsWith('/') && !asked.startsWith('//') ? asked : '/';
	});
	const keep = $derived(next === '/' ? '' : `?next=${encodeURIComponent(next)}`);

	// An account that was just created has nothing in it, so it goes straight
	// to the welcome. Waiting for Home to load and decide shows an empty page
	// first, which is the one thing the welcome exists to avoid. The route
	// guard may get there first.
	function done(how: FormMode) {
		const to = how === 'in' ? next : `/welcome${keep}`;
		void goto(to, { replaceState: true }).catch(() => {});
	}

	function swap(to: 'in' | 'up') {
		void goto(`${to === 'up' ? '/signup' : '/login'}${keep}`, { replaceState: true });
	}
</script>

<svelte:head>
	<title>{pageTitle(setup ? 'Set up' : up ? 'Sign up' : 'Sign in')}</title>
</svelte:head>

<div class="screen">
	{#if !setup}
		<a class="home btn" href="/"><Icon name="chevron-left" size={16} /> Home</a>
	{/if}
	<div class="card panel">
		<div class="head">
			<a class="mark" href="/" aria-label="{NAME}, front page"><Mascot pose="wave" size={112} /></a>
			<h1 class="wordmark">
				{setup ? 'Set up ' : up ? 'Join ' : ''}{first}{plain}{#if second}<span class="frog"
						>{second}</span
					>{/if}
			</h1>
			{#if setup}
				<p class="muted">Choose the account you will sign in with.</p>
			{/if}
		</div>

		{#if session.offline}
			<p class="notice">Cannot reach the server.</p>
		{/if}

		{#key mode}
			<AuthForm {mode} onDone={done} onSwitch={setup ? undefined : swap} />
		{/key}
	</div>
</div>

<style>
	.screen {
		min-height: 100dvh;
		display: grid;
		place-items: center;
		padding: 24px;
		position: relative;
		overflow: hidden;
	}

	/* A way back to the front page for anyone who came here to look around. */
	.home {
		position: absolute;
		top: max(16px, env(safe-area-inset-top));
		left: 16px;
		z-index: 1;
		display: inline-flex;
		align-items: center;
		gap: 4px;
		padding-left: 12px;
	}

	.panel {
		position: relative;
		width: min(100%, 390px);
		padding: 30px;
		display: flex;
		flex-direction: column;
		gap: 16px;
	}

	.head {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 8px;
		margin-bottom: 4px;
		text-align: center;
	}

	/* Pip says hello from the middle, sat a little into the card's top edge. */
	.mark {
		display: block;
		margin: -18px auto 0;
		filter: drop-shadow(0 10px 20px color-mix(in srgb, var(--accent) 30%, transparent));
	}

	h1 {
		font-size: 1.6rem;
	}

	.frog {
		color: var(--brand-frog);
	}

	.head p {
		font-size: 0.86rem;
	}

	.notice {
		padding: 10px 13px;
		border-radius: var(--radius-sm);
		background: var(--bg-elev-2);
		border: 1px solid var(--line-strong);
		font-size: 0.84rem;
	}
</style>
