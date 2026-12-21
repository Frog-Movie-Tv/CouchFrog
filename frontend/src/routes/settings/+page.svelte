<script lang="ts">
	import { NAME, pageTitle } from '#lib/brand';
	import Icon, { type IconName } from '#lib/components/Icon.svelte';
	import { page } from '$app/state';
	import { keepInAddress } from '#lib/address';
	import Notifications from '#lib/components/Notifications.svelte';
	import AccountSettings from '#lib/components/AccountSettings.svelte';
	import AniListConnect from '#lib/components/AniListConnect.svelte';
	import TwoFactor from '#lib/components/TwoFactor.svelte';
	import AppearanceSettings from '#lib/components/settings/AppearanceSettings.svelte';
	import HomeSettings from '#lib/components/settings/HomeSettings.svelte';
	import WatchingSettings from '#lib/components/settings/WatchingSettings.svelte';
	import DataSettings from '#lib/components/settings/DataSettings.svelte';
	import ClearLibrary from '#lib/components/settings/ClearLibrary.svelte';
	import InstanceInfo from '#lib/components/settings/InstanceInfo.svelte';
	import BrowserExtension from '#lib/components/settings/BrowserExtension.svelte';
	import PrivacySettings from '#lib/components/settings/PrivacySettings.svelte';
	import CalendarFeed from '#lib/components/settings/CalendarFeed.svelte';
	import InstallApp from '#lib/components/settings/InstallApp.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import { toasts } from '#lib/toast.svelte';

	// The page is the frame: which group is open, and the way back from
	// AniList's sign-in. Each group's settings, and their state, live in its
	// own component under lib/components/settings.

	/** One page per group, each with its own address, so a link can open it. */
	const TABS: { id: string; label: string; icon: IconName }[] = [
		{ id: 'account', label: 'Account', icon: 'user' },
		{ id: 'appearance', label: 'Appearance', icon: 'palette' },
		{ id: 'home', label: 'Home and menus', icon: 'home' },
		{ id: 'watching', label: 'Watching', icon: 'tv' },
		{ id: 'connections', label: 'Connections', icon: 'plug' },
		{ id: 'data', label: 'Your data', icon: 'database' }
	];
	/** Older links that point inside a group. */
	const ALIASES: Record<string, string> = { 'this-instance': 'data' };
	const tab = $derived.by(() => {
		const hash = page.url.hash.replace('#', '');
		const id = ALIASES[hash] ?? hash;
		return TABS.some((t) => t.id === id) ? id : 'account';
	});

	// On a phone the groups scroll sideways; keep the open one in sight.
	let tabBar = $state<HTMLElement | null>(null);
	let opened = false;
	$effect(() => {
		void tab;
		// A group opens at its top, not wherever the last one was scrolled to.
		if (opened && window.scrollY > 0) window.scrollTo({ top: 0, behavior: 'instant' });
		opened = true;
		tabBar
			?.querySelector('a.on')
			?.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: 'instant' });
	});

	// Back from AniList's sign-in: say how it went, once, then tidy the
	// address in place. A real navigation here re-ran this and looped.
	let welcomedBack = false;
	$effect(() => {
		const outcome = page.url.searchParams.get('anilist');
		if (!outcome || welcomedBack) return;
		welcomedBack = true;
		if (outcome === 'connected') toasts.push('AniList connected. The first sync is under way');
		else if (outcome === 'signed-out')
			toasts.push(`Sign in to ${NAME}, then connect AniList`, 'error');
		else toasts.push('AniList did not finish connecting. Try again', 'error');
		keepInAddress('/settings#connections', {});
	});
</script>

<svelte:head>
	<title>{pageTitle('Settings')}</title>
</svelte:head>

