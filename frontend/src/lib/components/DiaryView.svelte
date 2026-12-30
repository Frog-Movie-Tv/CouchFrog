<script lang="ts">
	/* The diary: what was watched, day by day, a month at a time or all of it,
	   and any title in it by name. Activity shows it as its Diary view, under
	   the head it hands over. */
	import type { Snippet } from 'svelte';
	import { titleHref } from '#lib/titles';
	import Score from '#lib/components/Score.svelte';
	import { api, img, SEARCH_PAUSE } from '#lib/api';
	import Empty from '#lib/components/Empty.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import LoadMore from '#lib/components/LoadMore.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import YearInReview from '#lib/components/YearInReview.svelte';
	import { localDay } from '#lib/day';
	import { failure, type Failure } from '#lib/failure';
	import { episodeCode, plural, prettyDate } from '#lib/format';
	import { session } from '#lib/session.svelte';
	import { settings } from '#lib/settings.svelte';
	import { toasts } from '#lib/toast.svelte';
	import { whenWatched } from '#lib/when.svelte';
	import { volumesNamed } from '#lib/volumes';
	import {
		isReading,
		KIND_ICON,
		StepWord,
		stepWord,
		type DiaryEntry as Entry,
		type DiaryEpisode as Episode,
		type UndatedEntry
	} from '#lib/types';
	import { contextMenu, type MenuSource } from '#lib/menu.svelte';
	import { namesOf, peoplePicker, reachable } from '#lib/people.svelte';

	interface Props {
		/** The page's own heading and view switch, drawn at the head of the list. */
		head?: Snippet;
	}

	let { head }: Props = $props();

	let entries = $state<Entry[]>([]);
	let total = $state(0);
	let undated = $state(0);
	let loading = $state(true);
	let failed = $state<Failure | null>(null);
	let loadingMore = $state(false);
	let open = $state<string | null>(null);

	/** Every month under the other, rather than one at a time. */
	let everything = $state(false);
	let term = $state('');
	/** The words last asked for: `term`, once typing pauses. */
	let asked = $state('');
	$effect(() => {
		const words = term.trim();
		const timer = setTimeout(() => (asked = words), words ? SEARCH_PAUSE : 0);
		return () => clearTimeout(timer);
	});
	// A search is over the whole diary, whichever month was open.
	const all = $derived(everything || !!asked);

	$effect(() => {
		if (!session.authenticated) return;
		void load(0, asked);
	});

	/** Which reading is the last one asked for: an older answer is dropped. */
	let turn = 0;

	async function load(offset: number, q = asked) {
		// One page at a time: the same page read twice would list its entries twice.
		if (offset > 0 && loadingMore) return;
		const mine = offset > 0 ? turn : ++turn;
		loadingMore = offset > 0;
		if (offset === 0) failed = null;
		try {
			const data = await api.diary({ q, limit: 60, offset });
			if (mine !== turn) return;
			if (offset === 0) {
				loose = [];
				looseDone = false;
				at = 0;
				gaveUp = false;
			}
			entries = offset === 0 ? data.entries : [...entries, ...data.entries];
			total = data.total;
			undated = data.undated;
		} catch (e) {
			if (mine !== turn) return;
			if (offset > 0) toasts.error(e);
			else
				failed = failure(e, { title: 'Could not load your diary', hint: 'Try again in a minute.' });
		} finally {
			if (mine === turn) {
				loading = false;
				loadingMore = false;
			}
		}
	}

	/** Watches with no date, after every day that has one. */
	let loose = $state<UndatedEntry[]>([]);
	let looseDone = $state(false);
	let loadingLoose = $state(false);
	const LOOSE_PAGE = 60;

	async function loadLoose() {
		if (loadingLoose) return;
		const mine = turn;
		loadingLoose = true;
		try {
			const r = await api.diaryUndated({ q: asked, limit: LOOSE_PAGE, offset: loose.length });
			if (mine !== turn) return;
			loose = [...loose, ...r.entries];
			looseDone = r.entries.length < LOOSE_PAGE;
		} catch (e) {
			if (mine !== turn) return;
			// Not asked again and again; opening the diary afresh reads it.
			looseDone = true;
			toasts.error(e);
		} finally {
			loadingLoose = false;
		}
	}

	const keyOf = (e: Entry) => `${e.day}-${e.id}-${e.film}`;

	const months = $derived.by(() => {
		const out: { key: string; label: string; entries: Entry[] }[] = [];
		for (const entry of entries) {
			const key = entry.day.slice(0, 7);
			let bucket = out.find((m) => m.key === key);
			if (!bucket) {
				const date = new Date(`${key}-01T00:00:00Z`);
				bucket = {
					key,
					label: Number.isNaN(date.getTime())
						? key
						: date.toLocaleDateString(undefined, { month: 'long', year: 'numeric' }),
					entries: []
				};
				out.push(bucket);
			}
			bucket.entries.push(entry);
		}
		return out;
	});

	/** The month on the page: 0 is the newest with something in it. */
	let at = $state(0);
	const shown = $derived(months[Math.min(at, months.length - 1)] ?? null);
	/** Everything of the month on the page has been read. */
	const whole = $derived(at < months.length - 1 || entries.length >= total);

	// The last month read may go on past what was asked for: read on until
	// it is whole, so its days and its figures are all there.
	let gaveUp = $state(false);
	$effect(() => {
		if (all || loading || failed || loadingMore || whole || !entries.length || gaveUp) return;
		const had = entries.length;
		// A page that could not be read is not asked for again and again.
		void load(had).then(() => {
			if (entries.length === had) gaveUp = true;
		});
	});

	// An earlier month is here once the one on the page is whole: reading
	// on stops at the first entry of the month before it.
	const canOlder = $derived(at < months.length - 1);

	/** A month's entries under the day they were on. */
	function byDay(list: Entry[]) {
		const out: { day: string; entries: Entry[] }[] = [];
		for (const entry of list) {
			const last = out.at(-1);
			if (last?.day === entry.day) last.entries.push(entry);
			else out.push({ day: entry.day, entries: [entry] });
		}
		return out;
	}

	/** The month in figures, from its own entries. */
	const figures = $derived.by(() => {
		const list = shown?.entries ?? [];
		const sum = (keep: (e: Entry) => boolean) =>
			list.filter(keep).reduce((n, e) => n + Math.max(1, e.count), 0);
		// Pages, issues and chapters are never one number; the last two only
		// when the month has some.
		const issues = sum((e) => e.kind === 'comic');
		const pages = sum((e) => !!e.by_page);
		return [
			{ label: 'Films', value: sum((e) => e.film) },
			{ label: 'Episodes', value: sum((e) => !e.film && !isReading(e.kind)) },
			{
				label: 'Chapters',
				value: sum((e) => isReading(e.kind) && e.kind !== 'comic' && !e.by_page)
			},
			...(issues ? [{ label: 'Issues', value: issues }] : []),
			...(pages ? [{ label: 'Pages', value: pages }] : []),
			{ label: 'Days', value: byDay(list).length }
		];
	});

	const thisMonth = $derived(shown?.key === localDay().slice(0, 7));
	const shownYear = $derived(Number(shown?.key.slice(0, 4)) || new Date().getFullYear());
	let reviewYear = $state<number | null>(null);

	/**
	 * "S04E08" for one, "S04E08–E12" for a run, "S01E01–E04, E29–E38" for
	 * two runs with a gap. More gaps than that and only the ends are shown,
	 * beside the count.
	 */
	function range(episodes: Episode[]): string {
		if (!episodes.length) return '';
		const runs: [Episode, Episode][] = [];
		for (const ep of episodes) {
			const run = runs.at(-1);
			if (
				run &&
				run[1].season_number === ep.season_number &&
				run[1].episode_number + 1 === ep.episode_number
			) {
				run[1] = ep;
			} else {
				runs.push([ep, ep]);
			}
		}
		const shown = runs.length <= 2 ? runs : [[runs[0][0], runs[runs.length - 1][1]] as const];
		let season: number | null = null;
		return shown
			.map(([a, b]) => {
				const start =
					a.season_number === season
						? `E${String(a.episode_number).padStart(2, '0')}`
						: episodeCode(a.season_number, a.episode_number);
				season = b.season_number;
				if (a === b) return start;
				const end =
					b.season_number === a.season_number
						? `E${String(b.episode_number).padStart(2, '0')}`
						: episodeCode(b.season_number, b.episode_number);
				return `${start}–${end}`;
			})
			.join(', ');
	}

	/** What a day's reading is counted in. */
	const partOf = (entry: Entry) => stepWord(entry.kind, entry.by_page);

	/** "Chapters 12–15", "Pages 80–120" or "Chapter 12", for a day's reading. */
	function chapterRange(entry: Entry): string {
		const chapters = entry.chapters ?? [];
		const part = StepWord(entry.kind, entry.by_page);
		if (!chapters.length) return '';
		const first = chapters[0];
		const last = chapters[chapters.length - 1];
		const range = first === last ? `${part} ${first}` : `${part}s ${first}–${last}`;
		return entry.volumes?.length ? `${range} · ${volumesNamed(entry.volumes)} finished` : range;
	}

	async function changeDate(entry: Entry) {
		const manga = isReading(entry.kind);
		const what = entry.film ? 'Film' : plural(entry.count, manga ? partOf(entry) : 'episode');
		const answer = await whenWatched.ask(entry.title, `${what} on ${prettyDate(entry.day)}`, {
			allowToday: false,
			film: entry.film,
			reading: manga,
			day: entry.day,
			confirm: 'Change date'
		});
		if (!answer) return;
		try {
			const { changed } = await api.redateDiary(entry.id, entry.day, answer);
			toasts.push(
				entry.kind === 'book'
					? answer.when === 'unknown'
						? 'Reading moved out of the diary'
						: 'Reading redated'
					: isReading(entry.kind)
						? answer.when === 'unknown'
							? `${plural(changed, partOf(entry))} moved out of the diary`
							: `${plural(changed, partOf(entry))} redated`
						: answer.when === 'unknown'
							? `${plural(changed, 'watch', 'watches')} moved out of the diary`
							: `${plural(changed, 'watch', 'watches')} redated`
			);
			open = null;
			await load(0);
		} catch (e) {
			toasts.error(e);
		}
	}

	/** Who a day's watches of a title were with: added people are told. */
	async function watchedWith(entry: Entry) {
		const chosen = await peoplePicker.ask({
			heading: `Watched ${entry.title} with`,
			purpose: 'together',
			picked: (entry.with ?? []).map((c) => c.id),
			confirm: 'Save',
			allowNone: true
		});
		if (!chosen) return;
		try {
			const { with: now } = await api.setDiaryWith({
				title_id: entry.id,
				day: entry.day,
				film: entry.film,
				with: chosen.ids
			});
			entries = entries.map((e) => (keyOf(e) === keyOf(entry) ? { ...e, with: now } : e));
			toasts.push(now.length ? `Watched with ${namesOf(now)}` : 'Watched alone');
		} catch (e) {
			toasts.error(e);
		}
	}

	/** A right-click or a hold on an entry: its date, and who it was with. */
	function entryMenu(entry: Entry): MenuSource {
		return {
			title: entry.title,
			items: () => [
				{ label: 'Change date', icon: 'calendar', run: () => changeDate(entry) },
				...(!isReading(entry.kind) && reachable.together
					? [{ label: 'Watched with…', icon: 'users' as const, run: () => watchedWith(entry) }]
					: [])
			]
		};
	}

	/** "Mon", in the reader's language, for a YYYY-MM-DD day. */
	function weekday(day: string): string {
		return new Date(`${day}T12:00:00`).toLocaleDateString(undefined, { weekday: 'short' });
	}
