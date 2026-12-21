<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import AiringView from '#lib/components/AiringView.svelte';
	import { titleHref } from '#lib/titles';
	import { api, ApiError, img } from '#lib/api';
	import Empty from '#lib/components/Empty.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import { failure, type Failure } from '#lib/failure';
	import { airDay, daysFrom, localDay, soon } from '#lib/day';
	import { episodeMark } from '#lib/episode-mark';
	import { clockTime, episodeCode, plural, prettyDate, relativeDate } from '#lib/format';
	import { session } from '#lib/session.svelte';
	import { toasts } from '#lib/toast.svelte';

	interface Entry {
		/** Frog's id for the title. */
		id: number;
		kind: 'movie' | 'tv';
		title: string;
		poster_path: string | null;
		accent: string | null;
		date: string;
		/** The moment, when the time is known: it decides the day here. */
		air_at: string | null;
		season_number: number | null;
		episode_number: number | null;
		episode_name: string | null;
		/** TMDB's `finale` or `mid_season`. */
		episode_type?: string | null;
		watched: boolean;
	}

	let entries = $state<Entry[]>([]);
	let loading = $state(true);

	// What is coming, three ways: your shows by month or as a list, and
	// everything on air this week. One page, the view in the address so Back,
	// a link and a reload keep it.
	const VIEWS = ['month', 'agenda', 'airing'] as const;
	type View = (typeof VIEWS)[number];
	// Someone signed out has no shows of their own: Airing is the calendar.
	const view = $derived.by((): View => {
		if (!session.authenticated) return 'airing';
		const asked = page.url.searchParams.get('view');
		return VIEWS.find((v) => v === asked) ?? 'month';
	});

	// The diary was a view here for a while; it lives with Activity now.
	$effect(() => {
		if (page.url.searchParams.get('view') === 'diary') {
			void goto('/activity?view=diary', { replace: true });
		}
	});

	function show(next: View) {
		void goto(next === 'month' ? '/calendar' : `/calendar?view=${next}`, {
			replace: true,
			reset: false
		});
	}
	let cursor = $state(new Date());

	const today = localDay();
	let failed = $state<Failure | null>(null);
	const CANNOT_LOAD = { title: 'Could not load the calendar', hint: 'Try again in a minute.' };
	let selected = $state<string>(today);

	$effect(() => {
		if (!session.authenticated) return;
		void load();
	});

	async function load() {
		loading = true;
		failed = null;
		try {
			const res = await fetch('/api/calendar', { credentials: 'same-origin' });
			if (!res.ok) throw new ApiError('', res.status);
			entries = ((await res.json()).entries as Entry[])
				.map((e) => ({ ...e, date: airDay(e.date, e.air_at) ?? e.date }))
				.sort(
					(a, b) => a.date.localeCompare(b.date) || (a.air_at ?? '').localeCompare(b.air_at ?? '')
				);
			// Open on the next day that has something, if today has nothing.
			if (!entries.some((e) => e.date === today)) {
				const next = entries.find((e) => e.date >= today);
				if (next) {
					selected = next.date;
					// The month it is in, so the day chosen is a day on the page.
					cursor = new Date(`${next.date}T12:00:00`);
				}
			}
		} catch (e) {
			failed = failure(e, CANNOT_LOAD);
		} finally {
			loading = false;
		}
	}

	const byDate = $derived.by(() => {
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- built and read here, never state
		const map = new Map<string, Entry[]>();
		for (const entry of entries) {
			const list = map.get(entry.date) ?? [];
			list.push(entry);
			map.set(entry.date, list);
		}
		return map;
	});

	/** One cell per show per day: three episodes of one show is one line. */
	function collapse(list: Entry[]) {
		const out: { entry: Entry; count: number }[] = [];
		for (const entry of list) {
			const same = out.find((o) => o.entry.id === entry.id);
			if (same) same.count++;
			else out.push({ entry, count: 1 });
		}
		return out;
	}

	const iso = (d: Date) =>
		`${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

	/** The month's weeks, from the Monday on or before its first day. */
	const weeks = $derived.by(() => {
		const first = new Date(cursor.getFullYear(), cursor.getMonth(), 1);
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- built and read here, never state
		const start = new Date(first);
		start.setDate(first.getDate() - ((first.getDay() + 6) % 7));

		const out: { date: string; inMonth: boolean }[][] = [];
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- built and read here, never state
		const walker = new Date(start);
		for (let w = 0; w < 6; w++) {
			const row: { date: string; inMonth: boolean }[] = [];
			for (let d = 0; d < 7; d++) {
				row.push({ date: iso(walker), inMonth: walker.getMonth() === cursor.getMonth() });
				walker.setDate(walker.getDate() + 1);
			}
			// A sixth week (or a fifth) that is all next month is left out.
			if (row.some((cell) => cell.inMonth)) out.push(row);
		}
		return out;
	});

	const upcoming = $derived(entries.filter((e) => e.date >= today));

	/** The agenda by day: "Tonight", "Tomorrow", a weekday this week, then dates. */
	const agendaDays = $derived.by(() => {
		const out: { date: string; name: string; aside: string; entries: Entry[] }[] = [];
		for (const entry of upcoming) {
			const last = out.at(-1);
			if (last?.date === entry.date) {
				last.entries.push(entry);
				continue;
			}
			out.push({ date: entry.date, ...dayHeading(entry.date), entries: [entry] });
		}
		return out;
	});

	function dayHeading(date: string): { name: string; aside: string } {
		const days = daysFrom(date) ?? 99;
		const weekday = new Date(`${date}T12:00:00`).toLocaleDateString(undefined, {
			weekday: 'long'
		});
		const near = soon(date);
		if (days <= 1 && near) return { name: near, aside: prettyDate(date) };
		if (days < 7 && near) return { name: weekday, aside: near };
		return {
			name: new Date(`${date}T12:00:00`).toLocaleDateString(undefined, {
				weekday: 'long',
				day: 'numeric',
				month: 'long'
			}),
			aside: relativeDate(date)
		};
	}
	const monthLabel = $derived(
		cursor.toLocaleDateString(undefined, { month: 'long', year: 'numeric' })
	);
	const dayNames = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

	/** The month names the page while its grid is drawn. */
	const monthHead = $derived(view === 'month' && !loading && !failed && entries.length > 0);
	/** Looking at another month or day than today's: Today leads back. */
	const away = $derived(
		selected !== today ||
			cursor.getMonth() !== new Date().getMonth() ||
			cursor.getFullYear() !== new Date().getFullYear()
	);

	/** "Today · Saturday 19" for the days around now, "Saturday 26 December" after. */
	function listHeading(date: string): string {
		const at = new Date(`${date}T12:00:00`);
		const near = soon(date);
		const days = daysFrom(date) ?? 99;
		if (near && days >= -1 && days <= 1) {
			return `${near} · ${at.toLocaleDateString(undefined, { weekday: 'long', day: 'numeric' })}`;
		}
		return at.toLocaleDateString(undefined, { weekday: 'long', day: 'numeric', month: 'long' });
	}

	/** Under the grid: the day picked, then the next days that have something. */
	const fromPicked = $derived.by(() => {
		const out = [{ date: selected, entries: byDate.get(selected) ?? [] }];
		for (const [date, list] of byDate) {
			if (date > selected && out.length < 5) out.push({ date, entries: list });
		}
		return out;
	});

	/** Out already, so it can have been watched. */
	function aired(entry: Entry): boolean {
		return entry.air_at ? Date.parse(entry.air_at) <= Date.now() : entry.date <= today;
	}

	/** The tick on an episode's row: the title page's own, with its Undo. */
	async function tick(entry: Entry) {
		const { id, season_number: season, episode_number: episode } = entry;
		if (season === null || episode === null) return;
		const to = !entry.watched;
		entry.watched = to;
		try {
			const res = await api.setEpisodeWatched(id, season, episode, to);
			toasts.undoable(
				`${to ? 'Watched' : 'Not watched'}: ${entry.title} ${episodeCode(season, episode)}`,
				async () => {
					await api.setEpisodeWatched(id, season, episode, !to, undefined, res.cleared ?? []);
					entry.watched = !to;
				}
			);
		} catch (e) {
			entry.watched = !to;
			toasts.error(e);
		}
	}

	function shift(months: number) {
		cursor = new Date(cursor.getFullYear(), cursor.getMonth() + months, 1);
	}

	function goToday() {
		cursor = new Date();
		selected = today;
	}
</script>

<svelte:head>
	<title>{pageTitle(view === 'airing' ? 'Airing' : 'Calendar')}</title>
</svelte:head>

<div class="page">
	<div class="page-head" class:monthly={monthHead}>
		<div class="title">
			<h1>
				{#if monthHead}<span class="sr-only"
						>Calendar:
					</span>{monthLabel}{:else}{session.authenticated ? 'Calendar' : 'Airing'}{/if}
			</h1>
			{#if monthHead}
				<div class="steps">
					<button class="btn icon hit" aria-label="Previous month" onclick={() => shift(-1)}>
						<Icon name="chevron-left" size={18} />
					</button>
					<button class="btn icon hit" aria-label="Next month" onclick={() => shift(1)}>
						<Icon name="chevron-right" size={18} />
					</button>
					<button class="btn today-btn hit" class:away onclick={goToday}>Today</button>
				</div>
			{/if}
		</div>
		{#if session.authenticated}<div class="segmented" role="group" aria-label="View">
				<button
					class:on={view === 'month'}
					aria-pressed={view === 'month'}
					onclick={() => show('month')}>Month</button
				>
				<button
					class:on={view === 'agenda'}
					aria-pressed={view === 'agenda'}
					onclick={() => show('agenda')}>Agenda</button
				>
				<button
					class:on={view === 'airing'}
					aria-pressed={view === 'airing'}
					onclick={() => show('airing')}>Airing</button
				>
			</div>{/if}
	</div>

	{#if view === 'airing'}
		<AiringView />
	{:else if loading}
		<Spinner label="Loading the calendar" />
	{:else if failed}
		<LoadFailed {failed} onretry={load} />
	{:else if !entries.length}
		<Empty
			art="rest"
			title="Nothing scheduled"
			hint="Follow a show and its episodes appear here as they are announced."
		>
			<a class="btn primary" href="/search?type=shows">Find a show</a>
		</Empty>
	{:else if view === 'month'}
		<div class="grid" role="grid" aria-label={monthLabel}>
			{#each dayNames as day (day)}
				<span class="dayname"
					><span class="letter">{day.slice(0, 1)}</span><span class="rest">{day.slice(1)}</span
					></span
				>
			{/each}

			{#each weeks as week, w (w)}
				{#each week as cell (cell.date)}
					{@const items = collapse(byDate.get(cell.date) ?? [])}
					<button
						class="cell"
						class:dim={!cell.inMonth}
						class:today={cell.date === today}
						class:has={items.length > 0}
						class:picked={selected === cell.date}
						aria-label="{prettyDate(cell.date)}: {items.length
							? plural(items.length, 'title')
							: 'nothing'}"
						aria-pressed={selected === cell.date}
						onclick={() => (selected = cell.date)}
					>
						<span class="num">{Number(cell.date.slice(8, 10))}</span>

						<!-- A computer names who is on; a phone marks the day with a bar. -->
						{#if items.length}
							<span class="titles">
								{#each items.slice(0, items.length > 3 ? 2 : 3) as { entry, count } (entry.id)}
									<span class="mini" class:seen={entry.watched} style:--tone={entry.accent}>
										{entry.title}{count > 1 ? ` ×${count}` : ''}
									</span>
								{/each}
								{#if items.length > 3}<small class="more">+{items.length - 2} more</small>{/if}
							</span>
						{/if}
						<span class="bar" aria-hidden="true"></span>
					</button>
				{/each}
			{/each}
		</div>

		<div class="days" aria-live="polite">
			{#each fromPicked as day (day.date)}
				<section class="agenda-day" aria-label={listHeading(day.date)}>
					<h2>{listHeading(day.date)}</h2>
					{#if day.entries.length}
						<ul class="agenda">
							{#each day.entries as entry (`${entry.id}-${entry.season_number}-${entry.episode_number}`)}
								{@render row(entry)}
							{/each}
						</ul>
					{:else}
						<p class="muted nothing">Nothing on this day.</p>
					{/if}
				</section>
			{/each}
		</div>
	{:else}
		<div class="days">
			{#each agendaDays as day (day.date)}
				<section class="agenda-day" aria-label={day.name}>
					<h2>
						<span>{listHeading(day.date)}</span>
						<span class="aside">{relativeDate(day.date)}</span>
					</h2>
					<ul class="agenda">
						{#each day.entries as entry (`${entry.id}-${entry.season_number}-${entry.episode_number}`)}
							{@render row(entry)}
						{/each}
					</ul>
				</section>
			{/each}
			<a class="events-link" href="/events">
				<Icon name="ticket" size={16} />
				Countdowns to the big releases
				<Icon name="chevron-right" size={14} />
			</a>
		</div>
	{/if}
</div>

{#snippet row(entry: Entry)}
	{@const mark = episodeMark(entry.season_number, entry.episode_number, entry.episode_type)}
	{@const episode = entry.season_number !== null && entry.episode_number !== null}
	<li class="row">
		<a href={titleHref(entry)}>
			{#if entry.poster_path}
				<img src={img(entry.poster_path, 'w92')} alt="" loading="lazy" />
			{:else}
				<span class="no-art"><Icon name="film" size={14} /></span>
			{/if}
			<span class="what">
				{#if mark}<span class="mark">{mark}</span>{/if}
				<strong>{entry.title}</strong>
				<span class="faint">
					{#if entry.season_number !== null && entry.episode_number !== null}
						{episodeCode(entry.season_number, entry.episode_number)}
						{#if entry.episode_name}· {entry.episode_name}{/if}
						{#if entry.air_at}
							· {clockTime(entry.air_at)}
						{:else if entry.date >= today && !entry.watched}
							· time TBA
						{/if}
					{:else}
						Film release
					{/if}
				</span>
			</span>
		</a>
		{#if episode && (entry.watched || aired(entry))}
			<button
				class="btn icon tick"
				class:on={entry.watched}
				aria-pressed={entry.watched}
				aria-label="{entry.watched ? 'Watched' : 'Mark watched'}: {entry.title} {episodeCode(
					entry.season_number ?? 0,
					entry.episode_number ?? 0
				)}"
				onclick={() => tick(entry)}
			>
				<Icon name="check" size={18} />
			</button>
		{/if}
	</li>
{/snippet}

<style>
	.page-head {
		align-items: center;
		margin-bottom: 12px;
	}

	.title {
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
	}

	.steps {
		display: flex;
		align-items: center;
		gap: 10px;
	}

	.steps .btn {
		min-height: 40px;
	}

	.steps .btn.icon {
		width: 40px;
	}

	/* Seven columns: the weekdays, then a row a week. */
	.grid {
		display: grid;
		grid-template-columns: repeat(7, minmax(0, 1fr));
		gap: 12px 8px;
	}

	.dayname {
		padding-left: 8px;
		font-size: 0.75rem;
		font-weight: 600;
		line-height: 1.35;
		letter-spacing: 0.07em;
		text-transform: uppercase;
		color: var(--text-faint);
	}

	/* A day is a small panel of its own, with the titles on it as chips. */
	.cell {
		min-height: 116px;
		min-width: 0;
		display: flex;
		flex-direction: column;
		align-items: stretch;
		gap: 4px;
		padding: 8px;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--bg-elev);
		color: var(--text);
		font: inherit;
		text-align: left;
		cursor: pointer;
		transition:
			background var(--fast) var(--ease),
			border-color var(--fast) var(--ease);
	}

	.cell:hover {
		background: var(--bg-elev-2);
	}

	.cell.dim {
		background: color-mix(in srgb, var(--bg-elev) 40%, transparent);
	}

	.cell.dim .num {
		color: color-mix(in srgb, var(--text-faint) 50%, transparent);
	}

	.cell.picked {
		border-color: var(--ring);
		background: color-mix(in srgb, var(--accent) 8%, var(--bg-elev));
	}

	.cell.today {
		border-color: color-mix(in srgb, var(--accent) 80%, transparent);
	}

	.num {
		align-self: flex-start;
		font-size: 0.8125rem;
		font-weight: 600;
		line-height: 1.35;
		font-variant-numeric: tabular-nums;
	}

	.cell.today .num {
		display: inline-grid;
		place-items: center;
		min-width: 24px;
		height: 22px;
		padding: 0 6px;
		border-radius: 11px;
		background: var(--fill);
		color: var(--accent-ink);
		font-size: 0.75rem;
		font-weight: 700;
	}

	.titles {
		display: flex;
		flex-direction: column;
		gap: 4px;
		min-width: 0;
	}

	/* A title's chip wears the title's own colour, thinly. */
	.mini {
		display: block;
		min-width: 0;
		padding: 3px 6px;
		border-radius: 6px;
		background: color-mix(in srgb, var(--tone, var(--text-faint)) 28%, transparent);
		font-size: 0.6875rem;
		font-weight: 500;
		line-height: 1.2;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.mini.seen {
		opacity: 0.55;
	}

	.more {
		padding-left: 6px;
		font-size: 0.6875rem;
		color: var(--text-faint);
	}

	.bar {
		display: none;
	}

	/* The day picked and the days after it, as rows. */
	.days {
		display: flex;
		flex-direction: column;
		gap: 20px;
		max-width: 820px;
	}

	.grid + .days {
		margin-top: 28px;
	}

	.agenda-day h2 {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 12px;
		margin-bottom: 12px;
		font-size: 1rem;
		font-weight: 700;
	}

	.agenda-day .aside {
		font-size: 0.75rem;
		font-weight: 500;
		color: var(--text-faint);
	}

	.nothing {
		font-size: 0.8125rem;
	}

	.agenda {
		list-style: none;
		display: flex;
		flex-direction: column;
		gap: 10px;
		margin: 0;
		padding: 0;
	}

	.row {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 82px;
		padding: 10px 14px;
		border: 1px solid var(--line);
		border-radius: 18px;
		background: var(--bg-elev);
	}

	.row a {
		flex: 1;
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
		color: inherit;
		text-decoration: none;
	}

	.row img,
	.no-art {
		flex: none;
		width: 40px;
		height: 60px;
		border-radius: 6px;
		object-fit: cover;
		display: grid;
		place-items: center;
		background: var(--bg-elev-2);
		color: var(--text-faint);
	}

	.what {
		display: flex;
		flex-direction: column;
		gap: 3px;
		flex: 1;
		min-width: 0;
	}

	.what strong {
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 1.25;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.what .faint {
		font-size: 0.75rem;
		line-height: 1.25;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	/* Premiere and finale, over the show's name. */
	.mark {
		display: block;
		font-size: 0.625rem;
		font-weight: 700;
		letter-spacing: 0.07em;
		text-transform: uppercase;
		color: var(--accent-tint);
	}

	.row .tick {
		width: 40px;
		min-height: 40px;
	}

	.events-link {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		font-size: 0.875rem;
		font-weight: 600;
		color: var(--accent);
		text-decoration: none;
	}

	/* Too narrow for names in a day: the phone's bars from here down. */
	@media (max-width: 760px) {
		/* The name and its two steps, then the views with Today at their end. */
		.page-head {
			display: grid;
			grid-template-columns: minmax(0, 1fr) auto auto;
			align-items: center;
			gap: 12px 10px;
		}

		.title,
		.steps {
			display: contents;
		}

		h1,
		.segmented {
			grid-column: 1;
		}

		.monthly h1 {
			font-size: 1.625rem;
		}

		.steps .btn {
			min-height: 36px;
		}

		.steps .btn.icon {
			width: 36px;
		}

		/* A phone shows Today only when the page has left it. */
		.today-btn {
			grid-row: 2;
			grid-column: 2 / span 2;
			justify-self: end;
			padding: 0 12px;
		}

		.today-btn:not(.away) {
			display: none;
		}

		.grid {
			gap: 6px 7px;
		}

		.dayname {
			padding: 0;
			font-size: 0.6875rem;
			letter-spacing: 0;
			text-align: center;
		}

		.dayname .rest {
			display: none;
		}

		.cell,
		.cell.dim {
			min-height: 40px;
			align-items: center;
			justify-content: center;
			gap: 3px;
			padding: 4px 0;
			border-color: transparent;
			background: none;
		}

		.num,
		.cell.today .num {
			align-self: center;
			display: block;
			min-width: 0;
			height: auto;
			padding: 0;
			background: none;
			color: inherit;
			font-size: 0.8125rem;
			font-weight: 500;
		}

		.cell.dim .num {
			color: color-mix(in srgb, var(--text-faint) 45%, transparent);
		}

		.cell.today .num {
			color: var(--accent-tint);
			font-weight: 700;
		}

		.titles {
			display: none;
		}

		.bar {
			display: block;
			width: 14px;
			height: 3px;
			border-radius: 2px;
		}

		.cell.has .bar {
			background: var(--accent);
		}

		.cell.picked {
			background: var(--fill);
		}

		.cell.picked .num {
			color: var(--accent-ink);
			font-weight: 700;
		}

		.cell.picked.has .bar {
			background: var(--accent-ink);
		}

		.days {
			gap: 16px;
		}

		.grid + .days {
			margin-top: 18px;
		}
	}
</style>