<div class="page">
	<PhoneHead title="Settings" back="/" />
	<h1 class="title">Settings</h1>

	<div class="layout">
		<nav class="tabs" aria-label="Settings" bind:this={tabBar}>
			{#each TABS as t (t.id)}
				<a href="#{t.id}" class:on={tab === t.id} aria-current={tab === t.id ? 'page' : undefined}>
					<Icon name={t.icon} size={17} />
					<span>{t.label}</span>
				</a>
			{/each}
		</nav>

		<div class="panel">
			{#if tab === 'account'}
				<section class="block">
					<div class="section-head"><h2>Account</h2></div>
					<AccountSettings />
				</section>

				<section class="block">
					<div class="section-head"><h2>Privacy</h2></div>
					<PrivacySettings />
				</section>

				<section class="block">
					<div class="section-head"><h2>Security</h2></div>
					<TwoFactor />
				</section>

				<section class="block">
					<div class="section-head"><h2>Notifications</h2></div>
					<Notifications />
				</section>
			{:else if tab === 'appearance'}
				<AppearanceSettings />
			{:else if tab === 'home'}
				<HomeSettings />
			{:else if tab === 'watching'}
				<WatchingSettings />
			{:else if tab === 'connections'}
				<section class="block">
					<div class="section-head"><h2>Connections</h2></div>
					<p class="faint intro">
						Keep {NAME} in step with the other places you track what you watch.
					</p>
					<AniListConnect />
					<BrowserExtension />
					<CalendarFeed />
					<InstallApp />
				</section>
			{:else if tab === 'data'}
				<DataSettings />
				<ClearLibrary />
				<InstanceInfo />
			{/if}
		</div>
	</div>
</div>

<style>
	/* A phone has its own header with the page name. */
	.title {
		margin-bottom: 24px;
	}

	.layout {
		display: grid;
		grid-template-columns: 240px minmax(0, 1fr);
		gap: 40px;
		align-items: start;
	}

	/* The groups: a plain list, the open one on a lighter plate. */
	.tabs {
		position: sticky;
		top: calc(var(--header-h) + 16px);
		display: flex;
		flex-direction: column;
		gap: 4px;
	}

	.tabs a {
		display: flex;
		align-items: center;
		height: 40px;
		padding: 0 14px;
		border-radius: var(--radius-btn);
		color: var(--text-dim);
		text-decoration: none;
		font-size: 15px;
		font-weight: 500;
		white-space: nowrap;
		transition:
			background var(--fast) var(--ease),
			color var(--fast) var(--ease);
	}

	.tabs a:hover {
		color: var(--text);
		background: var(--bg-elev);
	}

	.tabs a.on {
		color: var(--text);
		background: var(--bg-hover);
	}

	/* The frame names the groups in words only. */
	.tabs :global(.icon) {
		display: none;
	}

	.intro {
		margin: -6px 0 14px;
		font-size: 0.88rem;
	}

	.block {
		margin-bottom: 28px;
	}

	/* One look for every group's panels and rows (each group draws its own
	   markup, so the shared parts are set here): a 20px panel, rows with a
	   15px name, a 12.5px hint and the control at the end. */
	.panel > :global(.block) {
		margin-bottom: 28px;
	}

	.panel :global(.list-pane) {
		border-radius: 20px;
		padding: 6px 0;
	}

	.panel :global(.list-pane > .row) {
		border-top: 0;
		padding: 12px 16px;
		min-height: 60px;
	}

	.panel :global(.row .label strong) {
		font-size: 15px;
		font-weight: 600;
	}

	.panel :global(.row .label .faint) {
		font-size: 12.5px;
	}

	@media (max-width: 860px) {
		.layout {
			grid-template-columns: minmax(0, 1fr);
			gap: 8px;
		}

		/* Chips that scroll sideways, so every group is one tap away. */
		.tabs {
			position: static;
			flex-direction: row;
			gap: 8px;
			overflow-x: auto;
			min-width: 0;
			scrollbar-width: none;
		}

		.tabs a {
			height: 36px;
			padding: 0 14px;
			border: 1px solid var(--ring-chip);
			font-size: 13px;
			font-weight: 600;
		}

		.tabs a.on {
			background: var(--fill);
			border-color: var(--fill);
		}
	}

	@media (max-width: 760px) {
		.title {
			display: none;
		}
	}
</style>
