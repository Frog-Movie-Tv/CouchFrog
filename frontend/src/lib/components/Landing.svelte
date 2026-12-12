<script lang="ts">
	/**
	 * The front page for someone signed out: what this is, a way to look
	 * around before joining, and what people are watching right now. Every
	 * row comes from `/api/front`, through the same listing rules as search.
	 */
	import { goto } from '$app/navigation';
	import { BRAND, NAME, pageTitle } from '#lib/brand';
	import { api } from '#lib/api';
	import Icon from '#lib/components/Icon.svelte';
	import Logo from '#lib/components/Logo.svelte';
	import Poster from '#lib/components/Poster.svelte';
	import Rail from '#lib/components/Rail.svelte';
	import RailSkeleton from '#lib/components/RailSkeleton.svelte';
	import Later from '#lib/components/Later.svelte';
	import { uniqueBy } from '#lib/unique';
	import { titleKey } from '#lib/titles';
	import type { FrontRow } from '#lib/types';

	// A visitor's page arrives with the heading already drawn, under the
	// waiting mark. Taken out here, before the layout clears the mark, and
	// put where the hero's heading goes: the same element, so the browser
	// draws the page's largest words once and not again when the app starts.
	const written = document.querySelector<HTMLElement>('#splash .front-title');
	written?.remove();
	const place = (slot: HTMLElement) => {
		if (written) slot.append(written);
	};

	const FEATURES = [
		{
			icon: 'film',
			title: 'Track everything',
			text: 'Films, shows, anime, manga and books in one library. Tick an episode the moment it ends.'
		},
		{
			icon: 'books',
			title: 'Shelves',
			text: 'Collections of your own, drawn as a bookcase. Fill one by hand or let rules do it.'
		},
		{
			icon: 'calendar',
			title: 'Airing calendar',
			text: 'Every episode this week, at the time it airs where you are.'
		},
		{
			icon: 'chart',
			title: 'Stats',
			text: 'Hours watched, favourite genres, streaks, and a year in review.'
		}
	] as const;

	const KINDS = [
		{ id: 'all', label: 'All' },
		{ id: 'movies', label: 'Films' },
		{ id: 'shows', label: 'Shows' },
		{ id: 'anime', label: 'Anime' },
		{ id: 'manga', label: 'Manga' },
		{ id: 'books', label: 'Books' }
	] as const;

	let rows = $state<FrontRow[] | null>(null);
	let q = $state('');
	let kind = $state<(typeof KINDS)[number]['id']>('all');

	$effect(() => {
		api
			.front()
			.then((r) => (rows = r.rows.filter((row) => row.items.length > 0)))
			.catch(() => (rows = []));
	});

	function search(e: SubmitEvent) {
		e.preventDefault();
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- built and read here, never state
		const params = new URLSearchParams();
		if (q.trim()) params.set('q', q.trim());
		if (kind !== 'all') params.set('type', kind);
		const query = params.toString();
		void goto(query ? `/search?${query}` : '/search');
	}
</script>

<svelte:head>
	<title>{pageTitle()}</title>
</svelte:head>

