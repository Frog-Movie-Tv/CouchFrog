<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { addAs, seenIt } from '#lib/add';
	import { api, img } from '#lib/api';
	import Countdown from '#lib/components/Countdown.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import EventTools from '#lib/components/EventTools.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { daysFrom } from '#lib/day';
	import { eventDay, isOut, opening } from '#lib/events';
	import { failure, type Failure } from '#lib/failure';
	import { session } from '#lib/session.svelte';
	import { titleHref } from '#lib/titles';
	import { toasts } from '#lib/toast.svelte';
	import type { EventSummary } from '#lib/types';

	let events = $state<EventSummary[]>([]);
	/** Every event kept off Home (Settings → Home and menus → Events). */
	let allHidden = $state(false);
	let loading = $state(true);
	let failed = $state<Failure | null>(null);

	/** Administrators run events from here: each has its tools under it,
	 *  and one switched off for everyone is listed for them too. */
	const admin = $derived(session.status?.role === 'admin' || session.status?.role === 'owner');
	let managed = $state<Record<string, EventSummary>>({});
	/** Events an administrator removed, which can be put back while their
	 *  film still shows. Administrators only. */
	let removed = $state<EventSummary[]>([]);

	async function load() {
		failed = null;
		try {
			const [found, run] = await Promise.all([
				api.events(),
				admin ? api.adminEvents().catch(() => null) : Promise.resolve(null)
			]);
			const listed = new Set(found.events.map((e) => e.slug));
			events = [...found.events, ...(run?.events ?? []).filter((e) => !listed.has(e.slug))].sort(
				(a, b) => Date.parse(a.zero) - Date.parse(b.zero)
			);
			managed = Object.fromEntries((run?.events ?? []).map((e) => [e.slug, e]));
			removed = run?.removed ?? [];
			allHidden = found.all_hidden ?? false;
		} catch (e) {
			failed = failure(e, { title: 'Could not load events', hint: 'Try again in a minute.' });
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		void load();
	});

	/** Now, a quarter of a minute at a time: a countdown reaching zero turns
	 *  its card into one that is out. */
	let now = $state(Date.now());
	$effect(() => {
		const every = setInterval(() => (now = Date.now()), 15_000);
		return () => clearInterval(every);
	});

	const groups = $derived(
		[
			{
				name: 'Now',
				events: events.filter((e) => e.phase === 'live' || e.phase === 'premiered')
			},
			{ name: 'Scheduled', events: events.filter((e) => e.phase === 'scheduled') },
			{ name: 'Past', events: events.filter((e) => e.phase === 'past').reverse() }
		].filter((g) => g.events.length)
	);

	/** "Friday" within the week, else "16 December". */
	function dayWord(day: string): string {
		const days = daysFrom(day.slice(0, 10));
		if (days !== null && days <= 0 && days > -7) {
			if (days === 0) return 'today';
			if (days === -1) return 'yesterday';
			return new Date(`${day.slice(0, 10)}T12:00:00`).toLocaleDateString('en-GB', {
				weekday: 'long'
			});
		}
		return eventDay(day.slice(0, 10));
	}

	/** The small line over the title. */
	function labelOf(e: EventSummary): string {
		if (e.phase === 'past') return `Opened ${eventDay(e.day)}`;
		if (isOut(e, now)) return `Out now · since ${dayWord(e.day)}`;
		return opening(e);
	}

	/** Seen already, by the title's own record. */
	const watched = (e: EventSummary) =>
		e.title.kind === 'movie' && e.title.entry?.status === 'completed';

	/** "Seen on Friday", from the day it was last watched. */
	function seenLine(e: EventSummary): string {
		const at = e.title.last_watched_at;
		if (!at) return 'Seen it';
		const word = dayWord(at);
		return word === 'today' || word === 'yesterday' ? `Seen ${word}` : `Seen on ${word}`;
	}

	let busy = $state<string | null>(null);

	async function watchlist(e: EventSummary) {
		busy = e.slug;
		try {
			await addAs({ id: e.title.id, name: e.title.name, kind: e.title.kind }, 'planned', load);
		} finally {
			busy = null;
		}
	}

	async function seen(e: EventSummary) {
		busy = e.slug;
		try {
			await seenIt(
				{ id: e.title.id, name: e.title.name, kind: e.title.kind },
				!!e.title.entry,
				load
			);
		} finally {
			busy = null;
		}
	}

	/** Events on Home and their reminders, for this account. */
	async function setAll(on: boolean) {
		const before = allHidden;
		allHidden = !on;
		try {
			await api.hideAllEvents(!on);
		} catch (err) {
			allHidden = before;
			toasts.error(err);
		}
	}

	async function putBack(e: EventSummary) {
		try {
			await api.restoreEvent(e.slug);
			toasts.push(`${e.title.name} is an event again`);
			await load();
		} catch (err) {
			toasts.error(err);
		}
	}

	async function show(e: EventSummary) {
		try {
			await api.showEvent(e.slug);
			await load();
		} catch (err) {
			toasts.error(err);
		}
	}
