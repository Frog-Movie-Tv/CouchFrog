<script lang="ts">
	import { NAME, pageTitle } from '#lib/brand';
	import { api, img, MORE_PAUSE, isAbort } from '#lib/api';
	import Avatar from '#lib/components/Avatar.svelte';
	import Badges from '#lib/components/Badges.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { failure, type Failure } from '#lib/failure';
	import { session } from '#lib/session.svelte';
	import { toasts } from '#lib/toast.svelte';
	import type { PersonResult, PersonSummary } from '#lib/types';

	let profiles = $state<PersonSummary[]>([]);
	let loading = $state(true);
	let failed = $state<Failure | null>(null);
	let term = $state('');
	let crew = $state<PersonResult[]>([]);
	let looked = $state('');
	/** Accounts found by name, from everyone here; null until asked. */
	let found = $state<PersonSummary[] | null>(null);
	let pending = $state('');

	$effect(() => {
		if (session.authenticated) loadProfiles();
	});

	function loadProfiles() {
		loading = true;
		failed = null;
		void api
			.profiles()
			.then((r) => (profiles = r.profiles))
			.catch((e) => {
				failed = failure(e, { title: 'Could not load people', hint: 'Try again in a minute.' });
			})
			.finally(() => (loading = false));
	}

	// Film and TV people and accounts come from a search; who you follow is
	// already here.
	$effect(() => {
		const q = term.trim();
		if (q.length < 2) {
			crew = [];
			found = null;
			looked = '';
			return;
		}
		const members = new AbortController();
		void api
			.profiles(q, members.signal)
			.then((r) => {
				if (term.trim() === q) found = r.profiles.filter((p) => !p.me);
			})
			.catch((e) => {
				if (!isAbort(e)) found = [];
			});
		// This search reaches AniList too, so it asks once typing pauses, and a
		// newer key calls off the one before.
		const ask = new AbortController();
		const timer = setTimeout(() => {
			void api
				.searchMore(q, ask.signal)
				.then((r) => {
					if (term.trim() === q) {
						crew = r.people;
						looked = q;
					}
				})
				.catch((e) => {
					if (!isAbort(e)) crew = [];
				});
		}, MORE_PAUSE);
		return () => {
			clearTimeout(timer);
			ask.abort();
			members.abort();
		};
	});

	const q = $derived(term.trim());
	const others = $derived(profiles.filter((p) => !p.me));
	// The chips filter whoever is listed; their counts are over everyone else here.
	let show = $state<'everyone' | 'following' | 'followers'>('everyone');
	const followingCount = $derived(others.filter((p) => p.following).length);
	const followersCount = $derived(others.filter((p) => p.follows_you).length);
	const pool = $derived(q.length >= 2 ? (found ?? []) : others);
	const members = $derived(
		show === 'following'
			? pool.filter((p) => p.following)
			: show === 'followers'
				? pool.filter((p) => p.follows_you)
				: pool
	);

	async function toggleFollow(person: PersonSummary) {
		pending = person.username;
		try {
			const now = await (person.following || person.requested
				? api.unfollow(person.username)
				: api.follow(person.username));
			for (const list of [profiles, found ?? []]) {
				const hit = list.find((p) => p.username === person.username);
				if (hit) Object.assign(hit, now);
			}
			if (now.following && !profiles.some((p) => p.username === person.username)) {
				profiles = [...profiles, { ...person, ...now }];
			}
		} catch (e) {
			toasts.error(e);
		} finally {
			pending = '';
		}
	}
	const nobody = $derived(!!q && looked === q && found !== null && !members.length && !crew.length);
</script>

<svelte:head>
	<title>{pageTitle('People')}</title>
</svelte:head>

{#snippet member(person: PersonSummary)}
	<li class="card">
		<a class="person" href="/people/{encodeURIComponent(person.username)}">
			<Avatar
				src={person.avatar
					? `/api/profiles/${encodeURIComponent(person.username)}/images/avatar`
					: null}
				name={person.username}
				size={52}
			/>
			<span class="who">
				<span class="name">
					<strong>{person.display_name ?? person.username}</strong>
					<Badges badges={person.badges ?? []} size={18} still />
				</span>
				<span class="faint"
					>@{person.username}{person.follows_you ? ' \u00b7 Follows you' : ''}{person.locked
						? ' \u00b7 Private account'
						: ''}</span
				>
			</span>
		</a>
		<button
			class="btn follow"
			class:primary={!person.following && !person.requested}
			disabled={pending === person.username}
			aria-label="{person.following
				? 'Unfollow'
				: person.requested
					? 'Take back your request to follow'
					: 'Follow'} {person.display_name ?? person.username}"
			onclick={() => toggleFollow(person)}
		>
			<Icon name={person.following ? 'check' : person.requested ? 'clock' : 'plus'} size={16} />
			{person.following ? 'Following' : person.requested ? 'Requested' : 'Follow'}
		</button>
	</li>
{/snippet}

