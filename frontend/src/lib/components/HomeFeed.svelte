<script lang="ts">
	import { NAME } from '#lib/brand';
	import { titleHref, titleKey } from '#lib/titles';
	import { uniqueBy } from '#lib/unique';
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { api, img } from '#lib/api';
	import ActivityCard from '#lib/components/ActivityCard.svelte';
	import ContinueCard from '#lib/components/ContinueCard.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import EventHero from '#lib/components/EventHero.svelte';
	import HomeHero, { slidesOf } from '#lib/components/HomeHero.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import Poster from '#lib/components/Poster.svelte';
	import Rail from '#lib/components/Rail.svelte';
	import Later from '#lib/components/Later.svelte';
	import RailSkeleton from '#lib/components/RailSkeleton.svelte';
	import ShelfCard from '#lib/components/ShelfCard.svelte';
	import { failure, type Failure } from '#lib/failure';
	import { clockTime, relativeDate, year } from '#lib/format';
	import { episodeSpan, firstMoment } from '#lib/thisweek';
	import { airDay, daysFrom } from '#lib/day';
	import { session } from '#lib/session.svelte';
	import { settings } from '#lib/settings.svelte';
	import { nextEntry, shelfMenu, titleMenu } from '#lib/menus';
	import type {
		ActivityItem,
		BecauseRow,
		FeaturedTitle,
		HomeData,
		LibraryItem,
		SearchItem,
		UpNextEntry
	} from '#lib/types';

	let data = $state<HomeData | null>(null);
	let loading = $state(true);
	let failed = $state<Failure | null>(null);
	let because = $state<BecauseRow[]>([]);
	/** Trending titles for the hero, asked for apart: they may need TMDB. */
	let featured = $state<FeaturedTitle[]>([]);
	let activity = $state<ActivityItem[]>([]);

	$effect(() => {
		if (!session.authenticated) return;
		void load();
		if (untrack(() => settings.current.heroStyle) !== 'off') {
			void api
				.featured()
				.then((r) => (featured = r.items))
				.catch(() => undefined);
		}
		// Recommendations may need TMDB; Home does not wait for them.
		// Read once: the effect must not rerun on every settings change.
		if (untrack(() => settings.current.homeRows.includes('because'))) {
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
		}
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

	async function load() {
		loading = true;
		failed = null;
		try {
			data = await api.home();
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
	const slides = $derived(
		data
			? slidesOf(
					(data.recommended ?? []).filter((r) => !answered.includes(r.id)),
					featured,
					data.this_week,
					hero
				)
			: []
	);
	/** The hero turns through other things: its own title goes back in its row. */
	const rotating = $derived(slides.length > 0 && slides[0].kind !== 'today');
	/** Not shown as the hero, by rotation or by Settings: back in its own row. */
	const putBack = $derived(rotating || heroStyle === 'off');
	const heroItem = $derived(putBack ? null : (hero?.item ?? null));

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

	/** What you are following, the hero's own title left out: in progress
	 *  first, then the shows waiting on their next episode. */
	const following = $derived.by(() => {
		if (!data) return [];
		const back = (row: 'continue' | 'waiting') =>
			putBack && hero && data?.hero_row === row ? [hero] : [];
		return [...back('continue'), ...data.continue, ...back('waiting'), ...data.waiting].filter(
			(e) => e.item.id !== heroItem?.id
		);
	});
	const recent = $derived(
		data
			? putBack && hero && data.hero_row === 'recent'
				? [hero.item, ...data.recent]
				: data.recent
			: []
	);

	/** In the panel beside what you are watching: what you follow that is
	 *  still to come this week, soonest first. Only while This week is one
	 *  of Home's rows. */
	const coming = $derived(
		(data?.this_week ?? [])
			.filter((a) => {
				const day = airDay(a.air_date, firstMoment(a));
				return day !== null && (daysFrom(day) ?? -1) >= 0;
			})
			.slice(0, 6)
	);
	const showComing = $derived(coming.length > 0 && settings.current.homeRows.includes('thisweek'));

	/** The day something airs here, for its tile: "SUN" over "20". */
	function dayTile(a: (typeof coming)[number]): { week: string; day: string } | null {
		const [y, m, d] = (airDay(a.air_date, firstMoment(a)) ?? '').split('-').map(Number);
		if (!y || !m || !d) return null;
		const week = new Date(y, m - 1, d).toLocaleDateString('en-GB', { weekday: 'short' });
		return { week, day: String(d) };
	}
	/** "S5 · E3 · 21:00", the hour only when it is known. */
	const airLine = (a: (typeof coming)[number]) =>
		[episodeSpan(a), clockTime(firstMoment(a))].filter(Boolean).join(' · ');
	/** When and what, for a cover that only has room for a name. */
	const airHint = (a: (typeof coming)[number]) =>
		[a.air_date ? relativeDate(a.air_date) : '', airLine(a)].filter(Boolean).join(' · ');

	const rows = $derived.by(() => {
		if (!data) return [];
		const available: Record<string, boolean> = {
			shelves: data.shelves.length > 0,
			continue: following.length > 0,
			reading: (data.reading?.length ?? 0) > 0,
			thisweek: data.this_week.length > 0,
			recent: recent.length > 0,
			favourites: data.favourites.length > 0,
			because: because.length > 0,
			activity: activity.length > 0
		};
		return settings.current.homeRows.filter((id) => available[id]);
	});

	/** The rows that stand in the wide column with Coming up beside them. */
	const LEAD = ['continue', 'thisweek'];
	/** Home's rows in the order chosen in Settings. The first of what you are
	 *  watching and This week opens the wide column, and takes the other
	 *  with it when that one comes straight after. */
	const blocks = $derived.by(() => {
		const out: { key: string; rows: string[]; lead: boolean }[] = [];
		let led = false;
		for (let i = 0; i < rows.length; i++) {
			const row = rows[i];
			if (led || !LEAD.includes(row)) {
				out.push({ key: row, rows: [row], lead: false });
				continue;
			}
			led = true;
			const group = [row];
			if (LEAD.includes(rows[i + 1])) group.push(rows[++i]);
			out.push({ key: 'lead', rows: group, lead: true });
		}
		return out;
	});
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

{#if loading && !data}
	<div class="page">
		<div class="hero-skeleton skeleton"></div>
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
		{#if events.length}
			<!-- An event takes the hero while it lasts, whatever the hero's setting:
			     it is the one thing on Home with a date, and Hide is right there. -->
			<EventHero {events} onhide={(slug) => (hiddenNow = [...hiddenNow, slug])} onchanged={load} />
		{:else if heroStyle !== 'off' && slides.length}
			<HomeHero
				{slides}
				style={heroStyle}
				onanswered={(id) => (answered = [...answered, id])}
				onadded={(id) => (featured = featured.filter((f) => f.item.id !== id))}
				onchanged={load}
			/>
		{/if}

		<div class="page rows">
			<!-- An event is no help to someone with nothing tracked: where to begin
			     stands under it. -->
			{#if showEmpty}{@render first()}{/if}
			{#each blocks as block (block.key)}
				<Later room="280px">
					{#if block.lead}
						<div class="lead" class:beside={showComing}>
							<div class="main">
								{#each block.rows as row (row)}
									{@render rowOf(row)}
								{/each}
							</div>
							{#if showComing}
								<aside class="coming card" aria-labelledby="coming-up">
									<div class="coming-head">
										<h2 id="coming-up">Coming up</h2>
										<a class="see-all hit" href="/calendar">Calendar</a>
									</div>
									<ul>
										{#each coming as airing (airing.item.id)}
											{@const tile = dayTile(airing)}
											<li>
												<a href={titleHref(airing.item)}>
													<span class="day">
														{#if tile}
															<span class="week">{tile.week}</span>
															<span class="date">{tile.day}</span>
														{/if}
													</span>
													<span class="who">
														<strong>{airing.item.name}</strong>
														<span class="line">{airLine(airing)}</span>
													</span>
												</a>
											</li>
										{/each}
									</ul>
								</aside>
							{/if}
						</div>
					{:else}
						{@render rowOf(block.rows[0])}
					{/if}
				</Later>
			{/each}
		</div>
	</div>
{/if}

{#snippet rowOf(row: string)}
	{#if !data}
		<!-- Rows are only drawn once Home has its answer. -->
	{:else if row === 'shelves'}
		{#snippet allShelves()}<a class="see-all hit" href="/shelves">All shelves</a>{/snippet}
		<Rail title="Your shelves" action={allShelves} width="296px">
			{#each data.shelves as shelf, i (shelf.id)}
				<ShelfCard {shelf} index={i} menu={shelfMenu(shelf, load)} />
			{/each}
			<a class="new-shelf" href="/shelves?new=1">
				<span class="plus"><Icon name="plus" size={18} /></span>
				<strong>New shelf</strong>
			</a>
		</Rail>
	{:else if row === 'continue'}
		<!-- The one to go on with stands alone, with its episode's picture;
		     the rest follow as a row of small cards. -->
		<section class="next" aria-labelledby="up-next">
			<h2 id="up-next" class="sr-only">Continue watching</h2>
			<ContinueCard
				lead
				entry={following[0]}
				menu={menuOfNext(following[0])}
				ontick={() => tickNext(following[0])}
			/>
		</section>
		{#if following.length > 1}
			{#snippet allWatching()}<a class="see-all hit" href="/library?status=watching">See all</a
				>{/snippet}
			<Rail title="Keep going" action={allWatching} width="var(--keep-w)">
				{#each following.slice(1) as entry (entry.item.id)}
					<ContinueCard {entry} menu={menuOfNext(entry)} ontick={() => tickNext(entry)} />
				{/each}
			</Rail>
		{/if}
	{:else if row === 'reading'}
		{#snippet allReading()}<a class="see-all hit" href="/bookshelf?status=watching">See all</a
			>{/snippet}
		<Rail title="Continue reading" action={allReading} width="var(--keep-w)">
			{#each data.reading ?? [] as entry (entry.item.id)}
				<ContinueCard {entry} menu={menuOfNext(entry)} ontick={() => tickNext(entry)} />
			{/each}
		</Rail>
	{:else if row === 'activity'}
		{#snippet allActivity()}<a class="see-all hit" href="/activity?who=following">See all</a
			>{/snippet}
		<Rail title="Activity" action={allActivity} width="264px">
			{#each activity as item (`${item.who.username}:${item.title.id}`)}
				<ActivityCard {item} />
			{/each}
		</Rail>
	{:else if row === 'thisweek'}
		{#snippet calendar()}<a class="see-all hit" href="/calendar">Calendar</a>{/snippet}
		<Rail title="This week" action={calendar} width="128px">
			{#each data.this_week as airing (airing.item.id)}
				<a
					class="cover"
					href={titleHref(airing.item)}
					title={airHint(airing)}
					style:--tint={airing.item.accent.shade}
				>
					{#if airing.item.poster_path}
						<img src={img(airing.item.poster_path, 'w342')} alt="" loading="lazy" />
					{/if}
					<span class="cover-name">{airing.item.name}</span>
					<span class="sr-only">{airHint(airing)}</span>
				</a>
			{/each}
		</Rail>
	{:else if row === 'because'}
		<!-- One: a second is the same idea again. -->
		{#each because.slice(0, 1) as group (group.seed.id)}
			{#snippet viewMore()}<a class="see-all hit" href="/t/{group.seed.id}/more">View more</a
				>{/snippet}
			<Rail title="Because you watched {group.seed.name}" action={viewMore}>
				{#each uniqueBy(group.items, titleKey) as item (titleKey(item))}
					<Poster
						menu={menuOfFound(item)}
						kind={item.kind}
						ref={item}
						name={item.name}
						posterPath={item.poster_path}
						year={item.year}
					/>
				{/each}
			</Rail>
		{/each}
	{:else if row === 'recent'}
		<Rail title="Recently added">
			{#each recent as item (item.id)}
				<Poster
					menu={menuOf(item)}
					kind={item.kind}
					ref={item}
					name={item.name}
					posterPath={item.poster_path}
					year={year(item.release_date)}
					status={item.entry?.status ?? null}
					rating={item.entry?.rating ?? null}
					watched={item.watched_episodes}
					total={item.total_episodes}
				/>
			{/each}
		</Rail>
	{:else if row === 'favourites'}
		<Rail title="Favourites">
			{#each data.favourites as item (item.id)}
				<Poster
					menu={menuOf(item)}
					kind={item.kind}
					ref={item}
					name={item.name}
					posterPath={item.poster_path}
					year={year(item.release_date)}
					status={item.entry?.status ?? null}
					rating={item.entry?.rating ?? null}
					watched={item.watched_episodes}
					total={item.total_episodes}
				/>
			{/each}
		</Rail>
	{/if}
{/snippet}

<style>
	.see-all {
		color: var(--accent);
		font-size: 0.8125rem;
		font-weight: 600;
		text-decoration: none;
	}

	/* As tall as a shelf's card beside it, the same ring drawn dashed. */
	.new-shelf {
		display: flex;
		align-items: center;
		gap: 12px;
		height: 100%;
		min-height: 104px;
		padding: 0 16px;
		border: 1.5px dashed var(--line-strong);
		border-radius: var(--radius);
		color: var(--text-dim);
		text-decoration: none;
		transition:
			color var(--fast) var(--ease),
			border-color var(--fast) var(--ease);
	}

	.new-shelf .plus {
		display: grid;
		place-items: center;
		width: 36px;
		height: 36px;
		border-radius: var(--radius-btn);
		background: var(--bg-elev-2);
	}

	.new-shelf:hover {
		color: var(--accent);
		border-color: var(--accent);
	}

	.new-shelf strong {
		font-size: 0.9rem;
		font-weight: 600;
	}

	/* The hero's card, before Home has its answer: 24px under the top bar,
	   where `.page` starts 32px under it. */
	.hero-skeleton {
		height: 360px;
		margin: -8px 0 24px;
		border-radius: var(--radius-lg);
	}

	/* Under a hero the rows start close: 24px under the card on a computer. */
	.home > :global(.hero-frame + .rows) {
		padding-top: 24px;
	}

	/* Home's rhythm: a heading 28px tall, 16px to its row and 16px from the
	   row to the next heading. */
	.rows {
		--keep-w: 269px;
	}

	.rows :global(.section-head) {
		min-height: 28px;
		margin-bottom: 16px;
	}

	.rows :global(.section-head h2) {
		font-size: 1.375rem;
	}

	.rows :global(.rail) {
		margin-bottom: 14px;
	}

	.next {
		margin-bottom: 16px;
	}

	.lead {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 2px 32px;
		align-items: start;
		margin-bottom: 14px;
	}

	.main {
		min-width: 0;
	}

	.main > :global(.rail) {
		margin-bottom: 2px;
	}

	/* What you follow that is still to come: a day on a tile, the name and
	   the episode beside it. */
	.coming {
		display: flex;
		flex-direction: column;
		gap: 12px;
		padding: 16px;
		margin-bottom: 14px;
	}

	.coming-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 10px;
		min-height: 28px;
	}

	.coming h2 {
		font-size: 1.125rem;
	}

	.coming ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 12px;
	}

	.coming li a {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 6px 0;
		border-radius: var(--radius-sm);
		color: inherit;
		text-decoration: none;
	}

	.coming li a:hover strong {
		color: var(--accent-tint);
	}

	.day {
		flex: none;
		width: 48px;
		height: 48px;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		border-radius: 12px;
		background: var(--bg-elev-2);
	}

	.week {
		font-size: 0.625rem;
		font-weight: 600;
		line-height: 1.2;
		text-transform: uppercase;
		color: var(--text-faint);
	}

	.date {
		font-size: 1.0625rem;
		font-weight: 700;
		line-height: 1.2;
		font-variant-numeric: tabular-nums;
	}

	.who {
		display: flex;
		flex-direction: column;
		min-width: 0;
		gap: 2px;
		flex: 1;
	}

	.who strong,
	.who .line {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.who strong {
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 1.2;
		transition: color var(--fast) var(--ease);
	}

	.who .line {
		font-size: 0.75rem;
		line-height: 1.25;
		color: var(--text-faint);
	}

	/* A title airing this week: its poster with the name at its foot. */
	.cover {
		position: relative;
		display: block;
		aspect-ratio: 2 / 3;
		border-radius: 9px;
		overflow: hidden;
		background: var(--tint, var(--bg-elev-2));
		color: #fff;
		text-decoration: none;
	}

	.cover img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.cover::after {
		content: '';
		position: absolute;
		inset: 45% 0 0;
		background: linear-gradient(to top, rgb(0 0 0 / 0.78), transparent);
	}

	.cover-name {
		position: absolute;
		z-index: 1;
		left: 7px;
		right: 7px;
		bottom: 10px;
		font-size: 0.8125rem;
		font-weight: 700;
		line-height: 1.2;
		opacity: 0.92;
		overflow: hidden;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
	}

	/* Where there is room for both, Coming up stands beside the wide column:
	   840 and 408 of a 1280 page. Narrower, it follows under it. */
	@media (min-width: 1100px) {
		.lead.beside {
			grid-template-columns: minmax(0, 1fr) min(408px, 34%);
		}

		/* Three small cards fill the column, as the frame draws them. */
		.lead.beside .main {
			--keep-w: max(232px, calc((100% - 2 * var(--gap)) / 3));
		}

		/* A row stops at the column's edge instead of running under Coming
		   up, and fades out at its end when there is more to scroll to. */
		.lead.beside .main > :global(.rail),
		.lead.beside .main > :global(.rail .track) {
			margin-right: 0;
			padding-right: 0;
		}
	}

	@media (max-width: 760px) {
		/* The hero's marks stand on the picture's lower edge: the rows start
		   20px under it. */
		.home > :global(.hero-frame + .rows) {
			padding-top: 20px;
		}

		.hero-skeleton {
			height: 320px;
			margin-top: 56px;
		}

		.rows {
			--keep-w: 214px;
		}

		.rows :global(.section-head) {
			min-height: 24px;
		}

		.rows :global(.section-head h2) {
			font-size: 1.125rem;
		}

		/* Small cards stand closer in a phone's sideways row. */
		.rows :global(.rail.sized .track:has(> .keep)) {
			gap: 10px;
		}
	}
</style>