</script>

<svelte:head>
	<title>{pageTitle('Events')}</title>
</svelte:head>

{#snippet card(e: EventSummary, gone: boolean)}
	{@const out = isOut(e, now)}
	{@const film = e.title.kind === 'movie'}
	{@const picture = e.title.backdrop_path
		? img(e.title.backdrop_path, 'w780')
		: img(e.title.poster_path, 'w342')}
	{@const badge = (managed[e.slug] ?? e).badge}
	<li class="event" class:past={e.phase === 'past' || gone} style:--event-accent={e.accent.accent}>
		{#if picture}<img class="picture" src={picture} alt="" loading="lazy" />{/if}
		<span class="shade" aria-hidden="true"></span>
		<div class="words">
			<span class="label" class:out={out && !gone}>
				{gone ? 'Removed for everyone' : labelOf(e)}
			</span>
			<h3>
				{#if gone}{e.title.name}{:else}<a class="name" href="/events/{e.slug}">{e.title.name}</a
					>{/if}
			</h3>
			{#if gone}
				<div class="actions">
					<button class="btn large glass" onclick={() => putBack(e)}>Put back</button>
				</div>
			{:else}
				{#if !out}
					<Countdown zero={e.zero} onzero={() => (now = Date.now())} />
				{/if}
				{#if e.phase === 'scheduled'}
					<p class="line">
						Shows on Home from {new Date(e.shows_from).toLocaleDateString('en-GB', {
							day: 'numeric',
							month: 'long'
						})}
					</p>
				{/if}
				{#if badge?.held}
					<p class="held">You hold its {badge.name} badge</p>
				{/if}
				<div class="actions">
					{#if out && film && !watched(e)}
						<button class="btn large primary" disabled={busy === e.slug} onclick={() => seen(e)}>
							<Icon name="check" size={18} />
							I've seen it
						</button>
					{:else if out && watched(e)}
						<a class="btn large primary" href={titleHref(e.title)}>
							<Icon name="check" size={18} />
							{seenLine(e)}
						</a>
					{:else if !out && !e.title.entry}
						<button
							class="btn large primary"
							disabled={busy === e.slug}
							onclick={() => watchlist(e)}
						>
							<Icon name="plus" size={18} />
							Add to watchlist
						</button>
					{/if}
					<a class="btn large glass" href={titleHref(e.title)}>
						{film ? 'See the film' : 'See the show'}
					</a>
					{#if e.hidden && !allHidden && e.phase !== 'past'}
						<button class="btn large glass" onclick={() => show(e)}>
							<Icon name="eye" size={18} />
							Show on Home
						</button>
					{/if}
				</div>
			{/if}
		</div>
		{#if !gone && managed[e.slug]}
			<EventTools
				e={managed[e.slug]}
				onchanged={load}
				onremoved={(slug) => {
					events = events.filter((x) => x.slug !== slug);
					removed = [...removed, e];
				}}
			/>
		{/if}
	</li>
{/snippet}

{#snippet onHome()}
	<label class="on-home card">
		<span class="about">
			<strong>Events on Home</strong>
			<span class="faint">
				{allHidden
					? 'Hidden from Home, with their reminders.'
					: 'A countdown takes the hero while one is near.'}
			</span>
		</span>
		<input
			type="checkbox"
			class="toggle-switch"
			checked={!allHidden}
			aria-label="Events on Home"
			onchange={(ev) => setAll(ev.currentTarget.checked)}
		/>
	</label>
{/snippet}

<div class="page">
	<PhoneHead title="Events" back="/" />
	<div class="page-head">
		<div>
			<h1>Events</h1>
			<p class="sub">
				The biggest films in cinemas and on their way, each with its countdown. They add themselves.
			</p>
		</div>
	</div>

	{#if loading}
		<Spinner label="Loading events" />
	{:else if failed}
		<LoadFailed {failed} onretry={load} />
	{:else if !events.length && !removed.length}
		<Empty art="rest" title="No events yet" hint="Countdowns to the big releases show up here.">
			<a class="btn" href="/calendar">Calendar</a>
		</Empty>
	{:else}
		{#each groups as g, i (g.name)}
			<section class="group" aria-label={g.name}>
				<!-- What is on now needs no name: it is what the page is for. -->
				{#if g.name !== 'Now'}<h2 class="group-name">{g.name}</h2>{/if}
				<ul class="events">
					{#each g.events as e (e.slug)}
						{@render card(e, false)}
					{/each}
				</ul>
			</section>
			{#if i === 0}{@render onHome()}{/if}
		{/each}
		{#if !groups.length}{@render onHome()}{/if}
		{#if removed.length}
			<section class="group" aria-label="Removed">
				<h2 class="group-name">Removed</h2>
				<ul class="events">
					{#each removed as e (e.slug)}
						{@render card(e, true)}
					{/each}
				</ul>
			</section>
		{/if}
	{/if}
</div>

<style>
	.page-head {
		margin-bottom: 16px;
	}

	.page-head .sub {
		margin-top: 16px;
		font-size: 0.9375rem;
		line-height: 1.2;
	}

	.group {
		margin-bottom: 16px;
	}

	.group-name {
		margin: 16px 0 14px;
	}

	.events {
		list-style: none;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 16px;
		margin: 0;
		padding: 0;
	}

	/* An event is its picture, under a shade dark enough at the words' side
	   that they are always light on it, whatever the theme. */
	.event {
		position: relative;
		isolation: isolate;
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 300px;
		overflow: hidden;
		border-radius: 24px;
		background: linear-gradient(
			160deg,
			var(--event-accent, var(--accent)),
			color-mix(in srgb, var(--event-accent, var(--accent)) 22%, #000)
		);
		color: #fff;
		--tile-w: 80px;
		--tile-h: 64px;
		--tile-n: 1.625rem;
	}

	.picture {
		position: absolute;
		inset: 0;
		z-index: -2;
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: center 25%;
	}

	.past .picture {
		filter: saturate(0.4);
		opacity: 0.7;
	}

	.shade {
		position: absolute;
		inset: 0;
		z-index: -1;
		background: linear-gradient(90deg, rgb(5 6 11 / 0.85) 0%, rgb(5 6 11 / 0.1) 65%);
	}

	.words {
		flex: 1;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 12px;
		min-width: 0;
		padding: 28px 28px 28px;
	}

	/* With the administrator's bar under them, the words stand closer to it. */
	.words:not(:last-child) {
		padding-bottom: 10px;
	}

	.label {
		display: inline-flex;
		align-items: center;
		max-width: 100%;
		padding: 5px 9px;
		border-radius: 9px;
		background: color-mix(in srgb, var(--accent) 26%, transparent);
		color: rgb(255 255 255 / 0.95);
		font-size: 0.6875rem;
		font-weight: 600;
		line-height: 1.2;
		letter-spacing: 0.07em;
		text-transform: uppercase;
	}

	.label.out {
		background: color-mix(in srgb, var(--status-completed) 26%, transparent);
	}

	.event h3 {
		max-width: 100%;
		font-size: 2.125rem;
		line-height: 1.2;
	}

	/* The whole picture opens the event; its buttons stand over that. */
	.name::after {
		content: '';
		position: absolute;
		inset: 0;
		z-index: 0;
	}

	.line,
	.held {
		font-size: 0.8125rem;
		line-height: 1.25;
	}

	.line {
		color: rgb(255 255 255 / 0.8);
	}

	.held {
		font-weight: 600;
		color: var(--warn);
	}

	.actions {
		position: relative;
		z-index: 1;
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
		margin-top: auto;
	}

	.actions .btn {
		min-height: 46px;
		padding: 0 16px;
		font-size: 0.875rem;
		color: #fff;
	}

	/* A second button on a picture: dark glass. */
	.btn.glass {
		background: var(--on-picture);
		border-color: var(--on-picture-line);
	}

	.event :global(.countdown),
	.event :global(.tools) {
		position: relative;
		z-index: 1;
	}

	/* The switch that keeps every event off Home, and its reminders quiet. */
	.on-home {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		margin-bottom: 16px;
		padding: 14px 18px;
		border-radius: 18px;
		cursor: pointer;
	}

	.about {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}

	.about strong {
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 1.2;
	}

	.about .faint {
		font-size: 0.75rem;
		line-height: 1.25;
	}

	@media (max-width: 1000px) {
		.events {
			grid-template-columns: minmax(0, 1fr);
		}
	}

	/* A phone names the page in its header. */
	@media (max-width: 760px) {
		.page-head {
			display: none;
		}

		.group,
		.on-home {
			margin-bottom: 12px;
		}

		.events {
			gap: 12px;
		}

		.event {
			min-height: 0;
		}

		.words {
			gap: 8px;
			padding: 18px 18px 28px;
		}

		.words:not(:last-child) {
			padding-bottom: 28px;
		}

		.event h3 {
			font-size: 1.375rem;
		}

		.actions .btn {
			min-height: 40px;
		}

		.event :global(.countdown) {
			width: 250px;
			gap: 6px;
			--tile-h: 50px;
			--tile-n: 1.25rem;
		}

		.on-home {
			padding: 10px 14px;
		}
	}
</style>