<div class="page">
	<PhoneHead title="People" back="/" />
	<div class="top">
		<h1>People</h1>
		<div class="searchbar">
			<Icon name="search" size={18} />
			<input
				bind:value={term}
				placeholder="Search people"
				aria-label="Search people"
				autocomplete="off"
				autocapitalize="off"
				spellcheck="false"
				enterkeyhint="search"
				onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
			/>
			{#if term}
				<button class="clear hit" aria-label="Clear search" onclick={() => (term = '')}>
					<Icon name="x" size={17} />
				</button>
			{/if}
		</div>
	</div>

	<div class="chips" role="group" aria-label="Show">
		<button class="chip" class:on={show === 'everyone'} onclick={() => (show = 'everyone')}>
			Everyone
		</button>
		<button class="chip" class:on={show === 'following'} onclick={() => (show = 'following')}>
			Following {followingCount}
		</button>
		<button class="chip" class:on={show === 'followers'} onclick={() => (show = 'followers')}>
			Follow you {followersCount}
		</button>
	</div>

	{#if loading}
		<Spinner label="Loading people" />
	{:else if failed && !q}
		<LoadFailed {failed} onretry={loadProfiles} />
	{:else if !q && others.length === 0}
		<Empty
			art="rest"
			title="Find your people"
			hint="Search for someone by name and follow them. What they watch and read shows up in Activity."
		/>
	{:else if nobody}
		<Empty
			art="search"
			title="Nobody by that name"
			hint="Check the spelling, or try a first name."
		/>
	{:else}
		{#if members.length}
			{#if q}<h2>On {NAME}</h2>{/if}
			<ul class="people grid">
				{#each members as person (person.username)}{@render member(person)}{/each}
			</ul>
		{:else if !q}
			<Empty
				art="rest"
				title="Nobody here yet"
				hint="Switch to Everyone to find people to follow."
			/>
		{/if}
		{#if crew.length}
			<h2>Film and TV</h2>
			<ul class="people list-pane">
				{#each crew as p (p.id)}
					{@const src = img(p.profile_path, 'w185')}
					<li>
						<a class="person" href="/person/{p.id}">
							<span class="face">
								{#if src}<img {src} alt="" loading="lazy" />{:else}{p.name.slice(0, 1)}{/if}
							</span>
							<span class="who">
								<strong>{p.name}</strong>
								<span class="faint">{p.known_for.join(' · ') || p.department || ''}</span>
							</span>
						</a>
					</li>
				{/each}
			</ul>
		{/if}
		{#if q}
			<a class="characters" href="/search?q={encodeURIComponent(q)}&type=characters">
				Looking for a character?
			</a>
		{/if}
	{/if}
</div>

<style>
	.top {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 20px;
		margin-bottom: 20px;
	}

	.top h1 {
		font-size: 2.5rem;
		line-height: 1.2;
	}

	.searchbar {
		display: flex;
		align-items: center;
		gap: 10px;
		width: 320px;
		max-width: 100%;
		height: 46px;
		padding: 0 16px;
		background: var(--bg-elev-2);
		border: 1px solid var(--line);
		border-radius: var(--radius-btn);
		color: var(--text-faint);
		transition: border-color var(--fast) var(--ease);
	}

	.searchbar:focus-within {
		border-color: var(--accent);
	}

	.searchbar input {
		flex: 1;
		min-width: 0;
		background: none;
		border: none;
		outline: none;
		color: var(--text);
		font: inherit;
		font-size: 0.875rem;
	}

	.clear {
		display: grid;
		place-items: center;
		padding: 4px;
		background: none;
		border: none;
		color: var(--text-faint);
		cursor: pointer;
	}

	h2 {
		margin: 22px 0 8px;
		padding-left: 4px;
		font-size: 0.95rem;
		font-weight: 650;
		letter-spacing: normal;
		color: var(--text-dim);
	}

	.people {
		margin: 0;
		padding: 0;
		list-style: none;
	}

	/* Four across on a computer: a card per person with a full-width button. */
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
		gap: 16px;
		margin-top: 20px;
	}

	.grid > li {
		display: flex;
		flex-direction: column;
		gap: 14px;
		padding: 16px;
	}

	.grid .follow {
		width: 100%;
		justify-content: center;
		gap: 8px;
	}

	.person {
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
		color: inherit;
		text-decoration: none;
	}

	.list-pane .person {
		padding: 10px 14px;
		transition: background var(--fast) var(--ease);
	}

	.list-pane .person:hover {
		background: var(--bg-hover);
	}

	.list-pane li {
		display: flex;
		align-items: center;
	}

	.face {
		display: grid;
		place-items: center;
		flex: none;
		width: 48px;
		aspect-ratio: 2 / 3;
		overflow: hidden;
		border-radius: var(--radius-sm);
		background: var(--bg-elev-2);
		color: var(--text-dim);
	}

	.face img {
		width: 100%;
		height: 100%;
		object-fit: contain;
	}

	.who {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}

	.who strong,
	.who .faint {
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}

	.who strong {
		font-size: 1rem;
	}

	.who .faint {
		font-size: 0.8125rem;
	}

	.name {
		display: flex;
		align-items: center;
		gap: 6px;
		min-width: 0;
	}

	.name strong {
		min-width: 0;
	}

	.characters {
		display: inline-block;
		margin-top: 18px;
		color: var(--accent);
		font-size: 0.86rem;
		font-weight: 600;
		text-decoration: none;
	}

	@media (max-width: 760px) {
		.top {
			display: block;
			margin-bottom: 14px;
		}

		.top h1 {
			display: none;
		}

		.searchbar {
			width: 100%;
		}

		/* Rows on a phone: the person, then a small button at the right. */
		/* minmax(0, …): a plain 1fr grows with a long name kept on one line. */
		.grid {
			grid-template-columns: minmax(0, 1fr);
			gap: 10px;
		}

		.grid > li {
			flex-direction: row;
			align-items: center;
			justify-content: space-between;
			gap: 12px;
			padding: 12px 16px;
		}

		.grid .person {
			flex: 1;
		}

		.grid .follow {
			flex: none;
			width: auto;
			min-height: 36px;
			padding: 0 16px;
			font-size: 0.8125rem;
		}

		.grid .follow :global(svg) {
			display: none;
		}
	}
</style>
