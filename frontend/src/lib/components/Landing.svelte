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
			icon: 'check',
			title: 'Track everything',
			text: 'Films, shows, anime, manga, comics and books in one library. Tick an episode the moment it ends.'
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
			icon: 'star',
			title: 'Stats',
			text: 'Hours watched, favourite genres, streaks, and a year in review.'
		}
	] as const;

	/** Where a row's "See all" leads: Search, before anything is typed, lists
	 *  the same titles for that kind and goes on past the row's eighteen. */
	const ALL: Record<string, string> = {
		'trending-films': '/search?type=movies',
		'trending-shows': '/search?type=shows',
		'season-anime': '/search?type=anime',
		'popular-manga': '/search?type=manga',
		'all-time': '/search?list=top'
	};

	let rows = $state<FrontRow[] | null>(null);
	let q = $state('');

	$effect(() => {
		api
			.front()
			.then((r) => (rows = r.rows.filter((row) => row.items.length > 0)))
			.catch(() => (rows = []));
	});

	function search(e: SubmitEvent) {
		e.preventDefault();
		const words = q.trim();
		void goto(words ? `/search?q=${encodeURIComponent(words)}` : '/search');
	}
</script>

<svelte:head>
	<title>{pageTitle()}</title>
</svelte:head>

<div class="landing">
	<section class="hero">
		<!-- A phone's Home has the name at its top left already (the layout's). -->
		<span class="name"><Logo size={52} word /></span>
		{#if written}
			<div class="written" {@attach place}></div>
		{:else}
			<h1 class="front-title">{BRAND.tagline}</h1>
		{/if}
		<p class="pitch">
			Tick off episodes, never miss a premiere, and see what your friends are watching. Free, with
			no ads.
		</p>
		<div class="start">
			<a class="btn primary large" href="/signup">Create account</a>
			<a class="btn large" href="/login">Sign in</a>
		</div>
	</section>

	<ul class="features">
		{#each FEATURES as f (f.title)}
			<li class="feature">
				<Icon name={f.icon} size={24} />
				<strong>{f.title}</strong>
				<p>{f.text}</p>
			</li>
		{/each}
	</ul>

	<form class="find" role="search" onsubmit={search}>
		<label class="box">
			<Icon name="search" size={18} />
			<input
				type="search"
				enterkeyhint="search"
				placeholder="Search films, shows, anime, manga, comics and books"
				aria-label="Search {NAME}"
				bind:value={q}
			/>
		</label>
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
						{#snippet action()}
							{#if ALL[row.id]}
								<a class="all" href={ALL[row.id]} aria-label="See all: {row.name}">See all</a>
							{/if}
						{/snippet}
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

	<section class="join">
		<strong>Your couch is waiting.</strong>
		<a class="btn primary" href="/signup">Create account</a>
	</section>
</div>

<style>
	/* The frame's column: 1280 wide in a 1440 screen, 36px under the bar. */
	.landing {
		display: grid;
		/* A rail is as wide as all its cards; the column holds it to the page. */
		grid-template-columns: minmax(0, 1fr);
		gap: 22px;
		max-width: 1440px;
		margin: 0 auto;
		padding: calc(var(--header-h) + 36px) var(--page-pad) 12px;
	}

	.hero {
		display: grid;
		justify-items: center;
		gap: 14px;
		text-align: center;
	}

	.name {
		display: block;
		line-height: 0;
	}

	/* The wordmark at the frame's 34px beside a 52px frog. */
	.name :global(.logo) {
		gap: 11px;
	}

	.name :global(.word) {
		font-size: 2.125rem;
	}

	/* The heading itself is `.front-title` in app.css. */
	.written {
		display: contents;
	}

	.pitch {
		margin: 0;
		max-width: 760px;
		color: var(--text-dim);
		font-size: 1.0625rem;
		line-height: 25px;
	}

	.start {
		display: flex;
		justify-content: center;
		gap: 12px;
	}

	.start .btn {
		min-width: 130px;
	}

	.start .primary {
		min-width: 190px;
	}

	.features {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		/* Four across, two by two, or one above another: never three and one.
		   Each is as tall as its own words. */
		grid-template-columns: repeat(4, minmax(0, 1fr));
		align-items: start;
		gap: 16px;
	}

	.feature {
		display: grid;
		justify-items: start;
		gap: 6px;
		padding: 18px;
		border: 1px solid var(--line);
		border-radius: 18px;
		background: var(--bg-elev);
	}

	.feature :global(.icon) {
		color: var(--accent-tint);
	}

	.feature strong {
		font-size: 1rem;
		font-weight: 600;
		line-height: 19px;
	}

	.feature p {
		margin: 0;
		color: var(--text-dim);
		font-size: 0.8125rem;
		line-height: 19px;
	}

	.find {
		display: flex;
		align-items: center;
		gap: 12px;
	}

	.box {
		flex: 1;
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
		height: 46px;
		padding: 0 14px;
		border: 1px solid color-mix(in srgb, var(--text) 10%, transparent);
		border-radius: var(--radius-sm);
		background: var(--bg-elev-2);
		color: var(--text-faint);
	}

	.box:focus-within {
		border-color: color-mix(in srgb, var(--accent) 80%, transparent);
	}

	.box input {
		flex: 1;
		min-width: 0;
		height: 100%;
		border: 0;
		background: none;
		color: var(--text);
		font: inherit;
		font-size: 0.9375rem;
		text-overflow: ellipsis;
		outline: none;
	}

	.box input::placeholder {
		color: var(--text-faint);
	}

	.find .btn {
		min-width: 108px;
		min-height: 46px;
	}

	.rows {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
	}

	/* A row's heading at the frame's size, whatever a rail's own is. */
	.rows :global(.section-head h2) {
		font-size: 1.375rem;
	}

	.all {
		color: var(--accent);
		font-size: 0.8125rem;
		font-weight: 600;
	}

	.all:hover {
		text-decoration: underline;
	}

	.join {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		padding: 16px 18px;
		border: 1px solid var(--line);
		border-radius: 18px;
		background: var(--bg-elev);
	}

	.join strong {
		font-size: 1rem;
		font-weight: 600;
	}

	@media (max-width: 1100px) {
		.features {
			grid-template-columns: repeat(2, minmax(0, 1fr));
			align-items: stretch;
		}
	}

	/* A phone: everything from the left edge, under the name the layout
	   draws at the top, and the search field before the four features. */
	@media (max-width: 760px) {
		.landing {
			gap: 12px;
			padding-top: calc(var(--header-h) + 54px);
		}

		.hero {
			justify-items: stretch;
			gap: 12px;
			text-align: left;
		}

		.name {
			display: none;
		}

		.pitch {
			font-size: 0.875rem;
			line-height: 20px;
		}

		.start {
			display: grid;
			grid-template-columns: 10fr 7fr;
			gap: 10px;
		}

		.start .btn {
			min-width: 0;
			min-height: 46px;
			padding: 0 10px;
			font-size: 0.875rem;
		}

		.find {
			order: -1;
		}

		.hero {
			order: -2;
		}

		/* Search is the keyboard's own key here. */
		.find .btn {
			display: none;
		}

		.box input {
			font-size: 0.875rem;
		}

		.features {
			gap: 10px;
		}

		.feature {
			padding: 12px;
		}

		.rows :global(.section-head h2) {
			font-size: 1.125rem;
		}

		/* A phone's row is swiped; Search is a tab away. */
		.all {
			display: none;
		}

		.feature :global(.icon) {
			width: 20px;
			height: 20px;
		}

		.feature strong {
			font-size: 0.875rem;
			line-height: 17px;
		}

		/* Three lines each, so the four stay one size. */
		.feature p {
			display: -webkit-box;
			overflow: hidden;
			font-size: 0.75rem;
			line-height: 16px;
			-webkit-box-orient: vertical;
			-webkit-line-clamp: 3;
			line-clamp: 3;
		}
	}
</style>
