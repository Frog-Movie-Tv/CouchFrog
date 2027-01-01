<script lang="ts">
	import { NAME } from '#lib/brand';
	import { titleHref, titleKey } from '#lib/titles';
	import { uniqueBy } from '#lib/unique';
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { api, img } from '#lib/api';
	import Avatar from '#lib/components/Avatar.svelte';
	import ContinueCard from '#lib/components/ContinueCard.svelte';
	import EditHome from '#lib/components/EditHome.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import HomeCard from '#lib/components/HomeCard.svelte';
	import HomeCarousel from '#lib/components/HomeCarousel.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import Rail from '#lib/components/Rail.svelte';
	import Later from '#lib/components/Later.svelte';
	import RailSkeleton from '#lib/components/RailSkeleton.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { activityDid } from '#lib/activity';
	import { failure, type Failure } from '#lib/failure';
	import { clockTime, plural, relativeDate, year } from '#lib/format';
	import { across, cardOf, columnsOf, linesOf } from '#lib/home-rows';
	import { posterPath, slidesOf } from '#lib/home-slides';
	import { contextMenu } from '#lib/menu.svelte';
	import { opening } from '#lib/opening.svelte';
	import { episodeSpan, firstMoment } from '#lib/thisweek';
	import { airDay, daysFrom } from '#lib/day';
	import { session } from '#lib/session.svelte';
	import { settings } from '#lib/settings.svelte';
	import { nextEntry, shelfMenu, titleMenu } from '#lib/menus';
	import type {
		ActivityItem,
		AiringEntry,
		BecauseRow,
		FeaturedTitle,
		HomeData,
		LibraryItem,
		SearchItem,
		UpNextEntry
	} from '#lib/types';
	import { isReading, KIND_LABEL } from '#lib/types';

	let data = $state<HomeData | null>(null);
	let loading = $state(true);
	let failed = $state<Failure | null>(null);
	let because = $state<BecauseRow[]>([]);
	/** Trending titles for the hero, asked for apart: they may need TMDB. */
	let featured = $state<FeaturedTitle[]>([]);
	let activity = $state<ActivityItem[]>([]);
	/** What is trending has come, or has had its time: the hero starts with
	 *  everything it has, and does not shift as more arrives. */
	let settled = $state(false);

	$effect(() => {
		if (!session.authenticated) return;
		void load();
		if (untrack(() => settings.current.heroStyle) !== 'off') {
			void api
				.featured()
				// Too late, and it waits for the next open: the hero does not shift.
				.then((r) => {
					if (!settled) featured = r.items;
				})
				.catch(() => undefined)
				.finally(() => (settled = true));
			setTimeout(() => (settled = true), FEATURED_MS);
		} else settled = true;
	});

	// Recommendations may need TMDB; Home does not wait for them. Asked for
	// when the row is on, also when it was switched on just now.
	const showsBecause = $derived(settings.current.homeRows.includes('because'));
	$effect(() => {
		if (!session.authenticated || !showsBecause) return;
		const ask = () =>
			void api
				.because()
				.then((r) => (because = r.rows))
				.catch(() => undefined);
		ask();
		// Another title of yours leads the row every two minutes, and a
		// Home left open follows it.
		const every = setInterval(ask, 120_000);
		return () => clearInterval(every);
	});

	// Only those who show the row ask for everyone's watching, and that is
	// the account's own say: this browser's copy may be from before it changed.
	const showsActivity = $derived(settings.loaded && settings.current.homeRows.includes('activity'));
	$effect(() => {
		if (!session.authenticated || !showsActivity) return;
		void api
			.activity()
			.then((r) => (activity = r.items))
			.catch(() => undefined);
	});

	/** The longest the hero waits for what is trending. */
	const FEATURED_MS = 1200;

	async function load() {
		loading = true;
		failed = null;
		try {
			data = await api.home();
			// The answer already leaves out what is hidden or answered, and an
			// Undo has to bring it back.
			hiddenNow = [];
			answered = [];
		} catch (e) {
			failed = failure(e, { title: 'Could not load Home', hint: 'Try again in a minute.' });
		} finally {
			loading = false;
		}
	}

	/** What a right-click, or a hold, offers on a card; Home reads itself again after. */
	const menuOf = (item: LibraryItem) =>
		titleMenu(
			{ ...item, status: item.entry?.status ?? null, favourite: item.entry?.favourite },
			{ onchanged: load }
		);
	const menuOfNext = (entry: UpNextEntry) =>
		titleMenu(
			{
				...entry.item,
				status: entry.item.entry?.status ?? null,
				favourite: entry.item.entry?.favourite
			},
			{ progress: { next: entry.next, watched: entry.item.watched_episodes }, onchanged: load }
		);
	/** Home's round tick: the menu's "Mark S01E02 watched", in one press. */
	const tickNext = (entry: UpNextEntry) =>
		nextEntry(
			{
				...entry.item,
				status: entry.item.entry?.status ?? null,
				favourite: entry.item.entry?.favourite
			},
			{ next: entry.next, watched: entry.item.watched_episodes },
			load
		)?.run?.();
	const menuOfFound = (item: SearchItem) =>
		titleMenu({ ...item, status: item.in_library }, { onchanged: load });

	// --- events ------------------------------------------------------------
	/** Hidden from the hero just now: gone before Home reads itself again. */
	let hiddenNow = $state<string[]>([]);
	const events = $derived((data?.events ?? []).filter((e) => !hiddenNow.includes(e.slug)));

	const hero = $derived(data?.hero ?? null);
	const heroStyle = $derived(settings.current.heroStyle);
	/** Recommendations answered from the hero, out of it at once. */
	let answered = $state<number[]>([]);
	/** What goes round in the hero. With the hero off only events do: they are
	 *  the one thing on Home with a date, and have a switch of their own. */
	const slides = $derived.by(() => {
		if (!data) return [];
		if (heroStyle === 'off') return slidesOf({ ...NOTHING, events });
		const playable = following.filter((e) => e.next?.aired || (!e.next && e.item.kind === 'movie'));
		const slides = slidesOf({
			events,
			next: playable,
			soon: coming,
			recommended: (data.recommended ?? []).filter((r) => !answered.includes(r.id)),
			featured
		});
		// Nothing going on at all: the hero is simply the newest addition.
		return slides.length || !hero ? slides : slidesOf({ ...NOTHING, next: [hero] });
	});
	const NOTHING = { events: [], next: [], soon: [], recommended: [], featured: [] };

	// The opening is the hero's: a Home without one is simply there.
	$effect(() => {
		if (failed || isEmpty || (data && settled && !slides.length)) opening.end();
	});

	// While the hero waits for what is trending, its posters are on their way.
	$effect(() => {
		if (settled) return;
		for (const slide of slides) {
			const src = img(posterPath(slide), 'w500');
			if (src) new Image().src = src;
		}
	});

	/** Nothing tracked yet: a new account is welcomed instead. */
	const untracked = $derived(
		!!data &&
			!data.hero &&
			!data.continue.length &&
			!data.reading?.length &&
			!data.recent.length &&
			!data.favourites.length
	);
	// A live event is something to show even with nothing tracked.
	const isEmpty = $derived(untracked && !events.length);

	// Empty, and staying here: decided only once the account's own settings
	// say it was welcomed, so a new account never sees Home flash empty on its
	// way to the welcome.
	const showEmpty = $derived(untracked && settings.loaded && !!settings.current.onboarded);

	// A brand-new account starts with a welcome rather than an empty page.
	// It waits for the account's own settings, which load alongside Home, and
	// anyone who already tracks something never sees it.
	$effect(() => {
		if (untracked && settings.loaded && !settings.current.onboarded) {
			void goto('/welcome', { replace: true });
		}
	});

	/** What you are following: in progress first, then the shows waiting on their next episode. */
	const following = $derived.by(() => {
		if (!data) return [];
		const back = (row: 'continue' | 'waiting') => (hero && data?.hero_row === row ? [hero] : []);
		return [...back('continue'), ...data.continue, ...back('waiting'), ...data.waiting];
	});
	const recent = $derived(
		data ? (hero && data.hero_row === 'recent' ? [hero.item, ...data.recent] : data.recent) : []
	);

	/** What you follow that is still to come this week, soonest first. */
	const coming = $derived(
		(data?.this_week ?? []).filter((a) => {
			const day = airDay(a.air_date, firstMoment(a));
			return day !== null && (daysFrom(day) ?? -1) >= 0;
		})
	);
	/** "Tomorrow, 21:00" for what is near, "Thu 24 · 5 days" further on. */
	function whenLine(a: AiringEntry): string {
		const day = airDay(a.air_date, firstMoment(a)) ?? '';
		const days = daysFrom(day) ?? 0;
		if (days < 2)
			return [days ? 'Tomorrow' : 'Today', clockTime(firstMoment(a))].filter(Boolean).join(', ');
		const [y, m, d] = day.split('-').map(Number);
		const date = new Date(y, m - 1, d).toLocaleDateString('en-GB', {
			weekday: 'short',
			day: 'numeric'
		});
		return `${date} · ${days} days`;
	}
	/** When and what, for a pointer that rests on it. */
	const airHint = (a: AiringEntry) =>
		[relativeDate(a.air_date), episodeSpan(a), clockTime(firstMoment(a))]
			.filter(Boolean)
			.join(' · ');

	/** The rows with something in them, in this account's order, and the lines
	 *  they stand on: short ones share one (lib/home-rows). */
	const lines = $derived.by(() => {
		if (!data) return [];
		const counts: Record<string, number> = {
			shelves: data.shelves.length,
			continue: following.length,
			reading: data.reading?.length ?? 0,
			thisweek: coming.length,
			recent: recent.length,
			favourites: data.favourites.length,
			because: because[0]?.items.length ?? 0,
			activity: activity.length
		};
		return linesOf(
			settings.current.homeRows
				.filter((id) => counts[id] > 0)
				.map((id) => ({ id, count: counts[id] }))
		);
	});

	let editing = $state(false);
