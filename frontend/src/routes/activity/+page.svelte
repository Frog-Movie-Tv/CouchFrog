<script lang="ts">
	import { NAME, pageTitle } from '#lib/brand';
	import { stuck } from '#lib/stuck';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '#lib/api';
	import ActivityCard from '#lib/components/ActivityCard.svelte';
	import DiaryView from '#lib/components/DiaryView.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import LoadMore from '#lib/components/LoadMore.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { toasts } from '#lib/toast.svelte';
	import type { ActivityItem } from '#lib/types';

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

	const key = (i: ActivityItem) => `${i.who.username}:${i.title.id}:${i.at}`;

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
</script>

<svelte:head>
	<title>{pageTitle(view === 'diary' ? 'Diary' : 'Activity')}</title>
</svelte:head>

<div class="page">
	<div class="page-head">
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
	</div>

	{#if view !== 'diary'}
		<div class="segmented who" role="group" aria-label="Whose">
			<button
				class:on={who === 'everyone'}
				aria-pressed={who === 'everyone'}
				onclick={() => showWho('everyone')}>Everyone</button
			>
			<button
				class:on={who === 'following'}
				aria-pressed={who === 'following'}
				onclick={() => showWho('following')}>Following</button
			>
		</div>
	{/if}

	{#if view === 'diary'}
		<DiaryView />
	{:else if loading}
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
				<div class="cards">
					{#each group.items as item (key(item))}
						<ActivityCard {item} />
					{/each}
				</div>
			</section>
		{/each}
		<LoadMore more={!!next} loading={more} onmore={loadMore} />
	{/if}
</div>

<style>
	.who {
		margin: -6px 0 22px;
	}

	.day {
		margin-bottom: 28px;
		animation: day-in 360ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
	}

	@keyframes day-in {
		from {
			opacity: 0;
			transform: translateY(6px);
		}
	}

	/* A day reads like any section heading at rest, and turns into a glass
	   capsule only while it rides under the bar, so the cards scrolling past
	   never run through its words. */
	.day-head {
		position: sticky;
		top: calc(var(--header-h) + 6px);
		z-index: 5;
		display: flex;
		align-items: baseline;
		gap: 10px;
		width: fit-content;
		margin: 0 0 14px -14px;
		padding: 6px 14px;
		border: 1px solid transparent;
		border-radius: var(--radius-pill);
		font-size: 1.35rem;
		transition:
			background-color var(--fast) var(--ease),
			border-color var(--fast) var(--ease),
			box-shadow var(--fast) var(--ease);
	}

	.day-head small {
		font-size: 0.85rem;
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

	/* A touch screen blurs less (`--frost`), which let the cards' words show
	   through the capsule: there it is solid. */
	@media (pointer: coarse) {
		.day-head:global([data-stuck]) {
			background: var(--bg-float);
		}
	}

	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 280px), 1fr));
		gap: 12px;
	}

	@media (prefers-reduced-motion: reduce) {
		.day {
			animation: none;
		}
	}
</style>