<div class="landing">
	<section class="hero">
		<Logo size={64} word />
		{#if written}
			<div class="written" {@attach place}></div>
		{:else}
			<h1 class="front-title">{BRAND.tagline}</h1>
		{/if}
		<p class="pitch">
			Tick off episodes, never miss a premiere, and see what your friends are watching. Free, with
			no ads.
		</p>
	</section>

	<ul class="features">
		{#each FEATURES as f (f.title)}
			<li class="card feature">
				<span class="icon"><Icon name={f.icon} size={24} /></span>
				<strong>{f.title}</strong>
				<p>{f.text}</p>
			</li>
		{/each}
	</ul>

	<form class="find card" role="search" onsubmit={search}>
		<label class="box">
			<Icon name="search" size={18} />
			<input
				type="search"
				placeholder="Search films, shows, anime, manga and books"
				aria-label="Search {NAME}"
				bind:value={q}
			/>
		</label>
		<div class="segmented" role="radiogroup" aria-label="What to search">
			{#each KINDS as k (k.id)}
				<button
					type="button"
					role="radio"
					aria-checked={kind === k.id}
					class:on={kind === k.id}
					onclick={() => (kind = k.id)}>{k.label}</button
				>
			{/each}
		</div>
		<button class="btn primary" type="submit">Search</button>
	</form>

	<div class="rows">
		{#if rows === null}
			<RailSkeleton />
			<RailSkeleton />
		{:else}
			{#each rows as row (row.id)}
				<Later>
					{#snippet waiting()}<RailSkeleton />{/snippet}
					<Rail title={row.name}>
						{#each uniqueBy(row.items, titleKey) as item (titleKey(item))}
							<Poster
								kind={item.kind}
								ref={item}
								name={item.name}
								posterPath={item.poster_path}
								fallbackPath={item.backdrop_path}
								year={item.year}
							/>
						{/each}
					</Rail>
				</Later>
			{/each}
		{/if}
	</div>

	<section class="join card">
		<strong>Your couch is waiting.</strong>
		<a class="btn primary" href="/signup">Sign up free</a>
	</section>
</div>

<style>
	.landing {
		display: grid;
		/* A rail is as wide as all its cards; the column holds it to the page. */
		grid-template-columns: minmax(0, 1fr);
		gap: 36px;
		padding: 24px var(--page-pad) 12px;
		max-width: 1400px;
		margin: 0 auto;
	}

	/* The bar floats over the top of the page, so the hero starts well below
	   it: the bar's logo and the hero's never read as a pair. */
	.hero {
		display: grid;
		justify-items: center;
		gap: 14px;
		padding: 88px 0 8px;
		text-align: center;
	}

	/* The heading itself is `.front-title` in app.css. */
	.written {
		display: contents;
	}

	.pitch {
		margin: 0;
		max-width: 52ch;
		color: var(--text-dim);
		font-size: 1.05rem;
		text-wrap: balance;
	}

	.features {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		/* Four across, two by two, or one above another: never three and one. */
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 16px;
	}

	@media (max-width: 1100px) {
		.features {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}

	@media (max-width: 560px) {
		.features {
			grid-template-columns: minmax(0, 1fr);
		}
	}

	/* The four features lift off the page: a lit edge, the accent glowing in
	   one corner and a little rise under the pointer. */
	.feature {
		position: relative;
		display: grid;
		align-content: start;
		gap: 8px;
		padding: 24px;
		overflow: hidden;
		border-color: var(--line-strong);
		background:
			radial-gradient(120% 90% at 0% 0%, var(--accent-soft), transparent 60%), var(--bg-elev);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-2);
		transition:
			transform var(--fast) var(--ease),
			border-color var(--fast) var(--ease);
	}

	.feature:hover {
		transform: translateY(-3px);
		border-color: color-mix(in srgb, var(--accent) 45%, transparent);
	}

	.feature strong {
		font-size: 1.08rem;
	}

	.features .icon {
		display: grid;
		place-items: center;
		width: 46px;
		height: 46px;
		margin-bottom: 8px;
		border-radius: 14px;
		background: var(--accent);
		color: var(--accent-ink);
		box-shadow: 0 8px 20px -8px var(--accent);
	}

	@media (prefers-reduced-motion: reduce) {
		.feature:hover {
			transform: none;
		}
	}

	.features p {
		margin: 0;
		color: var(--text-dim);
		font-size: 0.92rem;
		line-height: 1.45;
	}

	.find {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
		padding: 12px;
	}

	.box {
		flex: 1 1 260px;
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
		padding: 0 12px;
		border-radius: var(--radius-sm);
		background: var(--bg-elev-2);
		color: var(--text-dim);
	}

	.box input {
		flex: 1;
		min-width: 0;
		height: 42px;
		border: 0;
		background: none;
		color: var(--text);
		font: inherit;
		outline: none;
	}

	.rows {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 28px;
	}

	.join {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		padding: 20px 24px;
	}

	.join strong {
		font-family: var(--font-display);
		font-size: 1.25rem;
	}

	@media (max-width: 760px) {
		.hero {
			padding-top: 64px;
		}

		.find .segmented {
			overflow-x: auto;
			max-width: 100%;
		}
	}
</style>
