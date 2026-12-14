<script lang="ts">
	import { NAME, pageTitle } from '#lib/brand';
	import { api, img, MORE_PAUSE, isAbort } from '#lib/api';
	import Avatar from '#lib/components/Avatar.svelte';
	import Badges from '#lib/components/Badges.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import Icon from '#lib/components/Icon.svelte';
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
	const members = $derived(q.length >= 2 ? (found ?? []) : others);

	async function toggleFollow(person: PersonSummary) {
		pending = person.username;
		const on = !person.following;
		try {
			await (on ? api.follow(person.username) : api.unfollow(person.username));
			for (const list of [profiles, found ?? []]) {
				const hit = list.find((p) => p.username === person.username);
				if (hit) hit.following = on;
			}
			if (on && !profiles.some((p) => p.username === person.username)) {
				profiles = [...profiles, { ...person, following: true }];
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
	<li>
		<a class="person" href="/people/{encodeURIComponent(person.username)}">
			<Avatar
				src={person.avatar
					? `/api/profiles/${encodeURIComponent(person.username)}/images/avatar`
					: null}
				name={person.username}
				size={48}
			/>
			<span class="who">
				<span class="name">
					<strong>{person.display_name ?? person.username}</strong>
					<Badges badges={person.badges ?? []} size={18} still />
				</span>
				<span class="faint"
					>@{person.username}{#if person.follows_you}
						· Follows you{/if}</span
				>
			</span>
		</a>
		<button
			class="btn follow"
			class:primary={!person.following}
			disabled={pending === person.username}
			aria-label="{person.following ? 'Unfollow' : 'Follow'} {person.display_name ??
				person.username}"
			onclick={() => toggleFollow(person)}>{person.following ? 'Following' : 'Follow'}</button
		>
	</li>
{/snippet}

<div class="page">
	<div class="column">
		<h1>People</h1>

		<div class="searchbar">
			<Icon name="search" size={19} />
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

		{#if loading}
			<Spinner label="Loading people" />
		{:else if failed && !q}
			<LoadFailed {failed} onretry={loadProfiles} />
		{:else if !q && others.length === 0}
			<Empty
				art="rest"
				title="Find your people"
				hint="Search for someone by name and follow them. What they watch shows up in Activity."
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
				<ul class="people list-pane">
					{#each members as person (person.username)}{@render member(person)}{/each}
				</ul>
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
</div>

<style>
	.column {
		max-width: 640px;
		margin: 0 auto;
	}

	/* The page's name at the size every other page wears it. */
	.column > h1 {
		font-size: clamp(2.4rem, 4.8vw, 3.6rem);
		letter-spacing: -0.04em;
	}

	.searchbar {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 0 16px;
		margin: 16px 0 20px;
		background: var(--bg-elev);
		background-image: var(--grain);
		border: 1px solid var(--line-strong);
		border-radius: var(--radius-pill);
		box-shadow: inset 0 1px 0 var(--shine);
		transition: border-color var(--fast) var(--ease);
	}

	.searchbar:focus-within {
		border-color: var(--accent);
	}

	.searchbar input {
		flex: 1;
		min-width: 0;
		padding: 14px 0;
		background: none;
		border: none;
		outline: none;
		color: var(--text);
		font: inherit;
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

	/* Everyone in one pane, a hairline between each. */
	.people {
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.person {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 10px 14px;
		color: inherit;
		text-decoration: none;
		transition: background var(--fast) var(--ease);
	}

	.person:hover {
		background: var(--bg-hover);
	}

	.people li {
		display: flex;
		align-items: center;
	}

	.people li .person {
		flex: 1;
		min-width: 0;
	}

	.follow {
		flex: none;
		min-height: 32px;
		margin-right: 14px;
		padding: 0 14px;
		font-size: 0.82rem;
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

	.who .faint {
		font-size: 0.8rem;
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
</style>
