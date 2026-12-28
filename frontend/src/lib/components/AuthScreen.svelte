<script lang="ts">
	import { NAME, pageTitle } from '#lib/brand';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import AuthForm, { type FormMode } from '#lib/components/AuthForm.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Logo from '#lib/components/Logo.svelte';
	import ToneSwitch from '#lib/components/ToneSwitch.svelte';
	import { session } from '#lib/session.svelte';

	/** Sign-in and sign-up share this screen; /signup opens it on the second. */
	let { up = false }: { up?: boolean } = $props();

	const setup = $derived(session.needsSetup);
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
		<a class="home btn" href="/" aria-label="Home">
			<Icon name="chevron-left" size={18} /> <span>Home</span>
		</a>
	{/if}
	<div class="tone"><ToneSwitch /></div>
	<div class="middle">
		<div class="panel">
			<div class="head">
				<a class="mark" href="/" aria-label="{NAME}, front page"><Logo size={52} /></a>
				<h1>{setup ? `Set up ${NAME}` : up ? 'Create your account' : 'Sign in'}</h1>
				<p class="muted">
					{setup
						? 'Choose the account you will sign in with.'
						: up
							? 'Free, with no ads.'
							: 'Welcome back.'}
				</p>
			</div>

			{#if session.offline}
				<p class="notice">Cannot reach the server.</p>
			{/if}

			{#key mode}
				<AuthForm {mode} onDone={done} onSwitch={setup ? undefined : swap} />
			{/key}
		</div>
	</div>
	<!-- The layout's footer is not drawn on these screens, so the pages about
	     the site are named here, as the frame has them. -->
	<nav class="about" aria-label="About {NAME}">
		<a href="/about">About</a>
		<a href="/whats-new">What's new</a>
		<a href="/privacy">Privacy</a>
		<a href="/terms">Terms</a>
	</nav>
</div>

<style>
	.screen {
		position: relative;
		display: flex;
		flex-direction: column;
		min-height: 100dvh;
	}

	/* The panel stands in the middle of what is over the links. */
	.middle {
		flex: 1;
		display: grid;
		place-items: center;
		padding: 24px;
	}

	/* A way back to the front page for anyone who came here to look around. */
	.home {
		position: absolute;
		top: max(16px, env(safe-area-inset-top));
		left: 16px;
		z-index: 1;
		gap: 4px;
		padding-left: 12px;
	}

	.tone {
		position: absolute;
		top: max(16px, env(safe-area-inset-top));
		right: 16px;
		z-index: 1;
	}

	.panel {
		width: min(100%, 440px);
		display: flex;
		flex-direction: column;
		gap: 16px;
		padding: 32px;
		border: 1px solid color-mix(in srgb, var(--text) 8%, transparent);
		border-radius: 24px;
		background: var(--bg-elev);
	}

	.head {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 16px;
		text-align: center;
	}

	.mark {
		display: block;
		line-height: 0;
	}

	h1 {
		font-size: 1.75rem;
		line-height: 34px;
	}

	.head p {
		margin: 0;
		font-size: 0.875rem;
		line-height: 17px;
	}

	.notice {
		margin: 0;
		padding: 10px 13px;
		border-radius: var(--radius-btn);
		background: var(--bg-elev-2);
		border: 1px solid var(--line-strong);
		font-size: 0.8125rem;
	}

	.about {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 4px 21px;
		padding: 0 24px 32px;
		font-size: 0.8125rem;
		font-weight: 500;
		line-height: 16px;
	}

	.about a {
		color: var(--text-faint);
	}

	.about a:hover {
		color: var(--text);
	}

	/* A phone: no panel, the form on the page itself under a square Back,
	   from the top and not the middle, so the keyboard never covers it. */
	@media (max-width: 760px) {
		.middle {
			place-items: start stretch;
			padding: calc(env(safe-area-inset-top, 0px) + 80px) 20px 24px;
		}

		.home {
			top: calc(env(safe-area-inset-top, 0px) + 10px);
			left: 18px;
			width: var(--tap);
			min-height: var(--tap);
			padding: 0;
		}

		.home span {
			display: none;
		}

		.tone {
			top: calc(env(safe-area-inset-top, 0px) + 10px);
			right: 18px;
		}

		.panel {
			width: 100%;
			padding: 0;
			border: 0;
			background: none;
		}

		/* Terms and Privacy are named in the form; the rest is on Home. */
		.about {
			display: none;
		}
	}
</style>
