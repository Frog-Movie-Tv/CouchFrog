<script lang="ts">
	import { page } from '$app/state';
	import { addMany } from '#lib/add';
	import Score from '#lib/components/Score.svelte';
	import { api, img } from '#lib/api';
	import Avatar from '#lib/components/Avatar.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import Poster from '#lib/components/Poster.svelte';
	import ProfileShell from '#lib/components/ProfileShell.svelte';
	import Rail from '#lib/components/Rail.svelte';
	import Select from '#lib/components/Select.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { session } from '#lib/session.svelte';
	import { titleHref } from '#lib/titles';
	import { type Comparison, KIND_LABEL, type Profile } from '#lib/types';

	const username = $derived(page.params.username ?? '');
	let compared = $state<Comparison | null>(null);
	let failed = $state(false);

	function load(name: string) {
		failed = false;
		void api
			.profileCompare(name)
			.then((c) => {
				if (name === username) compared = c;
			})
			.catch(() => (failed = true));
	}

	/** Your own profile has nothing to compare, so nothing is asked. */
	const own = $derived(session.status?.username?.toLowerCase() === username.toLowerCase());

	$effect(() => {
		compared = null;
		if (!own) load(username);
	});

	const firstName = (p: Profile) => p.display_name || p.username;

	/** How the titles you both have are ordered. */
	let sort = $state('apart');
	const apart = (b: Comparison['both'][number]) =>
		b.mine.rating === null || b.theirs.rating === null
			? -1
			: Math.abs(b.mine.rating - b.theirs.rating);
	const both = $derived.by(() => {
		const list = [...(compared?.both ?? [])];
		if (sort === 'apart') list.sort((a, b) => apart(b) - apart(a));
		else if (sort === 'close')
			// Unrated pairs last either way.
			list.sort((a, b) => (apart(a) < 0 ? 1 : apart(b) < 0 ? -1 : apart(a) - apart(b)));
		else if (sort === 'mine') list.sort((a, b) => (b.mine.rating ?? -1) - (a.mine.rating ?? -1));
		else list.sort((a, b) => a.title.name.localeCompare(b.title.name));
		return list;
	});

	/** The first few of theirs, offered for the watchlist in one press. */
	const offer = $derived((compared?.only_theirs ?? []).slice(0, 4));
	let adding = $state(false);
	async function addOffer() {
		adding = true;
		try {
			await addMany(offer, 'planned', () => load(username));
		} finally {
			adding = false;
		}
	}
</script>

