<script module lang="ts">
	import type { AiringWeek } from '#lib/types';

	/** The last week shown, so coming Back draws at once. */
	let kept: { key: string; week: AiringWeek } | null = null;
</script>

<script lang="ts">
	import { session } from '#lib/session.svelte';
	import { untrack } from 'svelte';
	import { addFrom } from '#lib/add';
	import { api, img } from '#lib/api';
	import Empty from '#lib/components/Empty.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import Select from '#lib/components/Select.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { viewerZone } from '#lib/day';
	import { failure, type Failure } from '#lib/failure';
	import { airTime, clockTime, plural } from '#lib/format';
	import { episodeMark } from '#lib/episode-mark';
	import { titleHref } from '#lib/titles';
	import type { AiringDay, AiringFilters, AiringItem } from '#lib/types';

	const CANNOT_LOAD = { title: 'Could not load what is airing', hint: 'Try again in a minute.' };

	let list = $state<'all' | 'mine'>('all');
	// Your list is an account's; signed out, every show is the list.
	$effect(() => {
		if (!session.authenticated) list = 'all';
	});
	let kind = $state<'' | 'shows' | 'anime' | 'films'>('');
	let genre = $state('');
	let term = $state('');
	let search = $state('');
	/** Weeks from this one: -1 is last week. */
	let offset = $state(0);

	let week = $state<AiringWeek | null>(kept?.week ?? null);
	/** Today where the viewer is, as the server counted it. */
	let today = $state<string | null>(kept?.week.today ?? null);
	let loading = $state(!kept);
	let failed = $state<Failure | null>(null);
	/** Days with more read in, by date. */
	let extra = $state<Record<string, AiringItem[]>>({});
	let growing = $state<string | null>(null);
	/** The day chosen in the list; none is today, or the week's first day. */
	let picked = $state<string | null>(null);
	/** Now, a minute at a time, for "in 28m" and what has aired. */
	let now = $state(Date.now());

	$effect(() => {
		const timer = setInterval(() => (now = Date.now()), 60_000);
		return () => clearInterval(timer);
	});

	const filters = $derived<AiringFilters>({
		list: list === 'mine' ? 'mine' : undefined,
		type: kind || undefined,
		genre: genre || undefined,
		q: search || undefined
	});

	// A pause while typing, so a name is one request rather than one a letter.
	$effect(() => {
		const typed = term.trim();
		const timer = setTimeout(() => (search = typed), 250);
		return () => clearTimeout(timer);
	});

	function addDays(day: string, n: number): string {
		const noon = Date.parse(`${day}T12:00:00Z`) + n * 86_400_000;
		return new Date(noon).toISOString().slice(0, 10);
	}

	$effect(() => {
		void load(filters, offset);
	});

	async function load(chosen: AiringFilters, weeks: number) {
		const start = untrack(() => today);
		const from = weeks === 0 || !start ? undefined : addDays(start, weeks * 7);
		const key = JSON.stringify([chosen, from ?? null]);
		if (kept?.key === key) {
			week = kept.week;
			loading = false;
			return;
		}
		loading = true;
		failed = null;
		try {
			const answer = await api.airing(chosen, from);
			// Only the latest choice is drawn, however the answers arrive.
			if (JSON.stringify(filters) !== JSON.stringify(chosen) || offset !== weeks) return;
			week = answer;
			today = answer.today;
			extra = {};
			kept = { key, week: answer };
		} catch (e) {
			failed = failure(e, CANNOT_LOAD);
		} finally {
			loading = false;
		}
	}

	async function showMore(day: AiringDay) {
		growing = day.date;
		try {
			const have = day.items.length + (extra[day.date]?.length ?? 0);
			const next = await api.airingDay(filters, day.date, have);
			extra = { ...extra, [day.date]: [...(extra[day.date] ?? []), ...next.items] };
		} catch {
			// The button stays for another try.
		} finally {
			growing = null;
		}
	}

	const canBack = $derived(!!week && addDays(week.today, (offset - 1) * 7) >= week.first);
	const canForward = $derived(!!week && addDays(week.today, (offset + 1) * 7) < week.last);
	const weekName = $derived(
		offset === 0
			? 'This week'
			: offset === -1
				? 'Last week'
				: offset === 1
					? 'Next week'
					: `In ${offset} weeks`
	);

	const range = $derived.by(() => {
		const days = week?.days ?? [];
		if (!days.length) return '';
		return `${dayDate(days[0].date)} – ${dayDate(days[days.length - 1].date)}`;
	});

	const anyFilter = $derived(list !== 'all' || !!kind || !!genre || !!search);
	/* On a phone the kinds, the search and the genre wait behind Filters:
	   shown, they were two more rows between the week and what is on. */
	let filtersOpen = $state(false);
	const folded = $derived((kind ? 1 : 0) + (genre ? 1 : 0) + (search ? 1 : 0));
	const nothing = $derived(!!week && week.days.every((d) => d.total === 0));
	const weekTotal = $derived((week?.days ?? []).reduce((n, d) => n + d.total, 0));

	const KINDS = [
		{ value: '', label: 'All' },
		{ value: 'shows', label: 'Shows' },
		{ value: 'anime', label: 'Anime' },
		{ value: 'films', label: 'Films' }
	] as const;
	const genreOptions = $derived([
		{ value: '', label: 'Every genre' },
		...(week?.genres ?? []).map((g) => ({ value: g, label: g }))
	]);

	function clearFilters() {
		list = 'all';
		kind = '';
		genre = '';
		term = '';
		search = '';
	}

	function dayName(date: string): string {
		if (week && date === week.today) return 'Today';
		if (week && date === addDays(week.today, 1)) return 'Tomorrow';
		if (week && date === addDays(week.today, -1)) return 'Yesterday';
		return new Date(`${date}T12:00:00Z`).toLocaleDateString(undefined, {
			weekday: 'long',
			timeZone: 'UTC'
		});
	}

	/** "Sat", for a day's tile. */
	function dayShort(date: string): string {
		return new Date(`${date}T12:00:00Z`).toLocaleDateString(undefined, {
			weekday: 'short',
			timeZone: 'UTC'
		});
	}

	function dayDate(date: string): string {
		return new Date(`${date}T12:00:00Z`).toLocaleDateString(undefined, {
			day: 'numeric',
			month: 'short',
			timeZone: 'UTC'
		});
	}

	const MONTHS = 'jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec';
	const WEEKDAYS = 'mon|tue|wed|thu|fri|sat|sun';
	/** A name that is only its day: soaps are named for it on TMDB
	    ("22/12/2026", "Tuesday 22nd December", "Tue 22 Dec 2026"), which
	    the row already says. */
	const DAY_NAME = new RegExp(
		`^(?:\\d{1,4}[./-]\\d{1,2}[./-]\\d{1,4}|(?:(?:${WEEKDAYS})[a-z]*,?\\s+)?\\d{1,2}(?:st|nd|rd|th)?\\s+(?:${MONTHS})[a-z]*\\.?(?:,?\\s+\\d{4})?|(?:${WEEKDAYS})[a-z]*,?\\s+(?:${MONTHS})[a-z]*\\s+\\d{1,2}(?:st|nd|rd|th)?(?:,?\\s+\\d{4})?)$`,
		'i'
	);

	/** TMDB's stand-in for a name it does not have yet, or a name that is
	    only the day it airs. */
	function named(item: AiringItem): string | null {
		const name = item.episode_name?.trim();
		return name && !/^Episode \d+$/i.test(name) && !DAY_NAME.test(name) ? name : null;
	}

	/** The day on show: the one picked, else today, else the week's first. */
	const shown = $derived.by(() => {
		const days = week?.days ?? [];
		return (
			days.find((d) => d.date === picked) ??
			days.find((d) => d.date === week?.today) ??
			days[0] ??
			null
		);
	});
	const shownItems = $derived(shown ? [...shown.items, ...(extra[shown.date] ?? [])] : []);

	const PARTS = ['Late night', 'Morning', 'Afternoon', 'Evening', 'Time TBA', 'Films'] as const;

	/** The hour a moment falls at where the viewer is. */
	function hourHere(at: string): number {
		const hour = new Intl.DateTimeFormat('en-GB', {
			hour: '2-digit',
			hourCycle: 'h23',
			timeZone: viewerZone()
		}).format(new Date(at));
		return Number(hour);
	}

	/** Its moment, or when its streamer usually puts episodes out. */
	const placedAt = (item: AiringItem) => item.air_at ?? item.usual_at;

	/** Today's shows that are out already: folded under a line, so the page
	 *  opens on what is still to come. All of them out leaves nothing to
	 *  open on, and then they are the day. */
	const earlier = $derived(
		shown && shown.date === week?.today
			? shownItems.filter((i) => i.kind === 'tv' && !!i.air_at && Date.parse(i.air_at) <= now)
			: []
	);
	const foldsEarlier = $derived(earlier.length > 0 && earlier.length < shownItems.length);
	let showEarlier = $state(false);

	/** The day's shows by part of the day, each timed part in time order (the
	 *  most watched first at the same minute), time TBA and films most
	 *  watched first. A streamer's usual hour places a show without a time. */
	const parts = $derived.by(() => {
		const out = PARTS.map((name) => ({ name, items: [] as AiringItem[] }));
		for (const item of shownItems) {
			if (foldsEarlier && !showEarlier && earlier.includes(item)) continue;
			if (item.kind === 'movie') {
				out[5].items.push(item);
				continue;
			}
			const at = placedAt(item);
			if (!at) {
				out[4].items.push(item);
				continue;
			}
			const hour = hourHere(at);
			out[hour < 6 ? 0 : hour < 12 ? 1 : hour < 18 ? 2 : 3].items.push(item);
		}
		// Stable, so a tie keeps the popularity order the list came in.
		for (const part of out.slice(0, 4)) {
			part.items.sort((a, b) => Date.parse(placedAt(a)!) - Date.parse(placedAt(b)!));
		}
		return out.filter((p) => p.items.length);
	});

	/** "in 28m", "in 2h 5m", "13h ago", "2d ago". */
	function fromNow(at: string): string {
		const minutes = Math.round((Date.parse(at) - now) / 60_000);
		const span = Math.abs(minutes);
		const text =
			span < 60
				? `${span}m`
				: span < 24 * 60
					? `${Math.floor(span / 60)}h${span % 60 && span < 600 ? ` ${span % 60}m` : ''}`
					: `${Math.round(span / (24 * 60))}d`;
		return minutes >= 0 ? `in ${text}` : `${text} ago`;
	}

	function aired(item: AiringItem): boolean {
		if (item.air_at) return Date.parse(item.air_at) <= now;
		return !!week && item.air_date < week.today;
	}

	/** "E19" in a first season, "S2 · E3" after it. */
	function code(item: AiringItem): string {
		return item.season > 1 ? `S${item.season} · E${item.episode}` : `E${item.episode}`;
	}

	/** Its time as a card's caption says it. */
	function when(item: AiringItem): string {
		if (item.air_at) return clockTime(item.air_at);
		return item.usual_at ? `usually ${clockTime(item.usual_at)}` : airTime(null);
	}

	/** What a row has room for after the code: the episode, how soon, where. */
	function rest(item: AiringItem): string {
		return [
			item.more ? plural(item.more + 1, 'episode') : named(item),
			item.air_at ? fromNow(item.air_at) : null,
			item.network
		]
			.filter(Boolean)
			.join(' · ');
	}

	let adding = $state<string | null>(null);

	/** A row's +: the same + as Search's, asking for a status as Settings says. */
	async function add(item: AiringItem, ev: MouseEvent) {
		adding = `${item.kind}${item.tmdb_id}`;
		// Called once it is in and again if its Undo is pressed: in, then out.
		let calls = 0;
		try {
			await addFrom(
				{ id: item.id, kind: item.kind, tmdb_id: item.tmdb_id, name: item.name },
				ev.currentTarget as HTMLElement,
				ev,
				() => (item.in_list = ++calls % 2 === 1)
			);
		} finally {
			adding = null;
		}
	}

	/** Out within three hours. */
	function soon(item: AiringItem): boolean {
		if (!item.air_at) return false;
		const left = Date.parse(item.air_at) - now;
		return left > 0 && left < 3 * 3_600_000;
	}
