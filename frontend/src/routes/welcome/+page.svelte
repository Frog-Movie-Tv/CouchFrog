<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import ThemePreview from '#lib/components/ThemePreview.svelte';
	import { goto } from '$app/navigation';
	import { untrack } from 'svelte';
	import { api } from '#lib/api';
	import Icon from '#lib/components/Icon.svelte';
	import { session } from '#lib/session.svelte';
	import { toasts } from '#lib/toast.svelte';
	import type { ProfileVisibility } from '#lib/types';
	import { MASCOTS, THEMES, settings, type MascotName, type ThemeName } from '#lib/settings.svelte';

	let step = $state<1 | 2>(1);
	const s = $derived(settings.current);
	const name = $derived(session.status?.username ?? '');

	/**
	 * Welcomed once, on arrival: leaving by the top bar, or closing the app,
	 * counts as much as its buttons, so it never comes back. An account that
	 * was already welcomed and lands here again (an old address, or sign-in
	 * returning to where it was) goes home. Decided once its own settings are
	 * in, never on this device's copy.
	 */
	let arrived = false;
	$effect(() => {
		if (!settings.loaded || arrived) return;
		arrived = true;
		if (untrack(() => settings.current.onboarded)) {
			void goto('/', { replace: true });
			return;
		}
		settings.set('onboarded', true);
		void settings.save();
	});

	/** The ones most people choose between; Settings has them all. */
	const SEES: { value: ProfileVisibility; label: string; means: string }[] = [
		{ value: 'public', label: 'Everyone', means: 'Anyone can open your profile.' },
		{ value: 'members', label: 'Members', means: 'Anyone signed in can open it.' },
		{ value: 'followers', label: 'Followers you accept', means: 'People ask, and you decide.' },
		{ value: 'private', label: 'Only you', means: 'Nobody else can find it.' }
	];
	let visibility = $state<ProfileVisibility | null>(null);
	api
		.account()
		.then((a) => (visibility = a.visibility))
		.catch(() => {
			// Settings has it as well.
		});

	async function setVisibility(to: ProfileVisibility) {
		const before = visibility;
		visibility = to;
		try {
			await api.updateProfile({ visibility: to });
		} catch (e) {
			visibility = before;
			toasts.error(e);
		}
	}

	async function finish(to: string) {
		settings.set('onboarded', true);
		// Saved now, not after the usual short delay: closing the app straight
		// away must not bring the welcome back next time.
		await settings.save();
		await goto(to, { replace: true });
	}

	let second: HTMLElement | undefined = $state();

	/**
	 * A phone shows one step at a time, each from its top: the first is
	 * taller than its screen, and the second would otherwise open scrolled
	 * past its heading. A computer shows both, so going on brings the second
	 * into view and puts the keyboard at its heading.
	 */
	function show(next: 1 | 2) {
		step = next;
		if (next === 2 && second && getComputedStyle(second).display !== 'none') {
			second.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
			second.querySelector<HTMLElement>('h2')?.focus({ preventScroll: true });
		} else {
			window.scrollTo({ top: 0 });
		}
	}
</script>

<svelte:head>
	<title>{pageTitle('Welcome')}</title>
</svelte:head>