</script>

{#snippet dayList(list: Entry[], label: string | undefined)}
	<ol class="days" aria-label={label}>
		{#each byDay(list) as group (group.day)}
			<li class="day">
				<span class="date">
					<strong>{Number(group.day.slice(8, 10))}</strong>
					<small>{weekday(group.day)}</small>
				</span>
				<ul class="entries">
					{#each group.entries as entry (keyOf(entry))}
						{@const key = keyOf(entry)}
						{@const expandable = entry.episodes.length > 1}
						{@const rated = (entry.film || isReading(entry.kind)) && entry.rating !== null}
						<li class="entry" use:contextMenu={entryMenu(entry)}>
							<div class="row">
								<a class="art" href={titleHref(entry)} aria-label={entry.title}>
									{#if entry.poster_path}
										<img src={img(entry.poster_path, 'w92')} alt="" loading="lazy" />
									{:else}
										<Icon name={KIND_ICON[entry.kind]} size={16} />
									{/if}
								</a>

								<button
									class="what"
									aria-expanded={expandable ? open === key : undefined}
									disabled={!expandable}
									onclick={() => (open = open === key ? null : key)}
								>
									<span class="line">
										<strong>{entry.title}</strong>
										{#if entry.rewatch}<span class="tag">Rewatch</span>{/if}
										{#if entry.imported}<span class="tag">Imported</span>{/if}
									</span>
									<span class="detail">
										{#if isReading(entry.kind)}
											{chapterRange(entry)}
											{#if entry.count > 1}· {plural(entry.count, partOf(entry))}{/if}
										{:else if entry.film}
											Film
										{:else if entry.episodes.length === 1}
											{range(entry.episodes)}
											{#if entry.episodes[0].name}· {entry.episodes[0].name}{/if}
										{:else}
											{range(entry.episodes)} · {plural(entry.count, 'episode')}
											<Icon name={open === key ? 'chevron-up' : 'chevron-down'} size={13} />
										{/if}
										{#if entry.with?.length}
											<span class="with inline">· with {namesOf(entry.with)}</span>
										{/if}
									</span>
								</button>

								{#if entry.with?.length}
									<span class="with aside" aria-hidden="true">with {namesOf(entry.with)}</span>
								{/if}

								{#if rated}
									<span class="score">
										{#if settings.current.scoreFormat !== 'star5'}
											<Icon name="star" size={14} filled />
										{/if}
										<Score value={entry.rating} />
									</span>
								{/if}

								<button
									class="icon-btn hit"
									aria-label="Change date for {entry.title} on {entry.day}"
									title="Change date"
									onclick={() => changeDate(entry)}
								>
									<Icon name="calendar" size={15} />
								</button>
							</div>

							{#if expandable && open === key}
								<ul class="episodes">
									{#each entry.episodes as ep, n (n)}
										<li>
											<span class="code">{episodeCode(ep.season_number, ep.episode_number)}</span>
											<span class="ep-name">{ep.name ?? 'Untitled'}</span>
										</li>
									{/each}
								</ul>
							{/if}
						</li>
					{/each}
				</ul>
			</li>
		{/each}
	</ol>
{/snippet}

<div class="diary">
	<div class="main">
		<div class="head-row">
			{@render head?.()}
			{#if shown && !all}
				<div class="stepper">
					<button
						class="btn icon hit"
						aria-label="Earlier month"
						disabled={!canOlder}
						onclick={() => at++}
					>
						<Icon name="chevron-left" size={18} />
					</button>
					<strong aria-live="polite">{shown.label}</strong>
					<button
						class="btn icon hit"
						aria-label="Later month"
						disabled={at === 0}
						onclick={() => (at = Math.max(0, at - 1))}
					>
						<Icon name="chevron-right" size={18} />
					</button>
				</div>
			{/if}
		</div>

		{#if entries.length || undated || term}
			<div class="tools">
				<label class="find">
					<Icon name="search" size={17} />
					<input
						bind:value={term}
						placeholder="Search your diary"
						aria-label="Search your diary"
						autocomplete="off"
						autocapitalize="off"
						spellcheck="false"
						enterkeyhint="search"
						onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
					/>
					{#if term}
						<button class="clear hit" aria-label="Clear search" onclick={() => (term = '')}>
							<Icon name="x" size={16} />
						</button>
					{/if}
				</label>
				<button
					class="chip"
					class:on={everything}
					aria-pressed={everything}
					onclick={() => (everything = !everything)}
				>
					Full history
				</button>
			</div>
		{/if}

		{#if loading}
			<Spinner label="Reading your diary" />
		{:else if failed}
			<LoadFailed {failed} onretry={() => load(0)} />
		{:else if asked && !entries.length && !undated}
			<Empty
				art="search"
				title="Nothing by that name"
				hint="Check the spelling, or try part of the title."
			/>
		{:else if all && (entries.length || undated)}
			{#each months as month (month.key)}
				<section class="month">
					<h2>{month.label}</h2>
					{@render dayList(month.entries, month.label)}
				</section>
			{/each}
			<LoadMore
				more={entries.length < total}
				loading={loadingMore}
				onmore={() => load(entries.length)}
			/>
			{#if undated && entries.length >= total}
				<section class="month">
					<h2>Without a date</h2>
					<ul class="entries">
						{#each loose as entry (`${entry.id}-${entry.film}`)}
							<li class="entry">
								<a class="row loose" href={titleHref(entry)}>
									<span class="art">
										{#if entry.poster_path}
											<img src={img(entry.poster_path, 'w92')} alt="" loading="lazy" />
										{:else}
											<Icon name={KIND_ICON[entry.kind]} size={16} />
										{/if}
									</span>
									<span class="what">
										<span class="line"><strong>{entry.title}</strong></span>
										<span class="detail">
											{#if entry.film}
												Film{#if entry.count > 1}&nbsp;· {entry.count} times{/if}
											{:else}
												{plural(entry.count, 'episode')}
											{/if}
										</span>
									</span>
								</a>
							</li>
						{/each}
					</ul>
					<LoadMore more={!looseDone} loading={loadingLoose} onmore={loadLoose} />
				</section>
			{/if}
		{:else if !entries.length}
			<Empty
				art="rest"
				title="Your diary is empty"
				hint={undated
					? `${plural(undated, 'watch', 'watches')} without a date are counted, but not shown here.`
					: 'Tick an episode, mark a film watched or read a chapter, and it shows up here.'}
			>
				{#if undated}
					<button class="btn primary" onclick={() => (everything = true)}>Show them</button>
				{:else}
					<a class="btn primary" href="/library">Open library</a>
				{/if}
			</Empty>
		{:else}
			{@render dayList(shown?.entries ?? [], shown?.label)}

			{#if !whole && !gaveUp}
				<Spinner label="Reading the rest of the month" />
			{/if}

			{#if undated}
				<p class="undated">
					{plural(undated, 'watch', 'watches')} without a date are counted, but not shown here.
					<button onclick={() => (everything = true)}>Show them</button>
				</p>
			{/if}
		{/if}
	</div>

	{#if shown && !all}
		<aside class="side">
			<section class="panel card" aria-busy={!whole}>
				<h2>{thisMonth ? 'This month' : shown.label}</h2>
				<dl class="figures" class:settling={!whole}>
					{#each figures as f (f.label)}
						<div class="figure">
							<dd>{f.value}</dd>
							<dt>{f.label}</dt>
						</div>
					{/each}
				</dl>
				<button class="btn on review" onclick={() => (reviewYear = shownYear)}>
					<Icon name="star" size={18} />
					{shownYear} in review
				</button>
				{#if total}<p class="count">{plural(total, 'entry', 'entries')} in your diary</p>{/if}
			</section>
		</aside>
	{/if}
</div>

{#if reviewYear}
	<YearInReview year={reviewYear} onclose={() => (reviewYear = null)} />
{/if}

<style>
	/* The list, 820 wide, and the month's panel beside it. */
	.diary {
		display: grid;
		grid-template-columns: minmax(0, 820px) minmax(0, 420px);
		justify-content: space-between;
		gap: 24px 40px;
		align-items: start;
	}

	.main {
		min-width: 0;
	}

	.head-row {
		display: flex;
		align-items: center;
		gap: 12px 18px;
		min-height: 48px;
		margin-bottom: 18px;
	}

	.stepper {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-left: auto;
	}

	.stepper strong {
		font-size: 0.9375rem;
		font-weight: 600;
		white-space: nowrap;
	}

	.tools {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-bottom: 18px;
	}

	.find {
		display: flex;
		flex: 1;
		align-items: center;
		gap: 10px;
		min-width: 0;
		max-width: 360px;
		height: 42px;
		padding: 0 14px;
		background: var(--bg-elev-2);
		border: 1px solid var(--line);
		border-radius: var(--radius-btn);
		color: var(--text-faint);
		transition: border-color var(--fast) var(--ease);
	}

	.find:focus-within {
		border-color: var(--accent);
	}

	.find input {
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

	.tools .chip {
		flex: none;
	}

	.month:not(:first-of-type) {
		margin-top: 28px;
	}

	.month h2 {
		margin-bottom: 12px;
		font-size: 1rem;
		font-weight: 600;
	}

	.loose {
		color: inherit;
		text-decoration: none;
	}

	.undated button {
		padding: 0;
		border: 0;
		background: none;
		color: var(--accent);
		font: inherit;
		font-weight: 600;
		cursor: pointer;
	}

	.days,
	.entries {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.days {
		display: flex;
		flex-direction: column;
		gap: 14px;
	}

	.day {
		display: grid;
		grid-template-columns: 56px minmax(0, 1fr);
		gap: 16px;
	}

	.date {
		display: flex;
		flex-direction: column;
		padding-top: 8px;
	}

	.date strong {
		font-size: 1.75rem;
		font-weight: 700;
		line-height: 1.2;
		font-variant-numeric: tabular-nums;
	}

	.date small {
		font-size: 0.6875rem;
		font-weight: 600;
		letter-spacing: 0.07em;
		text-transform: uppercase;
		color: var(--text-faint);
	}

	.entries {
		display: flex;
		flex-direction: column;
		gap: 8px;
		min-width: 0;
	}

	.entry {
		min-width: 0;
		padding: 10px 14px;
		border: 1px solid var(--line);
		border-radius: 18px;
		background: var(--bg-elev);
	}

	.row {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 60px;
		min-width: 0;
	}

	.art {
		flex: none;
		display: grid;
		place-items: center;
		width: 40px;
		height: 60px;
		border-radius: 6px;
		overflow: hidden;
		background: var(--bg-elev-2);
		color: var(--text-faint);
	}

	.art img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.what {
		flex: 1;
		display: flex;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}

	.what:disabled {
		cursor: default;
	}

	.line {
		display: flex;
		align-items: baseline;
		gap: 8px;
		min-width: 0;
	}

	.line strong {
		min-width: 0;
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 1.25;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.tag {
		flex: none;
		font-size: 0.6875rem;
		font-weight: 600;
		color: var(--text-faint);
	}

	.detail {
		display: flex;
		align-items: center;
		gap: 4px;
		min-width: 0;
		font-size: 0.75rem;
		line-height: 1.25;
		color: var(--text-faint);
		white-space: nowrap;
		overflow: hidden;
	}

	.with.inline {
		display: none;
	}

	.with.aside {
		flex: none;
		max-width: 30%;
		font-size: 0.75rem;
		color: var(--text-dim);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.score {
		flex: none;
		display: inline-flex;
		align-items: center;
		gap: 4px;
		font-size: 0.8125rem;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}

	.score :global(.icon) {
		color: var(--warn);
	}

	.icon-btn {
		flex: none;
		display: grid;
		place-items: center;
		width: 32px;
		height: 32px;
		border: 0;
		border-radius: 10px;
		background: none;
		color: var(--text-faint);
		cursor: pointer;
	}

	.icon-btn:hover {
		color: var(--text);
		background: var(--bg-elev-2);
	}

	.episodes {
		list-style: none;
		margin: 8px 0 2px 52px;
		padding: 4px 0 4px 14px;
		border-left: 2px solid var(--line);
		max-height: 340px;
		overflow-y: auto;
	}

	.episodes li {
		display: flex;
		align-items: baseline;
		gap: 10px;
		padding: 5px 0;
		font-size: 0.8125rem;
	}

	.code {
		flex: none;
		color: var(--text-faint);
		font-size: 0.75rem;
		font-variant-numeric: tabular-nums;
	}

	.ep-name {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.undated {
		padding: 20px 0;
		text-align: center;
		font-size: 0.75rem;
		color: var(--text-faint);
	}

	/* Level with the first day, under the head's own row. */
	.side {
		min-width: 0;
		margin-top: 66px;
	}

	.panel {
		display: flex;
		flex-direction: column;
		gap: 12px;
		padding: 16px;
	}

	.panel h2 {
		font-size: 1rem;
	}

	.figures {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 12px;
		margin: 0;
		transition: opacity var(--fast) var(--ease);
	}

	.figures.settling {
		opacity: 0.5;
	}

	.figure {
		display: flex;
		flex-direction: column;
		gap: 2px;
		padding: 16px;
		border: 1px solid var(--line);
		border-radius: 18px;
		background: var(--bg-elev);
	}

	/* An odd number of figures ends on a full row. */
	.figure:last-child:nth-child(odd) {
		grid-column: 1 / -1;
	}

	.figure dd {
		margin: 0;
		font-size: 1.5rem;
		font-weight: 700;
		line-height: 1.2;
		font-variant-numeric: tabular-nums;
	}

	.figure dt {
		font-size: 0.8125rem;
		color: var(--text-dim);
	}

	.review {
		min-height: 46px;
	}

	.count {
		font-size: 0.75rem;
		color: var(--text-faint);
	}

	@media (max-width: 1100px) {
		.diary {
			grid-template-columns: minmax(0, 1fr);
		}

		.side {
			margin-top: 0;
		}
	}

	/* A phone: the month and its steps on a row of their own, and the
	   company in the entry's line. The month's panel is a computer's. */
	@media (max-width: 760px) {
		/* The switch at the left, where the Feed has it. */
		.head-row {
			flex-wrap: wrap;
			min-height: 0;
			margin-bottom: 14px;
		}

		.stepper {
			flex: 1 1 100%;
			margin-left: 0;
		}

		.stepper strong {
			order: -1;
			margin-right: auto;
			font-size: 1rem;
		}

		/* "Chapters 1–285 · Volumes 1–30 finished" takes a second line. */
		.detail {
			flex-wrap: wrap;
			white-space: normal;
		}

		.stepper .btn {
			width: 36px;
			min-height: 36px;
		}

		.day {
			grid-template-columns: 40px minmax(0, 1fr);
			gap: 10px;
		}

		.date strong {
			font-size: 1.375rem;
		}

		.with.aside {
			display: none;
		}

		.with.inline {
			display: inline;
			overflow: hidden;
			text-overflow: ellipsis;
		}

		.episodes {
			margin-left: 0;
		}

		.side {
			display: none;
		}
	}
</style>