</script>

<!-- Everything on TMDB this week, Calendar's Airing view. -->
<div class="airing">
	<div class="bar">
		{#if week?.days.length}
			<nav class="days" aria-label="Days">
				{#each week.days as day (day.date)}
					<button
						class:on={day.date === shown?.date}
						aria-current={day.date === shown?.date ? 'date' : undefined}
						aria-label="{dayName(day.date)} {dayDate(day.date)}: {plural(day.total, 'title')}"
						onclick={() => (picked = day.date)}
					>
						<span class="dname">{dayShort(day.date)}</span>
						<strong>{Number(day.date.slice(8, 10))}</strong>
					</button>
				{/each}
			</nav>
		{/if}
		<div class="controls">
			{#if session.authenticated}
				<div class="chips" role="group" aria-label="Shows">
					<button
						class="chip"
						class:on={list === 'all'}
						aria-pressed={list === 'all'}
						onclick={() => (list = 'all')}>Everything</button
					>
					<button
						class="chip"
						class:on={list === 'mine'}
						aria-pressed={list === 'mine'}
						onclick={() => (list = 'mine')}>My shows</button
					>
				</div>
			{/if}
			<div class="tools">
				<button
					class="btn icon hit"
					aria-label="Previous week"
					disabled={!canBack || loading}
					onclick={() => offset--}
				>
					<Icon name="chevron-left" size={18} />
				</button>
				<button
					class="btn icon hit"
					aria-label="Next week"
					disabled={!canForward || loading}
					onclick={() => offset++}
				>
					<Icon name="chevron-right" size={18} />
				</button>
				<button
					class="btn fold hit"
					class:on={filtersOpen}
					aria-expanded={filtersOpen}
					aria-controls="airing-filters"
					aria-label={folded ? `Filters, ${folded} set` : 'Filters'}
					onclick={() => (filtersOpen = !filtersOpen)}
				>
					<Icon name="filter" size={18} />
					<span class="word">Filters</span>
					{#if folded}<span class="count">{folded}</span>{/if}
				</button>
			</div>
		</div>
	</div>

	<div class="filters" id="airing-filters" class:open={filtersOpen}>
		<div class="segmented" role="group" aria-label="Kind">
			{#each KINDS as option (option.value)}
				<button class="chip" class:on={kind === option.value} onclick={() => (kind = option.value)}>
					{option.label}
				</button>
			{/each}
		</div>
		<input
			class="input search"
			type="search"
			placeholder="Search this week"
			aria-label="Search this week"
			bind:value={term}
			enterkeyhint="search"
			onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
		/>

		<Select label="Genre" value={genre} options={genreOptions} onchange={(v) => (genre = v)} />
	</div>

	<p class="sub">
		{week?.ready && weekTotal ? `${weekName} · ${plural(weekTotal, 'title')} on air` : weekName}
		{#if range}· {range}{/if}
		{#if offset !== 0}
			<button class="back" onclick={() => (offset = 0)}>Back to this week</button>
		{/if}
	</p>

	{#if loading && !week}
		<Spinner label="Loading what is airing" />
	{:else if failed && !week}
		<LoadFailed {failed} onretry={() => load(filters, offset)} />
	{:else if week && !week.ready}
		<Empty
			art="rest"
			title="The week is on its way"
			hint="Every show on air appears here shortly. Check back in a few minutes."
		/>
	{:else if week && nothing}
		{#if anyFilter}
			<Empty art="search" title="Nothing matches" hint="Nothing on this week fits those filters.">
				<button class="btn primary" onclick={clearFilters}>Clear filters</button>
			</Empty>
		{:else}
			<Empty art="rest" title="Nothing on" hint="No episodes are listed for this week yet." />
		{/if}
	{:else if week && shown}
		<div class="list" class:stale={loading} aria-busy={loading}>
			{#if !shownItems.length}
				<p class="nothing faint">Nothing on this day.</p>
			{/if}
			{#if foldsEarlier}
				<button
					class="btn small earlier"
					aria-expanded={showEarlier}
					onclick={() => (showEarlier = !showEarlier)}
				>
					<Icon name={showEarlier ? 'chevron-up' : 'chevron-down'} size={16} />
					{showEarlier ? 'Hide' : 'Show'}
					{earlier.length} aired earlier today
				</button>
			{/if}
			{#each parts as part (part.name)}
				<section aria-label={part.name}>
					<h2 class="part">{part.name}</h2>
					<ul>
						{#each part.items as item (`${item.kind}${item.tmdb_id}`)}
							{@const mark =
								item.kind === 'tv'
									? episodeMark(item.season, item.episode, item.episode_type)
									: null}
							{@const more = item.kind === 'tv' ? rest(item) : ''}
							<li class:aired={aired(item)} class:soon={soon(item)} class:mine={item.in_list}>
								<a
									class="item"
									href={titleHref({ id: item.id, kind: item.kind, tmdb_id: item.tmdb_id })}
									rel={item.id ? undefined : 'nofollow'}
									title={more || undefined}
								>
									<span class="time" class:tba={!item.air_at}>
										{#if item.kind === 'movie'}
											Film
										{:else if placedAt(item)}
											{clockTime(placedAt(item))}
										{:else}
											TBA
										{/if}
									</span>
									<span class="art">
										{#if item.poster_path}
											<img src={img(item.poster_path, 'w342')} alt="" loading="lazy" />
										{:else}
											<span class="no-art"
												><Icon name={item.kind === 'movie' ? 'film' : 'tv'} size={18} /></span
											>
										{/if}
									</span>
									<span class="what">
										<strong class="name">{item.name}</strong>
										<span class="cap">
											{#if item.kind === 'movie'}
												Film · {item.release_type === 4 ? 'Digital' : 'In cinemas'}
											{:else}
												{#if mark}<span class="mark">{mark}</span> ·{/if}
												{code(item)}
												<span class="at">· {when(item)}</span>
												{#if !item.air_at && item.usual_at}<span class="usual">· usually</span>{/if}
												{#if more}<span class="rest">· {more}</span>{/if}
											{/if}
										</span>
									</span>
									{#if item.in_list}<span class="sr-only">In your list</span>{/if}
								</a>
								{#if item.in_list}
									<span class="btn icon on act" title="In your list" aria-hidden="true">
										<Icon name="check" size={18} />
									</span>
								{:else if session.authenticated}
									<button
										class="btn icon act"
										aria-label="Add {item.name} to your library"
										aria-haspopup="menu"
										disabled={adding === `${item.kind}${item.tmdb_id}`}
										onclick={(ev) => add(item, ev)}
									>
										<Icon name="plus" size={18} />
									</button>
								{/if}
							</li>
						{/each}
					</ul>
				</section>
			{/each}
			{#if shownItems.length < shown.total}
				<button
					class="btn ghost more"
					disabled={growing === shown.date}
					onclick={() => showMore(shown)}
				>
					{growing === shown.date ? 'Loading…' : `Show more (${shown.total - shownItems.length})`}
				</button>
			{/if}
		</div>
	{/if}

	<p class="credit faint">
		Air times from
		<a href="https://www.tvmaze.com" target="_blank" rel="noreferrer noopener">TVmaze</a>
		(<a
			href="https://creativecommons.org/licenses/by-sa/4.0/"
			target="_blank"
			rel="noreferrer noopener">CC BY-SA</a
		>) and
		<a href="https://anilist.co" target="_blank" rel="noreferrer noopener">AniList</a>. Everything
		else from TMDB.
	</p>
</div>

<style>
	.airing {
		display: flex;
		flex-direction: column;
		gap: 14px;
	}

	/* The week as seven tiles, then whose shows, the week's steps and Filters. */
	.bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px 16px;
	}

	.days {
		flex: 1 1 auto;
		display: flex;
		gap: 8px;
		min-width: 0;
	}

	.days button {
		flex: 0 1 120px;
		min-width: 0;
		height: 56px;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 1px;
		border: 1px solid transparent;
		border-radius: 14px;
		background: color-mix(in srgb, var(--bg-elev) 100%, var(--line));
		color: var(--text);
		font: inherit;
		cursor: pointer;
		transition:
			background var(--fast) var(--ease),
			border-color var(--fast) var(--ease);
	}

	.days button:hover {
		background: var(--bg-elev-2);
	}

	.dname {
		font-size: 0.625rem;
		font-weight: 600;
		line-height: 1.2;
		letter-spacing: 0.07em;
		text-transform: uppercase;
		color: var(--text-faint);
	}

	.days strong {
		font-size: 1.125rem;
		font-weight: 700;
		line-height: 1.2;
		font-variant-numeric: tabular-nums;
	}

	.days button.on {
		border-color: color-mix(in srgb, var(--accent) 70%, transparent);
		background: color-mix(in srgb, var(--accent) 24%, transparent);
	}

	.days button.on .dname {
		color: var(--accent-tint);
	}

	.controls {
		flex: none;
		display: flex;
		align-items: center;
		gap: 8px;
	}

	.chips {
		flex-wrap: nowrap;
		gap: 8px;
	}

	.tools {
		display: flex;
		align-items: center;
		gap: 8px;
	}

	.tools .btn {
		min-height: 40px;
	}

	.tools .btn.icon {
		width: 40px;
	}

	.fold {
		gap: 8px;
		padding: 0 14px;
	}

	.fold .count {
		display: inline-grid;
		place-items: center;
		min-width: 18px;
		height: 18px;
		padding: 0 5px;
		border-radius: var(--radius-pill);
		background: var(--fill);
		color: var(--accent-ink);
		font-size: 0.6875rem;
		font-weight: 700;
	}

	/* The kinds, the search and the genre wait behind Filters. */
	.filters {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
	}

	.filters:not(.open) {
		display: none;
	}

	.filters .search {
		flex: 1 1 220px;
		min-width: 0;
		max-width: 360px;
	}

	.sub {
		font-size: 0.75rem;
		line-height: 1.25;
		color: var(--text-faint);
	}

	.back {
		margin-left: 6px;
		padding: 0;
		border: 0;
		background: none;
		color: var(--accent);
		font: inherit;
		font-weight: 600;
		cursor: pointer;
	}

	.list {
		display: flex;
		flex-direction: column;
		gap: 14px;
		min-width: 0;
		transition: opacity var(--fast) var(--ease);
	}

	.list.stale {
		opacity: 0.55;
	}

	.part {
		margin-bottom: 14px;
		font-size: 1.125rem;
		font-weight: 700;
	}

	section {
		margin-bottom: 8px;
	}

	/* Fixed widths, never fractions: one show on a day stays a poster. */
	ul {
		list-style: none;
		display: grid;
		grid-template-columns: repeat(auto-fill, 146px);
		gap: 20px 16px;
		margin: 0;
		padding: 0;
	}

	li {
		position: relative;
		min-width: 0;
	}

	li.aired {
		opacity: 0.55;
	}

	.item {
		position: relative;
		display: flex;
		flex-direction: column;
		min-width: 0;
		color: inherit;
		text-decoration: none;
	}

	.time,
	.act,
	.usual,
	.rest {
		display: none;
	}

	.art {
		position: relative;
		display: block;
		width: 146px;
		height: 219px;
		border-radius: 10px;
		overflow: hidden;
		background: var(--bg-elev-2);
	}

	.art img,
	.no-art {
		width: 100%;
		height: 100%;
		object-fit: cover;
		display: grid;
		place-items: center;
		color: var(--text-faint);
	}

	/* A shade at the cover's foot, so the name over it reads on any poster. */
	.art::after {
		content: '';
		position: absolute;
		inset: 45% 0 0;
		background: linear-gradient(to top, rgb(5 6 11 / 0.88), transparent);
	}

	/* In your list: a bar of the accent along the cover's foot. */
	li.mine .art::before {
		content: '';
		position: absolute;
		inset: auto 0 0;
		z-index: 1;
		height: 4px;
		background: var(--accent);
	}

	.what {
		display: contents;
	}

	/* The cover is 219 tall, so the name's foot is 7px (11 with the bar) above that. */
	.name {
		position: absolute;
		left: 7px;
		right: 7px;
		top: 212px;
		transform: translateY(-100%);
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
		font-size: 0.9375rem;
		font-weight: 700;
		line-height: 1.2;
		color: rgb(255 255 255 / 0.92);
	}

	li.mine .name {
		top: 208px;
	}

	.cap {
		margin-top: 6px;
		font-size: 0.75rem;
		line-height: 1.25;
		color: var(--text-faint);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.mark {
		font-weight: 600;
		color: var(--accent-tint);
	}

	li.soon .at {
		color: var(--accent-tint);
	}

	.more {
		align-self: flex-start;
	}

	.nothing {
		margin: 0;
		font-size: 0.8125rem;
	}

	.credit {
		margin: 18px 0 0;
		font-size: 0.75rem;
		text-align: center;
	}

	.credit a {
		text-decoration: underline;
	}

	/* The tiles cannot all be 120 wide beside the controls: those go under. */
	@media (max-width: 1180px) {
		.bar {
			flex-wrap: wrap;
		}

		.days {
			flex-basis: 100%;
		}

		.days button {
			flex: 1 1 0;
		}

		.controls {
			flex: 1 1 100%;
			justify-content: space-between;
		}
	}

	@media (max-width: 380px) {
		.controls,
		.chips,
		.tools {
			gap: 6px;
		}

		.chips > .chip {
			padding: 0 10px;
		}
	}

	/* A phone: the week across the screen, and a row a show. */
	@media (max-width: 760px) {
		.airing {
			gap: 12px;
		}

		.days {
			gap: 7px;
		}

		.days button {
			height: 50px;
		}

		.days strong {
			font-size: 0.9375rem;
		}

		.chips > .chip {
			min-height: 36px;
		}

		.tools .btn {
			min-height: 36px;
		}

		.tools .btn.icon,
		.fold {
			width: 36px;
			padding: 0;
		}

		.fold .word {
			display: none;
		}

		/* Two chips and three buttons are wider than a 360 px phone: the
		   chips tighten, and on anything narrower they scroll. */
		.controls {
			min-width: 0;
		}

		.controls .chips {
			min-width: 0;
			overflow-x: auto;
			scrollbar-width: none;
		}

		.fold .count {
			position: absolute;
			top: -6px;
			right: -6px;
		}

		.filters {
			display: grid;
			grid-template-columns: minmax(0, 1fr) auto;
		}

		.filters .search {
			grid-row: 1;
			max-width: none;
		}

		.filters :global(.select) {
			grid-row: 1;
			grid-column: 2;
			width: auto;
		}

		.filters .segmented {
			grid-column: 1 / -1;
			justify-self: start;
		}

		.part {
			margin-bottom: 10px;
			font-size: 1rem;
		}

		ul {
			grid-template-columns: minmax(0, 1fr);
			gap: 10px;
		}

		li {
			display: flex;
			align-items: center;
			gap: 10px;
			min-height: 72px;
			padding: 8px 14px;
			border: 1px solid var(--line);
			border-radius: 18px;
			background: var(--bg-elev);
		}

		.item {
			flex: 1;
			flex-direction: row;
			align-items: center;
			gap: 10px;
		}

		.time {
			flex: none;
			display: block;
			width: 40px;
			font-size: 0.8125rem;
			font-weight: 600;
			line-height: 1.2;
			font-variant-numeric: tabular-nums;
			color: var(--text-dim);
			overflow-wrap: normal;
		}

		.time.tba {
			color: var(--text-faint);
		}

		li.soon .time {
			color: var(--accent-tint);
		}

		.art {
			flex: none;
			width: 36px;
			height: 54px;
			border-radius: 6px;
		}

		.art::after,
		li.mine .art::before {
			content: none;
		}

		.what {
			flex: 1;
			display: flex;
			flex-direction: column;
			gap: 3px;
			min-width: 0;
		}

		.name,
		li.mine .name {
			position: static;
			transform: none;
			display: block;
			font-weight: 600;
			line-height: 1.25;
			color: var(--text);
			white-space: nowrap;
			text-overflow: ellipsis;
		}

		.cap {
			margin-top: 0;
		}

		/* The time has its own column here. */
		.at {
			display: none;
		}

		.usual,
		.rest {
			display: inline;
		}

		.act {
			flex: none;
			display: inline-flex;
			width: 38px;
			min-height: 38px;
		}
	}
</style>
