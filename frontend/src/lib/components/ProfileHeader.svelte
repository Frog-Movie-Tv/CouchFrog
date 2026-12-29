<script lang="ts" module>
	export type ProfileTab = 'overview' | 'library' | 'bookshelf' | 'ratings' | 'badges' | 'compare';
</script>

<script lang="ts">
	import { goto } from '$app/navigation';
	import { api, img } from '#lib/api';
	import { showFrom } from '#lib/menu.svelte';
	import { session } from '#lib/session.svelte';
	import { toasts } from '#lib/toast.svelte';
	import ReportDialog from './ReportDialog.svelte';
	import Avatar from './Avatar.svelte';
	import Badges from './Badges.svelte';
	import Icon from './Icon.svelte';
	import { prettyDate } from '#lib/format';
	import { backCloses } from '#lib/layers.svelte';
	import { portal } from '#lib/portal';
	import type { Profile } from '#lib/types';

	interface Props {
		profile: Profile;
		tab: ProfileTab;
		/** Following, or who follows, changed here: what may be seen may have too. */
		onchange?: () => void;
	}

	let { profile, tab, onchange }: Props = $props();

	let nav: HTMLElement | undefined = $state();

	/* A tab keeps the page where it is: jumping to the top on every tap threw
	   a phone back above the header each time. Only when the tabs have
	   scrolled out of sight does the page come back to them. */
	function keepPlace() {
		if (nav && nav.getBoundingClientRect().top < 0) nav.scrollIntoView({ block: 'start' });
	}

	const banner = $derived(
		profile.banner ?? (profile.banner_backdrop ? img(profile.banner_backdrop, 'w1280') : null)
	);
	/** The same picture at its largest, for opening it whole. */
	const whole = $derived(
		profile.banner ?? (profile.banner_backdrop ? img(profile.banner_backdrop, 'original') : null)
	);
	const height = $derived(profile.banner_height ?? 'short');
	/** The band across the top, which follows the first position until chosen. */
	const focus = $derived(profile.banner_top_position ?? profile.banner_position ?? undefined);
	let opened = $state(false);

	let busy = $state(false);
	/** What a click here changed, for this profile only: the page's copy is the shell's. */
	let changed = $state<{
		username: string;
		following: boolean;
		requested: boolean;
		followers: number;
	} | null>(null);
	const mine = $derived(changed?.username === profile.username ? changed : null);
	const following = $derived(mine?.following ?? profile.following ?? false);
	const requested = $derived(mine?.requested ?? profile.requested ?? false);
	// A locked profile keeps its counts to itself.
	const followers = $derived(profile.locked ? undefined : (mine?.followers ?? profile.followers));

	// Asking to follow while signed out signs in first and then follows
	// (`api.ts`), so the button reads the answer rather than guessing.
	async function toggleFollow() {
		busy = true;
		try {
			const r = await (following || requested
				? api.unfollow(profile.username)
				: api.follow(profile.username));
			const before = followers ?? 0;
			changed = {
				username: profile.username,
				following: r.following,
				requested: r.requested,
				followers: r.following === following ? before : Math.max(0, before + (r.following ? 1 : -1))
			};
			onchange?.();
		} catch (e) {
			toasts.error(e);
		} finally {
			busy = false;
		}
	}
	/** Muted here, for this profile only, like `changed`. */
	let muteChanged = $state<{ username: string; muted: boolean } | null>(null);
	const muted = $derived(
		muteChanged?.username === profile.username ? muteChanged.muted : (profile.muted ?? false)
	);

	/** Report opens a dialog: a reason, and what happened in their words. */
	let reporting = $state(false);

	async function setMuted(on: boolean) {
		const username = profile.username;
		try {
			await (on ? api.mute(username) : api.unmute(username));
			muteChanged = { username, muted: on };
			if (on) toasts.undoable(`Muted ${shownName}`, () => setMuted(false));
		} catch (e) {
			toasts.error(e);
		}
	}

	async function block() {
		const username = profile.username;
		const name = shownName;
		try {
			await api.block(username);
			await goto('/people');
			toasts.undoable(`Blocked ${name}`, async () => {
				await api.unblock(username);
				await goto(`/people/${encodeURIComponent(username)}`);
			});
		} catch (e) {
			toasts.error(e);
		}
	}

	async function removeFollower() {
		try {
			await api.removeFollower(profile.username);
			toasts.push(`${shownName} no longer follows you`);
			onchange?.();
		} catch (e) {
			toasts.error(e);
		}
	}

	function openMore(e: MouseEvent) {
		const button = e.currentTarget as HTMLElement;
		showFrom(
			button,
			{
				title: shownName,
				items: () => [
					muted
						? { label: 'Unmute', icon: 'bell', run: () => setMuted(false) }
						: { label: 'Mute', icon: 'bell-off', run: () => setMuted(true) },
					...(profile.follows_you
						? [{ label: 'Remove follower', icon: 'x' as const, run: removeFollower }]
						: []),
					{
						label: 'Report…',
						icon: 'shield',
						run: () => {
							reporting = true;
						}
					},
					'rule',
					{ label: 'Block', icon: 'x-circle', danger: true, run: block }
				]
			},
			e
		);
	}

	backCloses(
		() => opened,
		() => (opened = false)
	);
	const shownName = $derived(profile.display_name || profile.username);
	const base = $derived(`/people/${encodeURIComponent(profile.username)}`);
	/** Who sees your own profile, when that is not everyone. */
	const seenBy = $derived(
		profile.me
			? {
					public: null,
					members: 'Only signed-in members can see this.',
					followers: 'Only followers you accept can see this.',
					following: 'Only people you follow can see this.',
					private: 'Only you can see this.'
				}[profile.visibility ?? 'public']
			: null
	);

	// A part its owner keeps to themself has no tab.
	const kept = $derived(new Set(profile.hidden ?? []));
	const tabs = $derived([
		{ id: 'overview', label: 'Overview', href: base },
		...(kept.has('library') ? [] : [{ id: 'library', label: 'Library', href: `${base}/library` }]),
		// Only for someone with books who shows them.
		...(profile.bookshelf && !kept.has('library')
			? [{ id: 'bookshelf', label: 'Bookshelf', href: `${base}/bookshelf` }]
			: []),
		// The list names titles, so a hidden library takes it along.
		...(kept.has('ratings') || kept.has('library')
			? []
			: [{ id: 'ratings', label: 'Ratings', href: `${base}/ratings` }]),
		{ id: 'badges', label: 'Badges', href: `${base}/badges` }
	] as { id: ProfileTab; label: string; href: string }[]);
	/** Compare stands beside Follow: a page of its own, for someone else's open library. */
	const comparable = $derived(!profile.me && session.authenticated && !kept.has('library'));
