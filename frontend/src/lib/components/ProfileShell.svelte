<script lang="ts" module>
	/** Not reactive on purpose: a plain note of what was last read. */
	const cache: Record<string, Profile> = {};
</script>

<script lang="ts">
	import { NAME, pageTitle } from '#lib/brand';
	import type { Snippet } from 'svelte';
	import { page } from '$app/state';
	import { api } from '#lib/api';
	import Empty from './Empty.svelte';
	import Icon from './Icon.svelte';
	import ProfileSettings from './ProfileSettings.svelte';
	import LoadFailed from './LoadFailed.svelte';
	import ProfileHeader, { type ProfileTab } from './ProfileHeader.svelte';
	import Spinner from './Spinner.svelte';
	import { failure, type Failure } from '#lib/failure';
	import { profileStyle } from '#lib/profile-colours';
	import { currentTone } from '#lib/settings.svelte';
	import { session } from '#lib/session.svelte';
	import type { Profile } from '#lib/types';

	interface Props {
		tab: ProfileTab;
		/** A page about the profile that draws its own head (Compare). */
		bare?: boolean;
		/** What the tab shows under the header, once the profile is in. */
		children: Snippet<[Profile]>;
	}

	let { tab, bare = false, children }: Props = $props();

	const username = $derived(page.params.username ?? '');

	/*
	 * Every tab of a profile is its own page with the same header. The last
	 * profile read is kept here, so moving between tabs draws the header at
	 * once and only the tab's own part waits.
	 */
	let profile = $state<Profile | null>(null);
	let loading = $state(true);
	let failed = $state<Failure | null>(null);

	// Read again on signing in or out: whether you follow them changes.
	$effect(() => {
		void session.authenticated;
		if (username) load(username);
	});

	let token = 0;

	function load(name: string) {
		const mine = ++token;
		const kept = cache[name.toLowerCase()];
		if (kept) profile = kept;
		loading = !kept;
		failed = null;
		void api
			.profile(name)
			.then((p) => {
				if (mine !== token) return;
				profile = p;
				cache[name.toLowerCase()] = p;
			})
			.catch((e) => {
				if (mine !== token) return;
				profile = null;
				failed = failure(e, {
					title: 'No profile here',
					hint: `It may be private, or there is no such account on ${NAME}.`
				});
			})
			.finally(() => {
				if (mine === token) loading = false;
			});
	}

	/** Your own profile, open as its editor: `?edit` in its address. */
	const editing = $derived(!!profile?.me && page.url.searchParams.has('edit'));
	const base = $derived(`/people/${encodeURIComponent(username)}`);
	// Back from the editor: read the profile again, to show what was changed.
	let wasEditing = false;
	$effect(() => {
		if (wasEditing && !editing) load(username);
		wasEditing = editing;
	});

	const shownName = $derived(profile?.display_name || profile?.username || '');
	/*
	 * The profile's own colour, on this page only and for everyone who opens
	 * it: the accent tokens are scoped here, never on the app's theme.
	 */
	const colour = $derived(
		profile ? profileStyle(profile.profile_color, profile.profile_shade, currentTone()) : undefined
	);
	const label: Record<ProfileTab, string> = {
		overview: '',
		library: ' · Library',
		bookshelf: ' · Bookshelf',
		ratings: ' · Ratings',
		badges: ' · Badges',
		compare: ' · Compare'
	};
</script>

<svelte:head>
	<title>
		{profile
			? `${shownName}${label[tab]} · ${NAME}`
			: failed?.missing
				? pageTitle('Not found')
				: pageTitle('Profile')}
	</title>
</svelte:head>

<div
	class="page"
	class:bleed={!bare && !!profile && profile.banner_layout !== 'vertical'}
	class:coloured={!!colour}
	style={colour}
>
	{#if loading && !profile}
		<Spinner label="Loading profile" />
	{:else if failed && !failed.missing}
		<LoadFailed {failed} onretry={() => load(username)} />
	{:else if failed || !profile}
		<Empty
			art="lost"
			title="No profile here"
			hint="It may be private, or there is no such account on {NAME}."
		>
			<a class="btn" href="/people">Everyone sharing</a>
		</Empty>
	{:else if editing}
		<div class="editor">
			<div class="editor-head">
				<a class="back faint hit" href={base}><Icon name="chevron-left" size={16} /> Profile</a>
				<h1>Edit profile</h1>
				<a class="btn primary" href={base}>Done</a>
			</div>
			<ProfileSettings />
		</div>
	{:else}
		<div class="profile" class:vertical={!bare && profile.banner_layout === 'vertical'}>
			{#if !bare}<ProfileHeader {profile} {tab} />{/if}
			<div class="tab-body">
				{@render children(profile)}
			</div>
		</div>
	{/if}
</div>

<style>
	.editor {
		max-width: 960px;
		margin: 0 auto;
		padding-top: 8px;
	}

	.bleed .editor {
		padding-inline: var(--page-pad);
	}

	.editor-head {
		display: grid;
		grid-template-columns: 1fr auto;
		align-items: end;
		gap: 4px 16px;
		margin-bottom: 22px;
	}

	.editor-head .back {
		grid-column: 1 / -1;
		display: inline-flex;
		align-items: center;
		gap: 4px;
		width: fit-content;
		font-size: 0.86rem;
		text-decoration: none;
	}

	/* Across the top, the banner runs from edge to edge of the window, past
	   the page's 1440px, as a title page's picture does; what is under it
	   keeps the page's column. */
	.page.bleed {
		max-width: none;
		padding-inline: 0;
	}

	.bleed .tab-body {
		max-width: 1440px;
		margin-inline: auto;
		padding-inline: var(--page-pad);
	}

	/* Vertical on a wide screen: the banner column on the left, the tabs and
	   what they show beside it (ProfileHeader puts its parts in the areas). */
	@media (min-width: 900px) {
		.profile.vertical {
			display: grid;
			/* The column itself is pinned to the screen (ProfileHeader); the
			   grid keeps its place free beside the tabs. */
			--side-w: clamp(240px, 24vw, 330px);
			grid-template-columns: var(--side-w) minmax(0, 1fr);
			grid-template-rows: auto 1fr;
			grid-template-areas:
				'side tabs'
				'side body';
			column-gap: clamp(20px, 3vw, 40px);
			align-items: start;
		}

		.profile.vertical .tab-body {
			grid-area: body;
			min-width: 0;
		}
	}

	.tab-body {
		animation: tab-in 320ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
	}

	@keyframes tab-in {
		from {
			opacity: 0;
			transform: translateY(6px);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.tab-body {
			animation: none;
		}
	}
</style>
