<script lang="ts">
	/**
	 * The front page for someone signed out: what this is, a way to look
	 * around before joining, and what people are watching right now. Every
	 * row comes from `/api/front`, through the same listing rules as search.
	 */
	import { goto } from '$app/navigation';
	import { BRAND, FRONT_TITLE, NAME } from '#lib/brand';
	import { api, img } from '#lib/api';
	import Icon from '#lib/components/Icon.svelte';
	import Mascot from '#lib/components/Mascot.svelte';
	import PosterWall from '#lib/components/PosterWall.svelte';
	import Poster from '#lib/components/Poster.svelte';
	import Rail from '#lib/components/Rail.svelte';
	import RailSkeleton from '#lib/components/RailSkeleton.svelte';
	import Later from '#lib/components/Later.svelte';
	import { uniqueBy } from '#lib/unique';
	import { titleHref, titleKey, titleRel } from '#lib/titles';
	import { daysFrom } from '#lib/day';
	import { clockTime } from '#lib/format';
	import type { AiringItem, AiringWeek, FrontRow } from '#lib/types';

	// A visitor's page arrives with the heading already drawn, under the
	// waiting mark. Taken out here, before the layout clears the mark, and
	// put where the hero's heading goes: the same element, so the browser
	// draws the page's largest words once and not again when the app starts.
	const written = document.querySelector<HTMLElement>('#splash .front-title');
	written?.remove();
	const place = (slot: HTMLElement) => {
		if (written) slot.append(written);
	};

	/** Where someone's history can come from, as the import page names them. */
	const SOURCES = [
		'Netflix',
		'Trakt',
		'Letterboxd',
		'IMDb',
		'TV Time',
		'AniList',
		'MyAnimeList',
		'Goodreads',
		'StoryGraph'
	];

	/** Each kind there is, and Search's own list of it. */
	const KINDS = [
		{ label: 'Films', icon: 'film', href: '/search?type=movies' },
		{ label: 'Shows', icon: 'tv', href: '/search?type=shows' },
		{ label: 'Anime', icon: 'sparkle', href: '/search?type=anime' },
		{ label: 'Manga', icon: 'book-open', href: '/search?type=manga' },
		{ label: 'Comics', icon: 'layers', href: '/search?type=comics' },
		{ label: 'Books', icon: 'books', href: '/search?type=books' }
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
	let soon = $state<AiringItem[]>([]);
	let q = $state('');

	/** The rows' covers dealt out in turn, so films, shows, anime and manga
	 *  mix in the wall and on the shelf. */
	const mixed = $derived.by(() => {
		const lists = (rows ?? []).map((r) => r.items.filter((i) => i.poster_path));
		const dealt = Array.from({ length: 18 }, (_, n) => lists.flatMap((l) => l[n] ?? [])).flat();
		return uniqueBy(dealt, titleKey);
	});
	const wall = $derived(mixed.slice(0, 25).map((i) => i.poster_path!));
	const shelf = $derived(mixed.slice(5, 10));
	/** A show with a wide picture, to be part way through. */
	const watching = $derived(
		rows?.flatMap((r) => r.items).find((i) => i.kind === 'tv' && i.backdrop_path)
	);
	/** An example year; nobody's own. */
	const MONTHS = [38, 52, 30, 64, 46, 72, 58, 100, 50, 66, 80, 60];

	/** Three shows people know, over the days ahead: Airing is every show
	 *  there is, and by itself leads with whatever soap is on tonight. */
	function premieres(week: AiringWeek): AiringItem[] {
		const known = new Set(
			(rows ?? []).flatMap((r) => r.items.filter((i) => i.kind === 'tv').map((i) => i.tmdb_id))
		);
		const now = Date.now();
		const taken: number[] = [];
		const days = week.days.map((day) =>
			day.items.filter(
				(i) => known.has(i.tmdb_id) && i.poster_path && i.air_at && Date.parse(i.air_at) > now
			)
		);
		const out: AiringItem[] = [];
		// One a day first, then a second from each.
		for (let turn = 0; turn < 3 && out.length < 3; turn++) {
			for (const day of days) {
				const next = day.find((i) => !taken.includes(i.tmdb_id));
				if (!next || out.length >= 3) continue;
				taken.push(next.tmdb_id);
				out.push(next);
			}
		}
		return out.sort((a, b) => Date.parse(a.air_at!) - Date.parse(b.air_at!));
	}

	/** "Today", "Tomorrow", or the day's name. */
	function dayName(at: string): string {
		const away = daysFrom(at);
		if (away === 0) return 'Today';
		if (away === 1) return 'Tomorrow';
		return new Date(at).toLocaleDateString('en-GB', { weekday: 'long' });
	}

	$effect(() => {
		api
			.front()
			.then((r) => (rows = r.rows.filter((row) => row.items.length > 0)))
			.catch(() => (rows = []))
			.then(() => api.airing({}))
			.then((week) => (soon = premieres(week)))
			.catch(() => {
				// The scene stands on its words.
			});
	});

	function search(e: SubmitEvent) {
		e.preventDefault();
		const words = q.trim();
		void goto(words ? `/search?q=${encodeURIComponent(words)}` : '/search');
	}
</script>

<svelte:head>
	<title>{FRONT_TITLE}</title>
</svelte:head>

<div class="landing">
	<section class="hero">
		<div class="behind"><PosterWall posters={wall} /></div>
		<div class="say">
			{#if written}
				<div class="written" {@attach place}></div>
			{:else}
				<h1 class="front-title">{BRAND.tagline}</h1>
			{/if}
			<p class="pitch">
				Know what to watch next, never miss a premiere, and see what your friends are into.
			</p>
			<div class="start">
				<a class="btn primary large" href="/signup">Create account</a>
				<a class="btn large" href="/login">Sign in</a>
			</div>
			<p class="free">Free, with no ads.</p>
		</div>
	</section>

	<form class="find" role="search" onsubmit={search}>
		<label class="box">
			<Icon name="search" size={18} />
			<input
				type="search"
				enterkeyhint="search"
				placeholder="Search any title"
				aria-label="Search {NAME}"
				bind:value={q}
			/>
		</label>
		<nav class="kinds" aria-label="Browse">
			{#each KINDS as kind (kind.label)}
				<a href={kind.href}><Icon name={kind.icon} size={18} />{kind.label}</a>
			{/each}
		</nav>
	</form>

	<div class="scenes">
		<section class="scene wide">
			<div class="look going" aria-hidden="true">
				{#if watching?.backdrop_path}
					<img class="backdrop" src={img(watching.backdrop_path, 'w780')} alt="" loading="lazy" />
				{/if}
				<div class="next">
					<span class="what">
						<small>Up next</small>
						<b>{watching?.name ?? ''}</b>
						<span class="bar"><i></i></span>
					</span>
					<span class="tick"><Icon name="check" size={24} /></span>
				</div>
			</div>
			<h2>Pick up where you left off</h2>
			<p>One tap marks an episode, a chapter or an issue. The next one is always waiting.</p>
		</section>

		<section class="scene">
			<div class="look tonight">
				{#each soon as item (item.tmdb_id)}
					<a href={titleHref(item)} rel={titleRel(titleHref(item))}>
						<img src={img(item.poster_path, 'w185')} alt="" loading="lazy" />
						<span class="which"><b>{item.name}</b><small>{dayName(item.air_at!)}</small></span>
						<time datetime={item.air_at}>{clockTime(item.air_at)}</time>
					</a>
				{:else}
					<span class="big" aria-hidden="true"><Icon name="calendar" size={72} /></span>
				{/each}
			</div>
			<h2>Know when it airs</h2>
			<p>Every episode this week, at the time it airs where you are.</p>
		</section>

		<section class="scene">
			<div class="look year" aria-hidden="true">
				<div class="figures">
					<span><b>214</b>hours</span>
					<span><b>48</b>films</span>
					<span><b>12</b>day streak</span>
				</div>
				<div class="bars">
					{#each MONTHS as height, i (i)}
						<i style:height="{height}%" style:--n={i}></i>
					{/each}
				</div>
			</div>
			<h2>See your year in numbers</h2>
			<p>Hours, streaks and favourites, and a year in review to share.</p>
		</section>

		<section class="scene wide">
			<div class="look shelf" aria-hidden="true">
				{#each shelf as item, i (titleKey(item))}
					<span class="cover" class:seen={i === 0} class:up={i === 1}>
						<img src={img(item.poster_path, 'w342')} alt="" loading="lazy" />
						{#if i === 0}<em><Icon name="check" size={14} /></em>{/if}
						{#if i === 1}<strong>Next</strong>{/if}
					</span>
				{/each}
			</div>
			<h2>Build your own collections</h2>
			<p>Group titles your way, by hand or by rule, and see what comes next in each.</p>
		</section>

		<section class="scene full">
			<div>
				<h2>Bring your history with you</h2>
				<p>Import what you have already watched and read, and export it any time.</p>
			</div>
			<ul>
				{#each SOURCES as source (source)}<li>{source}</li>{/each}
			</ul>
		</section>
	</div>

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
		<Mascot pose="wave" size={132} wear="classic" />
		<h2>Your couch is waiting.</h2>
		<a class="btn primary large" href="/signup">Create account</a>
	</section>
</div>

<style>
	.landing {
		display: grid;
		/* A rail is as wide as all its cards; the column holds it to the page. */
		grid-template-columns: minmax(0, 1fr);
		gap: 28px;
		max-width: 1440px;
		margin: 0 auto;
		padding: 0 var(--page-pad) 12px;
	}

	/* Words on the left, the wall of covers on the right, running under the
	   bar and off the screen's edge. */
	.hero {
		position: relative;
		display: grid;
		align-items: start;
		min-height: 640px;
		padding-top: calc(var(--header-h) + 112px);
	}

	.behind {
		position: absolute;
		inset: 0 calc(50% - 50vw) 0 46%;
		mask-image:
			linear-gradient(to right, transparent, #000 34%),
			linear-gradient(to top, transparent, #000 26%);
		mask-composite: intersect;
	}

	.behind :global(.wall) {
		inset: 0;
	}

	.say {
		position: relative;
		max-width: 600px;
	}

	/* The heading itself is `.front-title` in app.css. */
	.written {
		display: contents;
	}

	.pitch {
		margin: 20px 0 0;
		max-width: 480px;
		color: var(--text-dim);
		font-size: 1.1875rem;
		line-height: 29px;
	}

	.start {
		display: flex;
		gap: 12px;
		margin-top: 28px;
	}

	.start .btn {
		min-width: 130px;
		min-height: 52px;
	}

	.start .primary {
		min-width: 200px;
	}

	.free {
		margin: 14px 0 0;
		color: var(--text-faint);
		font-size: 0.875rem;
	}

	.find {
		display: flex;
		align-items: center;
		gap: 16px;
	}

	.box {
		flex: 1;
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
		height: 54px;
		padding: 0 18px;
		border: 1px solid var(--line-strong);
		border-radius: 16px;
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
		font-size: 1rem;
		text-overflow: ellipsis;
		outline: none;
	}

	.box input::placeholder {
		color: var(--text-faint);
	}

	.kinds {
		display: flex;
		gap: 8px;
	}

	.kinds a {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		height: 54px;
		padding: 0 16px;
		border: 1px solid var(--line);
		border-radius: 16px;
		background: var(--bg-elev);
		font-size: 0.875rem;
		font-weight: 600;
	}

	.kinds a :global(.icon) {
		color: var(--accent-tint);
	}

	.kinds a:hover {
		border-color: var(--ring);
	}

	/* What it does, each as a scene of it: seven and five of twelve, then the
	   other way round. */
	.scenes {
		display: grid;
		grid-template-columns: repeat(12, minmax(0, 1fr));
		gap: 20px;
	}

	.scene {
		grid-column: span 5;
		display: flex;
		flex-direction: column;
		overflow: hidden;
		padding: 0 24px 24px;
		border: 1px solid var(--line);
		border-radius: 24px;
		background:
			radial-gradient(
				120% 90% at 50% 0,
				color-mix(in srgb, var(--accent) 20%, transparent),
				transparent 70%
			),
			var(--bg-elev);
	}

	.scene.wide {
		grid-column: span 7;
	}

	.scene h2 {
		font-size: 1.375rem;
		line-height: 28px;
	}

	.scene p {
		margin: 6px 0 0;
		color: var(--text-dim);
		font-size: 0.9375rem;
		line-height: 22px;
	}

	.look {
		position: relative;
		height: 270px;
		margin: 0 -24px 22px;
	}

	/* An episode about to be ticked, over its show. */
	.going .backdrop {
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: center 25%;
		mask-image: linear-gradient(to top, transparent, #000 55%);
	}

	.next {
		position: absolute;
		inset: auto 24px 4px;
		display: flex;
		align-items: center;
		gap: 16px;
		padding: 14px 16px;
		border: 1px solid var(--line-strong);
		border-radius: 18px;
		background: var(--bg-float);
	}

	.what {
		flex: 1;
		min-width: 0;
		display: grid;
		gap: 3px;
	}

	.what small {
		color: var(--text-dim);
		font-size: 0.6875rem;
		font-weight: 600;
		letter-spacing: 0.07em;
		text-transform: uppercase;
	}

	.what b {
		overflow: hidden;
		font-size: 1.0625rem;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.bar {
		overflow: hidden;
		height: 5px;
		margin-top: 5px;
		border-radius: 3px;
		background: var(--line-strong);
	}

	.bar i {
		display: block;
		width: 62%;
		height: 100%;
		border-radius: inherit;
		background: var(--accent);
	}

	.tick {
		flex: none;
		display: grid;
		place-items: center;
		width: 52px;
		height: 52px;
		border-radius: 16px;
		background: color-mix(in srgb, var(--accent), #000 var(--accent-deepen, 0%));
		color: var(--accent-ink);
	}

	/* What is still to air today, with its own times. */
	.tonight {
		display: grid;
		align-content: center;
		gap: 10px;
		padding: 20px 20px 0;
	}

	.tonight a {
		display: flex;
		align-items: center;
		gap: 14px;
		min-width: 0;
		height: 72px;
		padding: 0 16px 0 10px;
		border: 1px solid var(--line);
		border-radius: 16px;
		background: var(--bg-elev-2);
	}

	.tonight a:hover {
		border-color: var(--ring);
	}

	.tonight img {
		flex: none;
		width: 36px;
		height: 54px;
		border-radius: 8px;
		object-fit: cover;
	}

	.which {
		flex: 1;
		display: grid;
		gap: 2px;
		min-width: 0;
	}

	.which small {
		color: var(--text-dim);
		font-size: 0.8125rem;
	}

	.tonight b {
		overflow: hidden;
		font-size: 0.9375rem;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.tonight time {
		color: var(--accent-tint);
		font-weight: 700;
		font-variant-numeric: tabular-nums;
	}

	.big {
		display: grid;
		place-items: center;
		color: var(--accent-tint);
	}

	.year {
		display: flex;
		flex-direction: column;
		gap: 18px;
		padding: 28px 24px 0;
	}

	.figures {
		display: flex;
		justify-content: space-between;
	}

	.figures span {
		color: var(--text-dim);
		font-size: 0.8125rem;
	}

	.figures b {
		display: block;
		color: var(--text);
		font-size: 2.25rem;
		line-height: 40px;
		letter-spacing: -0.02em;
	}

	.bars {
		flex: 1;
		display: flex;
		align-items: flex-end;
		gap: 8px;
		min-height: 0;
	}

	.bars i {
		flex: 1;
		border-radius: 7px;
		background: linear-gradient(
			var(--accent),
			color-mix(in srgb, var(--brand-frog) 70%, transparent)
		);
	}

	.shelf {
		display: grid;
		grid-template-columns: repeat(5, minmax(0, 1fr));
		align-items: end;
		gap: 16px;
		padding: 0 24px;
	}

	/* The board they stand on. */
	.shelf::after {
		content: '';
		position: absolute;
		inset: auto 14px 0;
		height: 6px;
		border-radius: 3px;
		background: var(--line-strong);
		box-shadow: 0 12px 24px rgb(0 0 0 / 0.5);
	}

	.cover {
		position: relative;
		margin-bottom: 6px;
	}

	.cover img {
		display: block;
		width: 100%;
		aspect-ratio: 2 / 3;
		border-radius: 10px;
		object-fit: cover;
	}

	.cover.seen img {
		opacity: 0.4;
	}

	.cover.up img {
		box-shadow: 0 0 0 3px var(--accent);
	}

	.cover.up {
		transform: translateY(-14px);
	}

	.cover em,
	.cover strong {
		position: absolute;
		top: 8px;
		display: grid;
		place-items: center;
	}

	.cover em {
		right: 8px;
		width: 24px;
		height: 24px;
		border-radius: 50%;
		background: var(--good);
		color: #06140c;
	}

	.cover strong {
		left: 8px;
		padding: 3px 9px;
		border-radius: 7px;
		background: color-mix(in srgb, var(--accent), #000 var(--accent-deepen, 0%));
		color: var(--accent-ink);
		font-size: 0.6875rem;
		text-transform: uppercase;
	}

	.scene.full {
		grid-column: 1 / -1;
		flex-direction: row;
		align-items: center;
		justify-content: space-between;
		gap: 32px;
		padding: 28px 24px;
	}

	.scene ul {
		display: flex;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: 8px;
		max-width: 620px;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.scene li {
		padding: 9px 15px;
		border: 1px solid var(--line-strong);
		border-radius: 12px;
		background: var(--bg-elev-2);
		font-size: 0.875rem;
		font-weight: 600;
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
		display: grid;
		justify-items: center;
		gap: 16px;
		padding: 32px 18px 40px;
		border-radius: 24px;
		background: radial-gradient(
			60% 90% at 50% 100%,
			color-mix(in srgb, var(--accent) 34%, transparent),
			transparent
		);
		text-align: center;
	}

	.join h2 {
		font-size: 2rem;
	}

	.join .btn {
		min-width: 220px;
	}

	/* Too narrow for two halves: the wall stands over the words. */
	@media (max-width: 1000px) {
		.hero {
			min-height: 0;
			padding-top: calc(var(--header-h) + 270px);
		}

		.behind {
			--wall-cover: 112px;
			--wall-gap: 10px;
			inset: 0 calc(50% - 50vw) auto;
			height: calc(var(--header-h) + 340px);
			mask-image: linear-gradient(to top, transparent 4%, #000 58%);
		}

		.find {
			display: grid;
			gap: 12px;
		}

		.kinds {
			display: grid;
			grid-template-columns: repeat(6, minmax(0, 1fr));
		}

		.kinds a {
			justify-content: center;
		}

		.scene,
		.scene.wide {
			grid-column: span 6;
		}

		.scene.full {
			grid-column: 1 / -1;
		}
	}

	@media (max-width: 760px) {
		/* The name stands over the covers here. */
		.hero::before {
			content: '';
			position: absolute;
			inset: 0 calc(50% - 50vw) auto;
			z-index: 1;
			height: 96px;
			background: linear-gradient(var(--bg) 20%, transparent);
			opacity: 0.88;
		}

		.landing {
			gap: 20px;
		}

		.hero {
			padding-top: calc(var(--header-h) + 232px);
		}

		.behind {
			--wall-cover: 96px;
			height: calc(var(--header-h) + 310px);
		}

		.pitch {
			margin-top: 12px;
			font-size: 1rem;
			line-height: 23px;
		}

		.start {
			display: grid;
			grid-template-columns: 10fr 7fr;
			gap: 10px;
			margin-top: 20px;
		}

		.start .btn {
			min-width: 0;
			padding: 0 10px;
			font-size: 1rem;
		}

		.free {
			margin-top: 10px;
			font-size: 0.8125rem;
			text-align: center;
		}

		.kinds {
			grid-template-columns: repeat(3, minmax(0, 1fr));
		}

		.kinds a {
			height: 46px;
			padding: 0 8px;
			border-radius: 14px;
		}

		.scenes {
			gap: 14px;
		}

		.scene,
		.scene.wide {
			grid-column: 1 / -1;
			padding: 0 18px 20px;
			border-radius: 22px;
		}

		.scene h2 {
			font-size: 1.25rem;
			line-height: 25px;
		}

		.scene p {
			font-size: 0.875rem;
			line-height: 20px;
		}

		.look {
			height: 220px;
			margin: 0 -18px 18px;
		}

		.next {
			inset: auto 14px 0;
		}

		.tonight {
			height: auto;
			gap: 8px;
			padding: 14px 14px 0;
		}

		.tonight a {
			height: 64px;
		}

		.tonight img {
			width: 32px;
			height: 48px;
		}

		.year {
			padding: 22px 18px 0;
		}

		.figures b {
			font-size: 1.875rem;
			line-height: 34px;
		}

		.bars {
			gap: 6px;
		}

		/* Covers at a size worth looking at, the last off the edge. */
		.shelf {
			grid-template-columns: repeat(5, 112px);
			gap: 12px;
			overflow: hidden;
			height: 200px;
			padding: 0 18px;
		}

		.scene.full {
			flex-direction: column;
			align-items: flex-start;
			gap: 16px;
			padding: 20px 18px;
		}

		.scene ul {
			justify-content: flex-start;
		}

		.scene li {
			padding: 7px 12px;
			font-size: 0.8125rem;
		}

		.rows :global(.section-head h2) {
			font-size: 1.125rem;
		}

		/* A phone's row is swiped; Search is a tab away. */
		.all {
			display: none;
		}

		.join h2 {
			font-size: 1.625rem;
		}

		.join .btn {
			width: 100%;
		}
	}
</style>