<ProfileShell tab="compare" bare>
	{#snippet children(profile: Profile)}
		{@const base = `/people/${encodeURIComponent(profile.username)}`}
		{@const name = firstName(profile)}
		<PhoneHead title="You and {name}" back={base} />
		<a class="back" href={base}><Icon name="chevron-left" size={15} /> {name}</a>

		{#if own}
			<Empty art="rest" title="Nothing to compare" hint="This is your own profile." />
		{:else if failed}
			<Empty art="rest" title="This could not be compared" hint="Try again in a minute." />
		{:else if !compared}
			<Spinner label="Comparing" />
		{:else}
			<div class="layout">
				<div class="main">
					<div class="top">
						<h1>You and {name}</h1>
						<div
							class="match"
							title={compared.taste
								? `From ${compared.taste.shared} titles you both rated`
								: 'Rate five of the same titles to see one'}
						>
							<Avatar
								src={session.status?.avatar}
								name={session.status?.username ?? ''}
								size={64}
							/>
							<span class="percent">
								<strong>{compared.taste ? `${compared.taste.percent}%` : '—'}</strong>
								<span>taste match</span>
							</span>
							<Avatar src={profile.avatar} name={profile.username} size={64} />
						</div>
					</div>

					<div class="summary">
						<div class="figure card">
							<strong>{compared.both.length}</strong>
							<span>You both have</span>
						</div>
						<div class="figure card">
							<strong>{compared.only_mine.length}</strong>
							<span>Only you</span>
						</div>
						<div class="figure card">
							<strong>{compared.only_theirs.length}</strong>
							<span>Only {name}</span>
						</div>
					</div>

					{#if both.length}
						<section class="block">
							<div class="section-head">
								<h2>You both have</h2>
								<Select
									label="Order"
									value={sort}
									options={[
										{ value: 'apart', label: 'Biggest difference' },
										{ value: 'close', label: 'Closest' },
										{ value: 'mine', label: 'Your rating' },
										{ value: 'name', label: 'Name' }
									]}
									onchange={(v) => (sort = v)}
								/>
							</div>
							<ul class="both">
								{#each both as b (b.title.id)}
									{@const src = img(b.title.poster_path, 'w185')}
									<li>
										<a href={titleHref(b.title) ?? `/t/${b.title.id}`} class="pair card">
											<span class="cover"
												>{#if src}<img {src} alt="" loading="lazy" />{/if}</span
											>
											<span class="title">
												<strong>{b.title.name}</strong>
												<span class="faint">{KIND_LABEL[b.title.kind]}</span>
											</span>
											<span class="side">
												<span class="eyebrow">You</span>
												<b><Score value={b.mine.rating} empty="—" /></b>
											</span>
											<span class="side">
												<span class="eyebrow">{name}</span>
												<b><Score value={b.theirs.rating} empty="—" /></b>
											</span>
										</a>
									</li>
								{/each}
							</ul>
						</section>
					{/if}

					{#if compared.together.length}
						<section class="block">
							<Rail title="Watched together">
								{#each compared.together.slice(0, 60) as t (t.id)}
									<Poster kind={t.kind} ref={t} name={t.name} posterPath={t.poster_path} />
								{/each}
							</Rail>
						</section>
					{/if}

					{#if compared.only_theirs.length > offer.length}
						<section class="block">
							<Rail title="Only {name} has">
								{#each compared.only_theirs.slice(0, 60) as t (t.id)}
									<Poster
										kind={t.kind}
										ref={t}
										name={t.name}
										posterPath={t.poster_path}
										rating={t.rating}
									/>
								{/each}
							</Rail>
						</section>
					{/if}

					{#if compared.only_mine.length}
						<section class="block">
							<Rail title="Only you have">
								{#each compared.only_mine.slice(0, 60) as t (t.id)}
									<Poster
										kind={t.kind}
										ref={t}
										name={t.name}
										posterPath={t.poster_path}
										rating={t.rating}
									/>
								{/each}
							</Rail>
						</section>
					{/if}
				</div>

				{#if offer.length}
					<aside class="card panel">
						<h2>{name} has, you do not</h2>
						<div class="offer">
							{#each offer as t (t.id)}
								<Poster kind={t.kind} ref={t} name={t.name} posterPath={t.poster_path} />
							{/each}
						</div>
						<button class="btn on wide" disabled={adding} onclick={addOffer}>
							<Icon name="plus" size={16} />
							Add these to my watchlist
						</button>
					</aside>
				{/if}
			</div>
		{/if}
	{/snippet}
</ProfileShell>

<style>
	.back {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		margin-bottom: 14px;
		font-size: 0.875rem;
		font-weight: 600;
		color: var(--accent-tint);
		text-decoration: none;
	}

	.layout {
		display: grid;
		gap: 24px 40px;
	}

	.main {
		min-width: 0;
	}

	@media (min-width: 1000px) {
		.layout {
			grid-template-columns: minmax(0, 820fr) minmax(0, 420fr);
			align-items: start;
		}

		/* Level with the figures, under the page's name. */
		.panel {
			margin-top: 42px;
		}
	}

	.top {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 20px;
		margin-bottom: 14px;
	}

	.top h1 {
		font-size: 2.5rem;
		font-weight: 700;
		line-height: 1.15;
	}

	.match {
		flex: none;
		display: flex;
		align-items: center;
		gap: 24px;
	}

	.percent {
		display: grid;
		justify-items: center;
		font-size: 0.75rem;
		color: var(--text-dim);
	}

	.percent strong {
		font-size: 2.75rem;
		font-weight: 700;
		line-height: 1.05;
		color: var(--accent-tint);
	}

	.summary {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 14px;
		margin-bottom: 20px;
	}

	.figure {
		display: grid;
		gap: 2px;
		padding: 16px;
		font-size: 0.8125rem;
		color: var(--text-dim);
	}

	.figure strong {
		font-size: 1.875rem;
		font-weight: 700;
		color: var(--text);
	}

	.block {
		margin-bottom: 30px;
	}

	.both {
		list-style: none;
		display: grid;
		gap: 12px;
		margin: 0;
		padding: 0;
	}

	.pair {
		display: grid;
		grid-template-columns: 40px minmax(0, 1fr) auto auto;
		gap: 12px;
		align-items: center;
		min-height: 82px;
		padding: 10px 14px;
		color: inherit;
		text-decoration: none;
	}

	.pair:hover {
		border-color: var(--line-strong);
	}

	.title {
		display: grid;
		gap: 2px;
		min-width: 0;
		font-size: 0.75rem;
	}

	.title strong {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: 0.9375rem;
		font-weight: 600;
	}

	.cover {
		width: 40px;
		aspect-ratio: 2 / 3;
		border-radius: 8px;
		overflow: hidden;
		background: var(--bg-elev-2);
	}

	.cover img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.side {
		display: grid;
		justify-items: end;
		gap: 2px;
		min-width: 44px;
	}

	.side .eyebrow {
		max-width: 80px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: 0.625rem;
		font-weight: 600;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--text-faint);
	}

	.side b {
		font-size: 0.875rem;
		font-variant-numeric: tabular-nums;
	}

	/* Five stars fit their column on any screen, a little smaller than text. */
	.side b :global(.score-stars svg) {
		width: 12px;
		height: 12px;
	}

	.panel {
		padding: 16px;
	}

	.panel h2 {
		margin-bottom: 10px;
		font-size: 1rem;
		font-weight: 700;
	}

	.offer {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 10px;
		margin-bottom: 12px;
	}

	.wide {
		width: 100%;
		justify-content: center;
	}

	@media (max-width: 760px) {
		.back,
		.top h1 {
			display: none;
		}

		.top {
			justify-content: center;
		}

		.match :global(.avatar) {
			--size: 44px !important;
		}

		.percent strong {
			font-size: 1.75rem;
		}

		.summary {
			gap: 8px;
		}

		.figure {
			padding: 12px;
		}

		.figure strong {
			font-size: 1.375rem;
		}
	}
</style>
