<script lang="ts">
	import { NAME, pageTitle } from '#lib/brand';
	import { stuck } from '#lib/stuck';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, img } from '#lib/api';
	import ActivityCard from '#lib/components/ActivityCard.svelte';
	import Avatar from '#lib/components/Avatar.svelte';
	import DiaryView from '#lib/components/DiaryView.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import LoadMore from '#lib/components/LoadMore.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { plural } from '#lib/format';
	import { avatarOf, personName } from '#lib/people.svelte';
	import { session } from '#lib/session.svelte';
	import { titleHref } from '#lib/titles';
	import { toasts } from '#lib/toast.svelte';
	import type { ActivityItem, PersonSummary } from '#lib/types';
	import { isReading } from '#lib/types';

	// What was watched, two ways: by everyone here, or your own diary. One
	// page, the view in the address so Back, a link and a reload keep it.
	const VIEWS = ['everyone', 'diary'] as const;
	type View = (typeof VIEWS)[number];
	const view = $derived.by((): View => {
		const asked = page.url.searchParams.get('view');
		return VIEWS.find((v) => v === asked) ?? 'everyone';
	});

	function show(next: View) {
		void goto(next === 'everyone' ? '/activity' : `/activity?view=${next}`, {
			replace: true,
			reset: false
		});
	}

	/** Whose watches the feed shows: everyone you may see, or whom you follow. */
	const who = $derived<'everyone' | 'following'>(
		page.url.searchParams.get('who') === 'following' ? 'following' : 'everyone'
	);

	function showWho(next: 'everyone' | 'following') {
		void goto(next === 'everyone' ? '/activity' : '/activity?who=following', {
			replace: true,
			reset: false
		});
	}

	let items = $state<ActivityItem[]>([]);
	let next = $state<string | null>(null);
	let loading = $state(true);
	let more = $state(false);

	let read: string | null = null;
	$effect(() => {
		// Read once per choice of whose, the first time the feed is shown.
		if (view !== 'everyone' || read === who) return;
		const asked = who;
		read = asked;
		loading = true;
		void api
			.allActivity(null, asked)
			.then((r) => {
				if (read !== asked) return;
				items = r.items;
				next = r.next;
			})
			.catch((e) => toasts.error(e))
			.finally(() => {
				if (read === asked) loading = false;
			});
	});

	async function loadMore() {
		if (!next || more) return;
		more = true;
		try {
			const asked = who;
			const r = await api.allActivity(next, asked);
			if (asked !== who) return;
			const seen = new Set(items.map(key));
			items = [...items, ...r.items.filter((i) => !seen.has(key(i)))];
			next = r.next;
		} catch (e) {
			toasts.error(e);
		} finally {
			more = false;
		}
	}

	/** A day's heading: what to call it, and its date quietly beside. */
	function dayName(at: string) {
		const d = new Date(at);
		const start = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
		const ago = Math.round((start(new Date()) - start(d)) / 86_400_000);
		const weekday = d.toLocaleDateString(undefined, { weekday: 'long' });
		return {
			name: ago === 0 ? 'Today' : ago === 1 ? 'Yesterday' : weekday,
			rest: d.toLocaleDateString(undefined, {
				day: 'numeric',
				month: 'long',
				year: d.getFullYear() === new Date().getFullYear() ? undefined : 'numeric'
			})
		};
	}

	// A manga's day is several cards, which may share a moment.
	const key = (i: ActivityItem) =>
		[
			i.who.username,
			i.title.id,
			i.at,
			i.did,
			i.volumes?.join(),
			i.range?.join() ?? i.episode,
			i.episodes
		].join(':');

	/** The cards under the day they happened, in your own time zone. */
	const days = $derived.by(() => {
		const out: { day: string; items: ActivityItem[] }[] = [];
		for (const item of items) {
			const d = new Date(item.at);
			const day = `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
			const last = out.at(-1);
			if (last?.day === day) last.items.push(item);
			else out.push({ day, items: [item] });
		}
		return out;
	});

	// --- beside the feed, on a computer: your people, and their week ---

	interface Shared {
		title: ActivityItem['title'];
		/** Who of the people you follow had it this week. */
		names: string[];
		latest: string;
	}

	let following = $state<PersonSummary[] | null>(null);
	let shared = $state<Shared[] | null>(null);

	const WEEK_MS = 7 * 86_400_000;
	/** As many pages of the feed as a week may need before giving up on it. */
	const WEEK_PAGES = 5;

	/** What the people you follow watched or read in the last seven days,
	 *  the titles most of them had first. Null when a week could not be read
	 *  whole, so nothing is counted short. */
	async function readWeek(): Promise<Shared[] | null> {
		const since = Date.now() - WEEK_MS;
		const all: ActivityItem[] = [];
		let before: string | null = null;
		let whole = false;
		for (let n = 0; n < WEEK_PAGES && !whole; n++) {
			const r = await api.allActivity(before, 'following');
			all.push(...r.items);
			const last = r.items.at(-1);
			whole = !r.next || !last || Date.parse(last.at) < since;
			before = r.next;
		}
		if (!whole) return null;
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- built and read here, never state
		const byTitle = new Map<number, Shared>();
		for (const item of all) {
			if (Date.parse(item.at) < since || item.did === 'planned') continue;
			const name = item.who.display_name || item.who.username;
			const found = byTitle.get(item.title.id);
			if (!found) byTitle.set(item.title.id, { title: item.title, names: [name], latest: item.at });
			else if (!found.names.includes(name)) found.names.push(name);
		}
		return [...byTitle.values()]
			.sort((a, b) => b.names.length - a.names.length || b.latest.localeCompare(a.latest))
			.slice(0, 4);
	}

	let besideRead = false;
	$effect(() => {
		// A phone draws neither panel, so it asks for neither.
		if (besideRead || view !== 'everyone' || !session.authenticated) return;
		if (!window.matchMedia('(min-width: 761px)').matches) return;
		besideRead = true;
		void api
			.profiles()
			.then((r) => (following = r.profiles.filter((p) => p.following && !p.me)))
			.catch(() => undefined);
		void readWeek()
			.then((r) => (shared = r))
			.catch(() => undefined);
	});

	function sharedLine(s: Shared): string {
		const verb = isReading(s.title.kind) ? 'read' : 'watched';
		return s.names.length === 1
			? `${s.names[0]} ${verb} it`
			: `${s.names.length} of them ${verb} it`;
	}
</script>

<svelte:head>
	<title>{pageTitle(view === 'diary' ? 'Diary' : 'Activity')}</title>
</svelte:head>

{#snippet head()}
	<h1>Activity</h1>
	<div class="segmented" role="group" aria-label="View">
		<button
			class:on={view === 'everyone'}
			aria-pressed={view === 'everyone'}
			onclick={() => show('everyone')}>Feed</button
		>
		<button
			class:on={view === 'diary'}
			aria-pressed={view === 'diary'}
			onclick={() => show('diary')}>Diary</button
		>
	</div>
{/snippet}

<div class="page">
	<PhoneHead title="Activity" back="/" />

	{#if view === 'diary'}
		<DiaryView {head} />
	{:else}
		<div class="columns">
			<div class="main">
				<div class="head-row">
					{@render head()}
					<div class="chips who" role="group" aria-label="Whose">
						<button
							class="chip"
							class:on={who === 'following'}
							aria-pressed={who === 'following'}
							onclick={() => showWho('following')}>Following</button
						>
						<button
							class="chip"
							class:on={who === 'everyone'}
							aria-pressed={who === 'everyone'}
							onclick={() => showWho('everyone')}>Everyone</button
						>
					</div>
				</div>

				{#if loading}
					<Spinner label="Loading activity" />
				{:else if !items.length}
					<Empty
						art="rest"
						title="Nothing yet"
						hint={who === 'following'
							? 'What the people you follow watch and read shows here.'
							: `What you and everyone on ${NAME} watch and read shows here.`}
					>
						{#if who === 'following'}
							<a class="btn primary" href="/people">Find people</a>
						{/if}
					</Empty>
				{:else}
					{#each days as group (group.day)}
						{@const d = dayName(group.items[0].at)}
						<section class="day">
							<h2 class="day-head" use:stuck>
								{d.name}<small>{d.rest}</small>
							</h2>
							<div class="rows">
								{#each group.items as item (key(item))}
									<ActivityCard {item} row />
								{/each}
							</div>
						</section>
					{/each}
					<LoadMore more={!!next} loading={more} onmore={loadMore} />
				{/if}
			</div>

			<aside class="side">
				{#if shared?.length}
					<section class="panel card">
						<h2>This week with your people</h2>
						<ul class="shared">
							{#each shared as s (s.title.id)}
								<li>
									<a href={titleHref(s.title)}>
										<span class="cover">
											{#if s.title.poster_path}<img
													src={img(s.title.poster_path, 'w154')}
													alt=""
													loading="lazy"
												/>{/if}
										</span>
										<span class="words">
											<strong>{s.title.name}</strong>
											<span class="small">{sharedLine(s)}</span>
										</span>
										<Icon name="chevron-right" size={16} />
									</a>
								</li>
							{/each}
						</ul>
					</section>
				{/if}

				{#if following}
					<section class="panel card">
						<h2>People</h2>
						<div class="people">
							{#if following.length}
								<ul class="faces">
									{#each following.slice(0, 6) as p (p.username)}
										<li>
											<a href="/people/{p.username}" title={personName(p)}>
												<Avatar src={avatarOf(p)} name={personName(p)} size={36} />
												<span class="sr-only">{personName(p)}</span>
											</a>
										</li>
									{/each}
								</ul>
							{/if}
							<p>
								{following.length
									? `You follow ${plural(following.length, 'person', 'people')}`
									: 'You follow nobody yet'}
							</p>
							<a class="btn" href="/people">Find people</a>
						</div>
					</section>
				{/if}
			</aside>
		</div>
	{/if}
</div>

<style>
	/* The feed, 820 wide, and what stands beside it. */
	.columns {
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

	/* The heading is drawn here and, through the snippet, inside the Diary. */
	.page :global(.head-row h1) {
		font-size: 2.5rem;
		line-height: 1.2;
	}

	.who {
		flex-wrap: nowrap;
		gap: 8px;
		margin-left: auto;
	}

	.day {
		margin-bottom: 20px;
		animation: day-in 360ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
	}

	@keyframes day-in {
		from {
			opacity: 0;
			transform: translateY(6px);
		}
	}

	/* A day is a quiet label at rest, and turns into a glass capsule only
	   while it rides under the bar, so the rows scrolling past never run
	   through its words. */
	.day-head {
		position: sticky;
		top: calc(var(--header-h) + 6px);
		z-index: 5;
		display: flex;
		align-items: baseline;
		gap: 8px;
		width: fit-content;
		margin: 0 0 6px -12px;
		padding: 6px 12px;
		border: 1px solid transparent;
		border-radius: var(--radius-pill);
		font-size: 0.875rem;
		font-weight: 600;
		color: var(--text-dim);
		transition:
			background-color var(--fast) var(--ease),
			border-color var(--fast) var(--ease),
			box-shadow var(--fast) var(--ease);
	}

	.day-head small {
		font-size: 0.75rem;
		font-weight: 500;
		letter-spacing: 0;
		color: var(--text-faint);
	}

	.day-head:global([data-stuck]) {
		border-color: var(--line);
		background: var(--bg-bar);
		backdrop-filter: var(--frost);
		box-shadow:
			inset 0 1px 0 var(--shine),
			0 10px 26px -18px rgb(0 0 0 / 0.7);
	}

	/* A touch screen blurs less (`--frost`), which let the rows' words show
	   through the capsule: there it is solid. */
	@media (pointer: coarse) {
		.day-head:global([data-stuck]) {
			background: var(--bg-float);
		}
	}

	/* A day is one quiet panel, its rows parted by a line. */
	.rows {
		overflow: hidden;
		border: 1px solid var(--line);
		border-radius: 18px;
		background: var(--bg-elev);
	}

	.rows > :global(* + *) {
		border-top: 1px solid var(--line);
	}

	/* Level with the first day, under the head's own row. */
	.side {
		display: flex;
		flex-direction: column;
		gap: 16px;
		min-width: 0;
		margin-top: 66px;
	}

	.panel {
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 16px;
	}

	.panel h2 {
		margin-bottom: 4px;
		font-size: 1rem;
	}

	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.shared a {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 76px;
		min-width: 0;
		color: inherit;
		text-decoration: none;
	}

	.shared a :global(.icon) {
		flex: none;
		color: var(--text-faint);
	}

	.cover {
		flex: none;
		width: 40px;
		height: 60px;
		border-radius: 6px;
		overflow: hidden;
		background: var(--bg-elev-2);
	}

	.cover img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.words {
		flex: 1;
		display: flex;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
	}

	.words strong {
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 1.25;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.small {
		font-size: 0.75rem;
		line-height: 1.25;
		color: var(--text-faint);
	}

	.people {
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
	}

	.people p {
		flex: 1;
		min-width: 0;
		font-size: 0.875rem;
		color: var(--text-dim);
	}

	/* Faces overlap by a quarter, each ringed in the page's colour. */
	.faces {
		flex: none;
		display: flex;
		padding-left: 8px;
	}

	.faces li {
		margin-left: -8px;
	}

	.faces a {
		display: block;
		border-radius: 50%;
		box-shadow: 0 0 0 2px var(--bg);
	}

	@media (max-width: 1100px) {
		.columns {
			grid-template-columns: minmax(0, 1fr);
		}

		.side {
			margin-top: 0;
		}
	}

	/* A phone names the page in its header: the switch and whose watches
	   share one row where they fit (whose goes under it on the narrowest),
	   and nothing stands beside the feed. */
	@media (max-width: 760px) {
		.page :global(.head-row h1) {
			display: none;
		}

		.head-row {
			flex-wrap: wrap;
			justify-content: flex-end;
			gap: 10px;
			min-height: 0;
			margin-bottom: 14px;
		}

		.who > .chip {
			min-height: 36px;
		}

		.side {
			display: none;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.day {
			animation: none;
		}
	}
</style>