</script>

<svelte:window
	onkeydown={(e) => {
		if (opened && e.key === 'Escape') opened = false;
	}}
/>

<header class="hero" class:tall={height === 'tall'} class:full={height === 'full' && !!banner}>
	<div class="side">
		{#if banner}
			<button class="banner" aria-label="Open the banner" onclick={() => (opened = true)}>
				<img src={banner} alt="" style:object-position={focus} />
				<span class="shade" aria-hidden="true"></span>
			</button>
		{:else}
			<div class="banner plain"><span class="shade" aria-hidden="true"></span></div>
		{/if}

		<div class="identity">
			<span class="picture">
				<Avatar src={profile.avatar} name={profile.username} size={112} />
			</span>
			<div class="names">
				<div class="name-line">
					<h1 title={shownName}>{shownName}</h1>
					<Badges badges={profile.badges ?? []} size={28} tally={false} />
				</div>
				<p class="faint handle">
					<span class="at" title="@{profile.username}">@{profile.username}</span>
					{#if profile.joined}<span>· joined {prettyDate(profile.joined)}</span>{/if}
					{#if profile.locked}<span>· Private account</span>{/if}
					{#if profile.follows_you}<span>· Follows you</span>{/if}
				</p>
				{#if followers !== undefined}
					<p class="faint counts">
						<span><strong>{followers}</strong> {followers === 1 ? 'follower' : 'followers'}</span>
						<span><strong>{profile.follows ?? 0}</strong> following</span>
					</p>
				{/if}
				{#if profile.taste}
					<p class="taste" title={`From the ${profile.taste.shared} titles you have both rated`}>
						<strong>{profile.taste.percent}%</strong> taste match
					</p>
				{/if}
			</div>
			{#if profile.me}
				<a class="btn ghost edit" href="{base}?edit">
					<Icon name="pencil" size={15} /> Edit profile
				</a>
			{:else}
				<div class="actions edit">
					<button
						class="btn"
						class:primary={!following && !requested}
						disabled={busy}
						title={requested ? 'Take back your request' : undefined}
						onclick={toggleFollow}
					>
						{#if !following}<Icon name={requested ? 'clock' : 'user-plus'} size={15} />{/if}
						{following ? 'Following' : requested ? 'Requested' : 'Follow'}
					</button>
					{#if comparable}
						<a
							class="btn"
							href="{base}/compare"
							aria-current={tab === 'compare' ? 'page' : undefined}>Compare</a
						>
					{/if}
					{#if session.authenticated}
						<button
							class="btn icon"
							aria-label="More for {shownName}"
							aria-haspopup="menu"
							onclick={openMore}
						>
							<Icon name="more" size={18} />
						</button>
					{/if}
				</div>
			{/if}
		</div>

		{#if profile.bio}
			<p class="bio">{profile.bio}</p>
		{/if}
		{#if seenBy}
			<p class="private faint">
				{seenBy} <a href="/settings#account">Change who sees it</a>
			</p>
		{/if}
	</div>

	{#if !profile.locked}
		<nav class="tabs chips" aria-label="Profile" bind:this={nav} data-sveltekit-reset="false">
			{#each tabs as t (t.id)}
				<a
					class="chip"
					href={t.href}
					onclick={keepPlace}
					class:on={tab === t.id}
					aria-current={tab === t.id ? 'page' : undefined}
				>
					{t.label}
				</a>
			{/each}
		</nav>
	{/if}
</header>

{#if opened && whole}
	<!-- The whole picture, uncropped and inside the screen however tall it is.
	     The close button, a tap anywhere, Escape or Back closes it. -->
	<!-- svelte-ignore a11y_click_events_have_key_events -->
	<div
		use:portal
		class="whole"
		role="dialog"
		aria-modal="true"
		aria-label="Banner"
		tabindex="-1"
		onclick={() => (opened = false)}
	>
		<button
			class="close"
			aria-label="Close"
			onclick={(e) => {
				e.stopPropagation();
				opened = false;
			}}><Icon name="x" size={20} /></button
		>
		<img src={whole} alt="" />
	</div>
{/if}

<ReportDialog username={profile.username} name={shownName} bind:open={reporting} />

<style>
	.hero {
		position: relative;
		/* Up under the bar, from one edge of the window to the other
		   (ProfileShell lifts the page's width), so the banner is the top of
		   the page rather than a picture on it, as a title page's is. */
		margin: calc((var(--header-h) + 24px) * -1) 0 28px;
		animation: rise 420ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
	}

	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(8px);
		}
	}

	/* The bar's height on top of each: that much of it sits under the bar. */
	.banner {
		position: relative;
		height: calc(var(--header-h) + clamp(180px, 28vw, 320px));
		background: var(--bg-elev-2);
		overflow: hidden;
		/* The banner fades out itself, so its foot never shows as a line where
		   the page's own light takes over. */
		mask-image: linear-gradient(to top, transparent 0, #000 42%);
	}

	/* The banner is a button: a tap opens the whole picture. */
	button.banner {
		display: block;
		width: 100%;
		padding: 0;
		border: 0;
		cursor: zoom-in;
		font: inherit;
		color: inherit;
	}

	button.banner:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: -4px;
	}

	.tall .banner {
		height: calc(var(--header-h) + clamp(240px, 44vw, 560px));
	}

	/* Full: the whole picture, as tall as it is. */
	.full .banner {
		height: auto;
	}

	/* As much of the picture as fits under a ceiling: a tall one is cut
	   there, where its position says. */
	.full .banner img {
		height: auto;
		max-height: calc(var(--header-h) + min(80vh, 860px));
		display: block;
	}

	/* No picture: a band of light, not a picture's worth of empty space. */
	.banner.plain,
	.tall .banner.plain {
		height: calc(var(--header-h) + clamp(96px, 12vw, 150px));
	}

	.banner.plain {
		background:
			radial-gradient(circle at 20% 20%, var(--accent-soft), transparent 55%),
			linear-gradient(135deg, var(--bg-elev-2), var(--bg) 80%);
	}

	/* With no picture, a profile in its own colour fills the banner with it. */
	:global(.coloured) .banner.plain {
		background:
			radial-gradient(
				circle at 18% 22%,
				color-mix(in srgb, var(--accent) 48%, transparent),
				transparent 62%
			),
			linear-gradient(
				135deg,
				color-mix(in srgb, var(--accent) 24%, var(--bg-elev-2)),
				var(--bg) 88%
			);
	}

	.banner img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		animation: settle 900ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
	}

	@keyframes settle {
		from {
			transform: scale(1.06);
		}
	}

	/* The page grows out of the picture, so the name below reads on the page. */
	.shade {
		position: absolute;
		inset: 0;
		background: linear-gradient(to top, var(--bg), transparent 55%);
	}

	.identity {
		position: relative;
		z-index: 1;
		display: flex;
		align-items: flex-end;
		gap: 20px;
		max-width: 1440px;
		margin: -64px auto 0;
		padding: 0 var(--page-pad);
	}

	.picture :global(.avatar) {
		border: 4px solid var(--bg);
		box-shadow: var(--shadow-3);
	}

	/* A profile in its own colour wears it round the picture too. */
	:global(.coloured) .picture :global(.avatar) {
		box-shadow:
			0 0 0 3px var(--accent),
			var(--shadow-3);
	}

	.names {
		flex: 1;
		min-width: 0;
		padding-bottom: 6px;
	}

	.name-line {
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
	}

	/* A long name or username shortens rather than running off the page. */
	h1 {
		min-width: 0;
		margin: 0;
		font-size: clamp(1.6rem, 4.4vw, 2.6rem);
		letter-spacing: -0.02em;
		line-height: 1.1;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.handle {
		display: flex;
		gap: 6px;
		margin: 6px 0 0;
		font-size: 0.9rem;
		min-width: 0;
	}

	.at {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		min-width: 0;
	}

	.handle span:last-child {
		flex: none;
	}

	.taste {
		margin-top: 6px;
		font-size: 0.9rem;
		color: var(--text-dim);
	}

	.taste strong {
		color: var(--accent);
		font-weight: 700;
	}

	.edit {
		flex: none;
		margin-bottom: 8px;
	}
	.actions {
		display: flex;
		gap: 8px;
	}

	.counts {
		display: flex;
		gap: 14px;
		margin: 2px 0 0;
		font-size: 0.86rem;
	}

	.counts strong {
		color: var(--text);
	}

	.bio,
	.private {
		max-width: 1440px;
		margin-left: auto;
		margin-right: auto;
		padding: 0 var(--page-pad);
	}

	.bio {
		margin-top: 16px;
		white-space: pre-line;
		line-height: 1.6;
		color: var(--text-dim);
	}

	.bio,
	.private {
		box-sizing: content-box;
		max-width: 68ch;
		margin-left: max(0px, calc((100% - 1440px) / 2));
	}

	.private {
		margin-top: 12px;
		font-size: 0.86rem;
	}

	.private a {
		color: var(--accent);
	}

	/* The profile's parts as chips, on the page's own column. */
	.tabs {
		scroll-margin-top: 84px;
		margin: 22px 0 0 max(var(--page-pad), calc((100% - 1440px) / 2 + var(--page-pad)));
		max-width: calc(100% - 2 * var(--page-pad));
	}

	.tabs .chip {
		text-decoration: none;
	}

	/* A phone: the picture and name centred under the banner, large enough
	   to be the page's subject. */
	@media (max-width: 600px) {
		.identity {
			flex-direction: column;
			align-items: center;
			text-align: center;
			gap: 10px;
			margin-top: -72px;
		}

		.names {
			width: 100%;
		}

		.handle,
		.name-line,
		.counts {
			justify-content: center;
		}

		.edit {
			margin: 0;
		}

		.bio,
		.private {
			margin-left: auto;
			text-align: center;
		}

		/* One row that scrolls, to the screen's edge. */
		.tabs {
			max-width: none;
			margin-inline: 0;
			padding-inline: var(--page-pad);
			flex-wrap: nowrap;
			overflow-x: auto;
			scrollbar-width: none;
		}

		.tabs .chip {
			flex: none;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.hero,
		.banner img {
			animation: none;
		}
	}
	/* Opened whole, over everything. */
	.whole {
		position: fixed;
		inset: 0;
		z-index: 400;
		display: grid;
		place-items: center;
		padding: 16px;
		background: rgb(0 0 0 / 0.86);
		cursor: zoom-out;
		animation: whole-in 180ms ease backwards;
	}

	/* Sized against the screen, not the grid cell: a percentage of an auto
	   row is no limit, which let a tall picture run off the top and bottom. */
	.whole img {
		display: block;
		width: auto;
		height: auto;
		max-width: min(100%, 1400px);
		max-height: calc(100dvh - 120px);
		object-fit: contain;
		border-radius: 10px;
		box-shadow: 0 20px 60px rgb(0 0 0 / 0.5);
	}

	.whole .close {
		position: fixed;
		top: max(16px, env(safe-area-inset-top));
		right: 16px;
		display: grid;
		place-items: center;
		width: 44px;
		height: 44px;
		border: 0;
		border-radius: 50%;
		background: rgb(255 255 255 / 0.14);
		color: #fff;
		cursor: pointer;
		backdrop-filter: blur(8px);
		transition: background 0.15s ease;
	}

	.whole .close:hover {
		background: rgb(255 255 255 / 0.26);
	}

	@keyframes whole-in {
		from {
			opacity: 0;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.whole {
			animation: none;
		}
	}
</style>
