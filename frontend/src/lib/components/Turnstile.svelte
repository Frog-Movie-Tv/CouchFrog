<script lang="ts" module>
	/**
	 * Cloudflare Turnstile: the check that a sign-up or sign-in is a person.
	 * Free, no cookie and no puzzle for most people. Its script is the one
	 * thing fetched from another site, and only on these forms, only when the
	 * server names a site key (`TURNSTILE_SITE_KEY`); without one the forms
	 * ask nothing and the server checks nothing.
	 */
	interface TurnstileApi {
		render(
			el: HTMLElement,
			options: {
				sitekey: string;
				theme?: 'auto' | 'light' | 'dark';
				callback: (token: string) => void;
				'expired-callback': () => void;
				'error-callback': () => void;
			}
		): string;
		reset(id: string): void;
		remove(id: string): void;
	}

	const SCRIPT = 'https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit';
	let loading: Promise<TurnstileApi> | null = null;

	function load(): Promise<TurnstileApi> {
		const w = window as unknown as { turnstile?: TurnstileApi };
		if (w.turnstile) return Promise.resolve(w.turnstile);
		loading ??= new Promise((resolve, reject) => {
			const tag = document.createElement('script');
			tag.src = SCRIPT;
			tag.async = true;
			tag.onload = () => (w.turnstile ? resolve(w.turnstile) : reject(new Error('no turnstile')));
			tag.onerror = () => {
				loading = null;
				reject(new Error('Could not load the check'));
			};
			document.head.append(tag);
		});
		return loading;
	}
</script>

<script lang="ts">
	let {
		sitekey,
		// eslint-disable-next-line no-useless-assignment -- a bindable's default, read by the parent
		token = $bindable('')
	}: {
		sitekey: string;
		/** Empty until the check passes, and again once it runs out. */
		token?: string;
	} = $props();

	let box = $state<HTMLElement>();
	let failed = $state(false);
	let widget: string | null = null;
	let turnstile: TurnstileApi | null = null;

	$effect(() => {
		if (!box) return;
		let gone = false;
		load()
			.then((t) => {
				if (gone || !box) return;
				turnstile = t;
				widget = t.render(box, {
					sitekey,
					theme: 'auto',
					callback: (value) => (token = value),
					'expired-callback': () => (token = ''),
					'error-callback': () => (token = '')
				});
			})
			.catch(() => (failed = true));
		return () => {
			gone = true;
			if (widget && turnstile) turnstile.remove(widget);
			widget = null;
		};
	});

	/** A token is good once; after a refused try the form asks for a new one. */
	export function reset() {
		token = '';
		if (widget && turnstile) turnstile.reset(widget);
	}
</script>

<div class="turnstile" bind:this={box}></div>
{#if failed}
	<p class="faint">The check could not load. Reload the page and try again.</p>
{/if}

<style>
	.turnstile {
		min-height: 65px;
		display: flex;
		justify-content: center;
	}

	.turnstile:empty {
		min-height: 0;
	}

	p {
		margin: 0;
		font-size: 0.8rem;
		text-align: center;
	}
</style>