</script>

<svelte:head>
	<title>{NAME}</title>
</svelte:head>

{#snippet first()}
	<Empty
		art="hello"
		title="Nothing here yet"
		hint="Add a film or show and this page fills with what to watch next."
	>
		<a class="btn primary" href="/search">Find something</a>
		<a class="btn ghost" href="/import">
			<Icon name="upload" size={16} />
			Import a library
		</a>
	</Empty>
{/snippet}

{#if opening.stage === 'wait'}
	<div class="starting"><Spinner label="Starting {NAME}" /></div>
{/if}

{#if loading && !data}
	<div class="hero-skeleton skeleton" data-rises></div>
	<div class="page rows" data-rises>
		<RailSkeleton wide />
		<RailSkeleton />
	</div>
{:else if failed && !data}
	<div class="page"><LoadFailed {failed} onretry={load} /></div>
{:else if isEmpty}
	{#if showEmpty}<div class="page">{@render first()}</div>{/if}
{:else if data}
	<div class="home">
		<h1 class="sr-only">Home</h1>
		{#if !settled}
			<div class="hero-skeleton" data-rises></div>
		{:else if slides.length}
			<HomeCarousel
				{slides}
				style={heroStyle}
				{menuOf}
				{menuOfNext}
				ontick={(entry) => tickNext(entry)}
				onhide={(slug) => (hiddenNow = [...hiddenNow, slug])}
				onanswered={(id) => (answered = [...answered, id])}
				onadded={(id) => (featured = featured.filter((f) => f.item.id !== id))}
				onchanged={load}
			/>
		{/if}

		<div class="page rows" class:under={!settled || slides.length > 0} data-rises>
			<!-- An event is no help to someone with nothing tracked: where to begin
			     stands under it. -->
			{#if showEmpty}{@render first()}{/if}
			{#each lines as line (line[0].row)}
				<Later room="280px">
					<div class="line-of" style:--parts={columnsOf(line)}>
						{#each line as cell (cell.row)}
							<div
								class:only={cell.row === 'continue' && following.length === 1}
								style:--all={across(cell.row)}
								style:--fit={cell.cards}
								style:--card={cardOf(line, cell)}
							>
								{@render rowOf(cell.row)}
							</div>
						{/each}
					</div>
				</Later>
			{/each}
			{#if !untracked}
				<button class="edit" onclick={() => (editing = true)}>Edit Home</button>
			{/if}
		</div>
	</div>
	{#if editing}<EditHome onclose={() => (editing = false)} />{/if}
{/if}

{#snippet covers(items: LibraryItem[])}
	{#each items as item (item.id)}
		<HomeCard
			href={titleHref(item)}
			src={img(item.poster_path ?? item.backdrop_path, 'w342')}
			name={item.name}
			line={String(year(item.release_date) ?? '')}
			book={isReading(item.kind)}
			tint={item.accent.shade}
			menu={menuOf(item)}
		/>
	{/each}
{/snippet}

{#snippet rowOf(row: string)}
	{#if !data}
		<!-- Rows are only drawn once Home has its answer. -->
	{:else if row === 'continue'}
		<Rail poster title="Up next" href="/library?status=watching" width="var(--lying)">
			{#each following as entry (entry.item.id)}
				<ContinueCard wide {entry} menu={menuOfNext(entry)} ontick={() => tickNext(entry)} />
			{/each}
		</Rail>
	{:else if row === 'thisweek'}
		<Rail poster title="Coming up" href="/calendar" width="var(--standing)">
			{#each coming as airing (airing.item.id)}
				<HomeCard
					href={titleHref(airing.item)}
					src={img(airing.item.poster_path ?? airing.item.backdrop_path, 'w342')}
					name={airing.item.name}
					line={whenLine(airing)}
					title={airHint(airing)}
					tint={airing.item.accent.shade}
					menu={menuOf(airing.item)}
				/>
			{/each}
		</Rail>
	{:else if row === 'shelves'}
		<Rail poster title="Collections" href="/shelves" width="var(--fan)">
			{#each data.shelves as shelf (shelf.id)}
				<a
					class="shelf"
					href="/shelves/{shelf.id}"
					draggable="false"
					use:contextMenu={shelfMenu(shelf, load)}
				>
					<span class="fan" aria-hidden="true">
						{#each shelf.posters.slice(0, 3) as poster, i (i)}
							<span class="leaf" class:left={i === 1} class:right={i === 2}>
								{#if poster}
									<img src={img(poster, 'w185')} alt="" loading="lazy" decoding="async" />
								{/if}
							</span>
						{:else}
							<span class="leaf"></span>
						{/each}
					</span>
					<strong>{shelf.name}</strong>
					<span class="line">{plural(shelf.count, 'title')}</span>
				</a>
			{/each}
		</Rail>
	{:else if row === 'reading'}
		<Rail poster title="Continue reading" href="/bookshelf?status=watching" width="var(--standing)">
			{#each data.reading ?? [] as entry (entry.item.id)}
				<ContinueCard {entry} menu={menuOfNext(entry)} ontick={() => tickNext(entry)} />
			{/each}
		</Rail>
	{:else if row === 'activity'}
		<section class="activity">
			<h2><a href="/activity?who=following">Activity</a></h2>
			<!-- One small card per thing done: its cover, what it was, who and when. -->
			<ul>
				{#each activity.slice(0, 6) as item, at (at)}
					{@const cover = img(item.title.poster_path, 'w154')}
					<li>
						<a class="deed" href={titleHref(item.title)}>
							<span class="cover" aria-hidden="true">
								{#if cover}<img src={cover} alt="" loading="lazy" decoding="async" />{/if}
							</span>
							<span class="words">
								<span class="did">{activityDid(item)} <b>{item.title.name}</b></span>
								<span class="who">
									<Avatar src={item.who.avatar} name={item.who.username} size={18} />
									<b>{item.who.display_name || item.who.username}</b>
									<time datetime={item.at}>{relativeDate(item.at)}</time>
								</span>
							</span>
						</a>
					</li>
				{/each}
			</ul>
		</section>
	{:else if row === 'because'}
		<!-- One: a second is the same idea again. -->
		{#each because.slice(0, 1) as group (group.seed.id)}
			<Rail
				poster
				title="Because you watched {group.seed.name}"
				href="/t/{group.seed.id}/more"
				width="var(--standing)"
			>
				{#each uniqueBy(group.items, titleKey) as item (titleKey(item))}
					<HomeCard
						href={titleHref(item)}
						src={img(item.poster_path, 'w342')}
						name={item.name}
						line={[KIND_LABEL[item.kind], item.year].filter(Boolean).join(' · ')}
						book={isReading(item.kind)}
						menu={menuOfFound(item)}
					/>
				{/each}
			</Rail>
		{/each}
	{:else if row === 'recent'}
		<Rail poster title="Recently added" width="var(--standing)">{@render covers(recent)}</Rail>
	{:else if row === 'favourites'}
		<Rail poster title="Favourites" width="var(--standing)">{@render covers(data.favourites)}</Rail>
	{/if}
{/snippet}

<style>
	/* The mark goes on turning until the covers are there (lib/opening). */
	.starting {
		position: fixed;
		inset: 0;
		z-index: 6;
		display: grid;
		place-items: center;
	}

	.hero-skeleton {
		height: var(--home-hero-h);
		border-radius: 0;
	}

	.rows {
		--gap: 24px;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 84px;
	}

	.rows.under {
		padding-top: 38px;
	}

	/* As many cards across as the row's width holds (lib/home-rows); what does
	   not fit is a scroll away. */
	.line-of {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 84px 64px;
	}

	.line-of > div {
		--across: var(--all);
		--even: var(--card, calc((100% - (var(--across) - 1) * var(--gap)) / var(--across)));
		--lying: var(--even);
		--standing: var(--even);
		--fan: var(--even);
		min-width: 0;
	}

	h2 {
		margin-bottom: 22px;
	}

	.shelf {
		display: block;
		min-width: 0;
		color: inherit;
		text-decoration: none;
	}

	.shelf strong,
	.line {
		display: block;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.shelf strong {
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 21px;
	}

	.line {
		font-size: 0.875rem;
		line-height: 20px;
		color: var(--text-dim);
	}

	/* A collection: three of its covers, held as a hand of cards. */
	.shelf {
		--off: 46px;
		--turned: 9deg;
		text-align: center;
	}

	.shelf:hover {
		--off: 58px;
		--turned: 12deg;
	}

	.shelf strong {
		margin-top: 13px;
	}

	.fan {
		position: relative;
		display: grid;
		place-items: center;
		height: 190px;
	}

	.leaf {
		grid-area: 1 / 1;
		z-index: 1;
		width: 118px;
		height: 176px;
		border-radius: 10px;
		overflow: hidden;
		background: var(--bg-elev-2);
		transition: transform 0.35s var(--ease);
	}

	.leaf.left,
	.leaf.right {
		z-index: 0;
		filter: brightness(0.6);
	}

	/* Five across between 1100 and 1360 px, a card is narrower than its fan:
	   it takes the small one, or the side covers lie over the neighbours. */
	.shelf {
		container-type: inline-size;
	}

	@container (max-width: 218px) {
		.fan {
			--off: 30px;
			height: 132px;
		}

		.shelf:hover .fan {
			--off: 38px;
		}

		.leaf {
			width: 80px;
			height: 120px;
		}
	}

	.leaf.left {
		transform: translateX(calc(var(--off) * -1)) rotate(calc(var(--turned) * -1)) scale(0.88);
	}

	.leaf.right {
		transform: translateX(var(--off)) rotate(var(--turned)) scale(0.88);
	}

	.leaf img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.activity ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 10px;
	}

	/* In one column, four; the last two are for where they stand side by side. */
	.activity li:nth-child(n + 5) {
		display: none;
	}

	.activity li {
		/* Or one long name, kept on its line, widens the page. */
		min-width: 0;
	}

	.activity {
		container-type: inline-size;
	}

	@container (min-width: 720px) {
		.activity ul {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}

		.activity li:nth-child(n + 5) {
			display: block;
		}
	}

	@container (min-width: 1040px) {
		.activity ul {
			grid-template-columns: repeat(3, minmax(0, 1fr));
		}
	}

	/* A small thin card (the owner's ask, 2026-12-31): the cover runs its
	   whole height at the left, two lines of words beside it. */
	.deed {
		display: flex;
		align-items: center;
		gap: 12px;
		height: 60px;
		padding-right: 14px;
		overflow: hidden;
		border: 1px solid var(--line);
		border-radius: var(--radius-sm);
		background: var(--bg-elev);
		color: var(--text);
		text-decoration: none;
		transition: background-color var(--fast) var(--ease);
	}

	.deed:hover {
		background: var(--bg-hover);
	}

	.cover {
		flex: none;
		width: 40px;
		height: 100%;
		background: var(--bg-elev-2);
	}

	.cover img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.words {
		display: flex;
		flex-direction: column;
		gap: 3px;
		flex: 1;
		min-width: 0;
	}

	.did {
		font-size: 0.875rem;
		line-height: 1.3;
		color: var(--text-dim);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.did::first-letter {
		text-transform: uppercase;
	}

	/* The titles are what is read across the cards. */
	.did b {
		font-weight: 600;
		color: var(--text);
	}

	.who {
		display: flex;
		align-items: center;
		gap: 6px;
		min-width: 0;
		font-size: 0.75rem;
		line-height: 18px;
		color: var(--text-dim);
		white-space: nowrap;
	}

	.who b {
		font-weight: 500;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.who time {
		flex: none;
		color: var(--text-faint);
	}

	.leaf img {
		transition: filter var(--fast) var(--ease);
	}

	.edit {
		justify-self: center;
		min-height: var(--tap);
		padding: 0 20px;
		border: 0;
		border-radius: 22px;
		background: none;
		color: var(--text-dim);
		font: 500 0.875rem/1 var(--font);
		cursor: pointer;
	}

	.edit:hover {
		color: var(--text);
		background: color-mix(in srgb, var(--text) 7%, transparent);
	}

	@media (min-width: 761px) {
		/* Each column counts the gap after its last card as its own, so a
		   cover is as wide in a row of one as in the row of five beside it;
		   shared out by cards alone, the single one came out a gap wider. */
		.line-of {
			--between: 64px;
			/* "Continue reading", the longest name over a row of one cover, and
			   the room its heading keeps beside the name. */
			--head: 192px;
			/* A card says its width from the line's (`cardOf`). */
			container-type: inline-size;
			grid-template-columns: var(--parts);
			column-gap: calc(var(--between) - var(--gap));
			margin-right: calc(var(--gap) * -1);
		}

		.line-of > div {
			--across: var(--fit);
			padding-right: var(--gap);
		}

		/* In one column beside a row of pictures, Activity is about as tall as
		   they are: three cards, or the room under the pictures stood empty. */
		@container (max-width: 719.98px) {
			.line-of > div:not(:only-child) .activity li:nth-child(n + 4) {
				display: none;
			}
		}

		/* Side by side, each row ends at its own column. */
		.line-of > div:not(:only-child) {
			--page-pad: 0px;
		}
	}

	@media (max-width: 1100px) {
		.rows {
			--gap: 16px;
		}

		.line-of {
			--between: 40px;
		}

		.shelf {
			--off: 30px;
		}

		.shelf:hover {
			--off: 38px;
		}

		.fan {
			height: 132px;
		}

		.leaf {
			width: 80px;
			height: 120px;
		}
	}

	@media (max-width: 760px) {
		.rows {
			--gap: 14px;
			gap: 52px;
		}

		.line-of > div {
			--lying: 244px;
			--standing: 128px;
			--fan: 204px;
		}

		/* One picture alone has the whole width. */
		.line-of > .only {
			--lying: 100%;
		}

		.rows.under {
			padding-top: 30px;
		}

		.line-of {
			row-gap: 52px;
		}

		h2 {
			margin-bottom: 16px;
		}
	}
</style>
