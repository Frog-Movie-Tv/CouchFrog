<script lang="ts">
	import { backCloses } from '#lib/layers.svelte';
	import { inPopup, onScreen } from '#lib/onscreen';
	import { goto } from '$app/navigation';
	import Avatar from './Avatar.svelte';
	import { page } from '$app/state';
	import { session } from '#lib/session.svelte';
	import { toasts } from '#lib/toast.svelte';

	interface Props {
		/** A new version arrived: Settings carries a dot. */
		updated?: boolean;
		/** Unread notifications, as a number on their row. */
		unread?: number;
	}

	let { updated = false, unread = 0 }: Props = $props();

	/** Where the phone's tab bar, with its You tab, takes over. */
	const PHONE = '(max-width: 760px)';

	let open = $state(false);
	// Back closes it on a phone, as Esc does on a computer.
	backCloses(
		() => open,
		() => (open = false)
	);
	let root: HTMLDivElement | undefined = $state();

	const name = $derived(session.status?.username ?? '');
	const shown = $derived(name);
	const mine = $derived(`/people/${encodeURIComponent(name)}`);

	/* Every page of your own, in one list: the bar keeps only the sections. */
	const links = $derived([
		{ href: mine, label: 'Profile' },
		{ href: '/people', label: 'People' },
		{ href: '/rate', label: 'Rate your library' },
		{ href: `${mine}/badges`, label: 'Badges' },
		{ href: '/events', label: 'Events' },
		{ href: '/notifications', label: 'Notifications' },
		{ href: '/settings', label: 'Settings' },
		{ href: '/import', label: 'Import' },
		{ href: '/whats-new', label: "What's new" },
		{ href: '/about', label: 'About' },
		// Only moderators and up can do anything there, so only they see it.
		...(session.status?.is_moderator ? [{ href: '/admin', label: 'Administration' }] : [])
	]);

	/** The row of the page that is open: exactly it, or a page under it. */
	const here = $derived(page.url.pathname);
	const isHere = (href: string) =>
		here === href || (href !== mine && href !== '/people' && here.startsWith(`${href}/`));

	async function signOut(switching: boolean) {
		open = false;
		await session.logout();
		if (!switching) toasts.push('Signed out');
		await goto('/login', { replace: true });
	}
</script>

<svelte:window
	onclick={(e) => {
		if (open && root && !root.contains(e.target as Node) && !inPopup(e.target)) open = false;
	}}
	onkeydown={(e) => {
		if (open && e.key === 'Escape') open = false;
	}}
/>

<div class="account" bind:this={root}>
	<button
		class="avatar hit"
		aria-haspopup="menu"
		aria-expanded={open}
		aria-label="Account: {name}"
		title={name}
		onclick={() => {
			// A phone's You tab already holds every page of your own, so the
			// picture there goes straight to the profile.
			if (matchMedia(PHONE).matches) void goto(mine);
			else open = !open;
		}}
	>
		<Avatar src={session.status?.avatar} {name} size={38} />
	</button>

	{#if open}
		<div class="menu" role="menu" aria-label="Account" use:onScreen={false}>
			<div class="who">
				<Avatar src={session.status?.avatar} {name} size={36} />
				<span class="words">
					<strong>{shown}</strong>
					<span class="faint">@{name}</span>
				</span>
			</div>
			<hr />
			{#each links as link (link.href)}
				<a
					href={link.href}
					role="menuitem"
					class:here={isHere(link.href)}
					onclick={() => (open = false)}
				>
					<span>{link.label}</span>
					{#if link.href === '/notifications' && unread}
						<b class="count" aria-label="{unread} new">{unread > 9 ? '9+' : unread}</b>
					{:else if link.href === '/settings' && updated}
						<i class="dot" aria-label="Updated"></i>
					{/if}
				</a>
			{/each}
			<hr />
			<button role="menuitem" onclick={() => signOut(true)}>Switch account</button>
			<button role="menuitem" class="out" onclick={() => signOut(false)}>Sign out</button>
		</div>
	{/if}
</div>

<style>
	.account {
		position: relative;
		flex: none;
	}

	.avatar {
		width: 38px;
		height: 38px;
		padding: 0;
		display: grid;
		place-items: center;
		border: 0;
		border-radius: 50%;
		background: none;
		cursor: pointer;
	}

	.menu {
		position: absolute;
		z-index: var(--layer-popup);
		right: 0;
		top: calc(100% + 8px);
		width: 248px;
		max-width: calc(100vw - 20px);
		padding: var(--pop-pad);
		border-radius: var(--pop-radius);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow: var(--pop-shadow);
		display: flex;
		flex-direction: column;
		gap: 2px;
		/* Grows out of what opened it. */
		animation: pop 180ms var(--spring) backwards;
	}

	.who {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 8px 9px;
		min-width: 0;
	}

	.words {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}

	/* A long name shortens; the menu keeps its width. */
	.who strong {
		overflow: hidden;
		font-size: 0.9375rem;
		font-weight: 600;
		white-space: nowrap;
		text-overflow: ellipsis;
	}

	.who .faint {
		overflow: hidden;
		font-size: 0.75rem;
		white-space: nowrap;
		text-overflow: ellipsis;
	}

	.menu a,
	.menu button {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		min-height: 32px;
		padding: 0 9px;
		border: 0;
		border-radius: var(--pop-row-radius);
		background: none;
		color: var(--text);
		font: inherit;
		font-size: 0.875rem;
		font-weight: 500;
		text-align: left;
		text-decoration: none;
		cursor: pointer;
	}

	.menu a:hover,
	.menu button:hover,
	.menu a.here {
		background: var(--bg-elev-2);
	}

	.menu .out {
		color: var(--bad-soft);
	}

	.count {
		display: grid;
		place-items: center;
		min-width: 22px;
		height: 20px;
		padding: 0 6px;
		border-radius: 10px;
		background: var(--fill);
		color: var(--accent-ink);
		font-size: 0.6875rem;
		font-weight: 700;
	}

	.dot {
		width: 7px;
		height: 7px;
		border-radius: 50%;
		background: var(--accent);
	}

	hr {
		width: 100%;
		border: 0;
		border-top: 1px solid var(--line);
		margin: 3px 0;
	}
</style>