<div class="page welcome" data-step={step}>
	<section class="step one" aria-label="Step 1 of 2">
		<p class="count">Step 1 of 2</p>
		<h1>Welcome{name ? `, ${name}` : ''}</h1>
		<p class="lede">Bring what you have watched and read, or start from nothing.</p>

		<h2>Fill your library</h2>
		<div class="choices">
			<button class="choice" onclick={() => finish('/import')}>
				<Icon name="upload" size={24} />
				<span>
					<strong>Import from another tracker</strong>
					<small>Netflix, Trakt, Letterboxd, AniList and more.</small>
				</span>
			</button>
			<button class="choice" onclick={() => finish('/search')}>
				<Icon name="search" size={24} />
				<span>
					<strong>Search for a title</strong>
					<small>Add the first few by hand.</small>
				</span>
			</button>
		</div>

		<h2>Who sees your profile</h2>
		<div class="sees" role="radiogroup" aria-label="Who sees your profile">
			{#each SEES as choice (choice.value)}
				<button
					class="choice"
					class:on={visibility === choice.value}
					role="radio"
					aria-checked={visibility === choice.value}
					onclick={() => setVisibility(choice.value)}
				>
					<span>
						<strong>{choice.label}</strong>
						<small>{choice.means}</small>
					</span>
					{#if visibility === choice.value}<Icon name="check" size={18} />{/if}
				</button>
			{/each}
		</div>

		<div class="go">
			<button class="btn" onclick={() => finish('/')}>Skip</button>
			<button class="btn primary" onclick={() => show(2)}>
				Pick a look <Icon name="chevron-right" size={18} />
			</button>
		</div>
	</section>

	<section class="step two" aria-label="Step 2 of 2" bind:this={second}>
		<p class="count">Step 2 of 2</p>
		<h2 class="name" tabindex="-1">Pick a look</h2>
		<p class="lede">Both can be changed later in Settings.</p>

		<h3>Theme</h3>
		<div class="themes">
			{#each THEMES as t (t.id)}
				<button
					class="theme"
					class:on={s.theme === t.id}
					aria-pressed={s.theme === t.id}
					title={t.hint}
					onclick={() => settings.set('theme', t.id as ThemeName)}
				>
					<ThemePreview theme={t.id} />
					<span>{t.label}</span>
				</button>
			{/each}
		</div>

		<h3>Mascot</h3>
		<div class="mascots">
			{#each MASCOTS as m (m.id)}
				<button
					class="mascot"
					class:on={s.mascot === m.id}
					aria-pressed={s.mascot === m.id}
					title={m.hint}
					onclick={() => settings.set('mascot', m.id as MascotName)}
				>
					<img src="/mascots/{m.id}.svg" alt="" width="48" height="48" />
					<span>{m.label}</span>
				</button>
			{/each}
		</div>

		<!-- Only once this step is the one in hand: before that, Skip above
		     is the way past both. -->
		{#if step === 2}
			<div class="go">
				<button class="btn back" onclick={() => show(1)}>
					<Icon name="chevron-left" size={18} /> Back
				</button>
				<button class="btn primary" onclick={() => finish('/')}>Done</button>
			</div>
		{/if}
	</section>
</div>

<style>
	/* The frame's column: 880 wide in the middle of the page. */
	.welcome {
		max-width: calc(880px + var(--page-pad) * 2);
	}

	.step {
		display: flex;
		flex-direction: column;
		gap: 12px;
	}

	.count {
		margin: 0;
		color: var(--text-faint);
		font-size: 0.75rem;
		font-weight: 600;
		line-height: 15px;
		letter-spacing: 0.07em;
		text-transform: uppercase;
	}

	/* The step in hand is named in the accent's tint. */
	[data-step='1'] .one .count,
	[data-step='2'] .two .count {
		color: var(--accent-tint);
	}

	h1 {
		font-size: 2.5rem;
		line-height: 48px;
	}

	.lede {
		margin: 0;
		color: var(--text-dim);
		font-size: 0.9375rem;
		line-height: 18px;
	}

	h2 {
		margin-top: 12px;
		font-size: 1.25rem;
		line-height: 24px;
	}

	h3 {
		margin-top: 8px;
		font-size: 1.0625rem;
		line-height: 22px;
	}

	.sees {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 16px;
	}

	.themes {
		display: grid;
		grid-template-columns: repeat(5, minmax(0, 1fr));
		gap: 16px;
	}

	.theme,
	.mascot {
		display: flex;
		flex-direction: column;
		align-items: center;
		padding: 0;
		border: 0;
		background: none;
		color: var(--text-dim);
		font-size: 0.75rem;
		font-weight: 500;
		line-height: 15px;
		cursor: pointer;
	}

	.theme {
		gap: 6px;
	}

	.theme.on,
	.mascot.on {
		color: var(--text);
		font-weight: 600;
	}

	/* The preview at the frame's shape, ringed in the accent when chosen. */
	.theme :global(.preview) {
		aspect-ratio: 163 / 98;
		border-radius: 14px;
		box-shadow: 0 0 0 1px var(--line-strong);
	}

	.theme.on :global(.preview) {
		box-shadow: 0 0 0 2px var(--accent);
	}

	.mascots {
		display: grid;
		grid-template-columns: repeat(8, minmax(0, 1fr));
		gap: 16px;
	}

	.mascot {
		gap: 8px;
		padding: 12px 4px;
		border: 1px solid var(--line);
		border-radius: 16px;
		background: var(--bg-elev);
		font-size: 0.6875rem;
		line-height: 13px;
	}

	.mascot.on {
		border-color: color-mix(in srgb, var(--accent) 60%, transparent);
		background: color-mix(in srgb, var(--accent) 14%, transparent);
	}

	.mascot img {
		display: block;
		width: 48px;
		height: 48px;
	}

	.mascot span {
		max-width: 100%;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.go {
		display: flex;
		justify-content: flex-end;
		gap: 10px;
	}

	.go .btn {
		min-height: 44px;
	}

	/* On a computer the first step stays above; Back is a phone's. */
	.back {
		display: none;
	}

	.two {
		margin-top: 20px;
		padding-top: 20px;
		border-top: 1px solid color-mix(in srgb, var(--text) 10%, transparent);
	}

	.name {
		color: var(--text-dim);
		font-size: 1.5rem;
		line-height: 29px;
		outline: none;
	}

	[data-step='2'] .name {
		color: var(--text);
	}

	.choices {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 16px;
	}

	.choice {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 18px;
		border: 1px solid var(--line);
		border-radius: 18px;
		background: var(--bg-elev);
		color: var(--text);
		text-align: left;
		cursor: pointer;
		transition: border-color var(--fast) var(--ease);
	}

	.choice:hover {
		border-color: var(--ring);
	}

	.choice.on {
		border-color: color-mix(in srgb, var(--accent) 60%, transparent);
		background: color-mix(in srgb, var(--accent) 14%, transparent);
	}

	.choice :global(.icon) {
		flex: none;
	}

	.choice > span {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.choice strong {
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 18px;
	}

	.choice small {
		color: var(--text-dim);
		font-size: 0.8125rem;
		line-height: 16px;
	}

	@media (max-width: 1000px) {
		.mascots {
			grid-template-columns: repeat(4, minmax(0, 1fr));
		}
	}

	/* A phone: one step a screen, its buttons at the foot of the screen. */
	@media (max-width: 760px) {
		.welcome {
			padding-top: calc(var(--header-h) + 14px);
			padding-bottom: 96px;
		}

		[data-step='1'] .two,
		[data-step='2'] .one {
			display: none;
		}

		.step {
			gap: 10px;
		}

		h1,
		.name {
			color: var(--text);
			font-size: 1.75rem;
			line-height: 34px;
		}

		.lede {
			font-size: 0.8125rem;
			line-height: 16px;
		}

		h2 {
			font-size: 1.125rem;
			line-height: 22px;
		}

		.themes {
			grid-template-columns: repeat(3, minmax(0, 1fr));
			gap: 10px;
		}

		.theme :global(.preview) {
			aspect-ratio: 110 / 66;
		}

		.mascots {
			gap: 10px;
		}

		.mascot {
			padding: 10px 2px;
		}

		.mascot img {
			width: 38px;
			height: 38px;
		}

		.two {
			margin-top: 0;
			padding-top: 0;
			border-top: 0;
		}

		.choices,
		.sees {
			grid-template-columns: minmax(0, 1fr);
			gap: 10px;
		}

		.choice {
			padding: 14px;
		}

		/* Over the page, 20px from the foot; over the tab bar while the
		   layout draws one here. */
		.go {
			position: fixed;
			inset: auto 20px calc(20px + env(safe-area-inset-bottom));
			z-index: 30;
			display: grid;
			grid-template-columns: 110fr 230fr;
		}

		:global(body:has(nav.tabs:not(.bare))) .go {
			bottom: calc(92px + env(safe-area-inset-bottom));
		}

		.go .btn {
			min-height: 48px;
			padding: 0 10px;
			font-size: 0.9375rem;
		}

		/* A ring button is clear: on the page's own colour here, so what
		   scrolls under it does not show through. */
		.go .btn:not(.primary) {
			background: var(--bg);
		}

		.back {
			display: inline-flex;
		}
	}
</style>
