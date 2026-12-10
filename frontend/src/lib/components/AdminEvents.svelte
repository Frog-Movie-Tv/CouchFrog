<script lang="ts">
	import { api, img } from '#lib/api';
	import { eventDay } from '#lib/events';
	import { toasts } from '#lib/toast.svelte';
	import type { EventSummary, SearchItem } from '#lib/types';
	import Empty from './Empty.svelte';
	import Icon from './Icon.svelte';

	/*
	 * Administration → Events. Pick a film or a show and it becomes an event:
	 * the day it opens, its picture and its badge all come from the title.
	 * After that an event can be switched off for everyone, pinned to one
	 * moment, or removed; it goes by itself a week after it opens.
	 */

	let events = $state<EventSummary[]>([]);
	let loading = $state(true);
	/** The moment being typed for each event, as the date field holds it. */
	let pins = $state<Record<string, string>>({});
	/** The one event whose moment is being typed. */
	let pinning = $state<string | null>(null);

	/** An ISO moment as a local date field reads it. */
	function local(iso: string): string {
		const d = new Date(iso);
		const p = (n: number) => String(n).padStart(2, '0');
		return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
	}

	async function load() {
		try {
			events = (await api.adminEvents()).events;
			pins = Object.fromEntries(events.map((e) => [e.slug, e.pinned ? local(e.zero) : '']));
		} catch (e) {
			toasts.error(e);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		void load();
	});

	// --- making one ---------------------------------------------------------
	let query = $state('');
	let found = $state<SearchItem[]>([]);
	let searching = $state(false);
	let picked = $state<SearchItem | null>(null);
	let name = $state('');
	let day = $state('');
	let season = $state('');
	let making = $state(false);

	$effect(() => {
		const q = query.trim();
		if (q.length < 2 || picked) {
			found = [];
			return;
		}
		const ctl = new AbortController();
		const wait = setTimeout(async () => {
			searching = true;
			try {
				const answer = await api.search(q, 1, {}, ctl.signal);
				found = answer.results.filter((r) => r.kind === 'movie' || r.kind === 'tv').slice(0, 8);
			} catch {
				// A search cut short by the next keystroke says nothing.
			} finally {
				searching = false;
			}
		}, 300);
		return () => {
			clearTimeout(wait);
			ctl.abort();
		};
	});

	function pick(item: SearchItem) {
		picked = item;
		name = '';
		day = '';
		season = '';
	}

	function reset() {
		picked = null;
		query = '';
		found = [];
	}

	async function make() {
		if (!picked) return;
		making = true;
		try {
			const n = Number(season);
			const { slug } = await api.makeEvent({
				title_id: picked.id ?? undefined,
				kind: picked.kind,
				tmdb_id: picked.tmdb_id,
				anilist_id: picked.anilist_id ?? null,
				name: name.trim() || undefined,
				day: day || undefined,
				season: picked.kind === 'tv' && n > 0 ? n : undefined
			});
			toasts.push(`${picked.name} is an event`);
			reset();
			await load();
			document.getElementById(`event-${slug}`)?.scrollIntoView({ block: 'nearest' });
		} catch (err) {
			toasts.error(err);
		} finally {
			making = false;
		}
	}

	// --- one event ------------------------------------------------------------
	async function toggle(e: EventSummary) {
		const on = e.on === false;
		try {
			await api.setEventOn(e.slug, on);
			e.on = on;
			toasts.push(
				on ? `${e.title.name} is on for everyone` : `${e.title.name} is off for everyone`
			);
		} catch (err) {
			toasts.error(err);
		}
	}

	async function pin(e: EventSummary, clear = false) {
		const typed = clear ? '' : (pins[e.slug] ?? '');
		try {
			await api.pinEvent(e.slug, typed ? new Date(typed).toISOString() : null);
			toasts.push(
				typed
					? `Pinned to ${new Date(typed).toLocaleString('en-GB')}`
					: 'Back to midnight, where each person is'
			);
			pinning = null;
			await load();
		} catch (err) {
			toasts.error(err);
		}
	}

	async function remove(e: EventSummary) {
		try {
			await api.removeEvent(e.slug);
			events = events.filter((x) => x.slug !== e.slug);
			toasts.undoable(`${e.title.name} is no longer an event`, async () => {
				const { slug } = await api.makeEvent({
					title_id: e.title.id,
					name: e.name,
					day: e.day,
					season: e.season ?? undefined
				});
				if (e.pinned) await api.pinEvent(slug, e.zero);
				if (e.on === false) await api.setEventOn(slug, false);
				await load();
			});
		} catch (err) {
			toasts.error(err);
		}
	}
</script>

<section class="make card">
	<h3>Make an event</h3>
	<p class="hint">
		Pick a film or a show. Its day, picture and badge come with it, and it leaves Home a week after
		it opens.
	</p>
	{#if picked}
		<div class="picked">
			{#if picked.poster_path}
				<img src={img(picked.poster_path, 'w92')} alt="" />
			{/if}
			<div class="picked-words">
				<strong>{picked.name}</strong>
				<span
					>{[picked.kind === 'movie' ? 'Film' : 'Show', picked.year]
						.filter(Boolean)
						.join(' · ')}</span
				>
			</div>
			<button class="btn ghost" onclick={reset}>Change</button>
		</div>
		<div class="fields">
			<label>
				<span>Short name <em>optional</em></span>
				<input class="input" bind:value={name} placeholder={picked.name} maxlength="80" />
			</label>
			<label>
				<span>Opens <em>optional</em></span>
				<input class="input" type="date" bind:value={day} />
			</label>
			{#if picked.kind === 'tv'}
				<label>
					<span>Season <em>optional</em></span>
					<input
						class="input"
						type="number"
						min="1"
						inputmode="numeric"
						bind:value={season}
						placeholder="Next"
					/>
				</label>
			{/if}
		</div>
		<button class="btn primary" onclick={make} disabled={making}>
			<Icon name="plus" size={16} />
			Make event
		</button>
	{:else}
		<input
			class="input"
			type="search"
			placeholder="Search films and shows"
			aria-label="Search films and shows"
			bind:value={query}
		/>
		{#if found.length}
			<ul class="found">
				{#each found as item (`${item.kind}:${item.tmdb_id ?? item.anilist_id ?? item.name}`)}
					<li>
						<button class="hit" onclick={() => pick(item)}>
							{#if item.poster_path}
								<img src={img(item.poster_path, 'w92')} alt="" loading="lazy" />
							{:else}
								<span class="blank"></span>
							{/if}
							<span class="picked-words">
								<strong>{item.name}</strong>
								<span
									>{[item.kind === 'movie' ? 'Film' : 'Show', item.year]
										.filter(Boolean)
										.join(' · ')}</span
								>
							</span>
						</button>
					</li>
				{/each}
			</ul>
		{:else if searching}
			<p class="hint">Searching…</p>
		{/if}
	{/if}
</section>

{#if loading}
	<p class="muted">Loading…</p>
{:else if !events.length}
	<Empty art="none" title="No events" hint="Make one above." />
{:else}
	<ul class="events">
		{#each events as e (e.slug)}
			<li
				class="event card"
				id="event-{e.slug}"
				class:off={e.on === false}
				style:--event-accent={e.accent.accent}
			>
				<div class="banner">
					{#if e.title.backdrop_path}
						<img src={img(e.title.backdrop_path, 'w780')} alt="" loading="lazy" />
					{/if}
					<div class="shade" aria-hidden="true"></div>
					<div class="over">
						<a class="name" href="/events/{e.slug}">
							{#if e.title.logo_path}
								<img class="logo" src={img(e.title.logo_path, 'w300')} alt={e.title.name} />
							{:else}
								<strong>{e.title.name}</strong>
							{/if}
						</a>
						<label class="switch">
							<span>{e.on === false ? 'Off for everyone' : 'On for everyone'}</span>
							<input
								type="checkbox"
								class="toggle-switch"
								checked={e.on !== false}
								aria-label="{e.title.name} for everyone"
								onchange={() => toggle(e)}
							/>
						</label>
					</div>
				</div>
				<div class="body">
					<p class="when">
						<Icon name="clock" size={15} />
						<span>
							Opens {eventDay(e.day)}{e.pinned
								? `, pinned to ${new Date(e.zero).toLocaleString('en-GB', { dateStyle: 'medium', timeStyle: 'short' })}`
								: ', at midnight where each person is'}
						</span>
					</p>
					{#if e.badge}
						<p class="badge">
							<img src={e.badge.picture} alt="" />
							<span class="picked-words">
								<strong>{e.badge.name}</strong>
								{#if e.badge.about}<span>{e.badge.about}</span>{/if}
							</span>
						</p>
					{/if}
					<div class="tools">
						{#if pinning === e.slug}
							<input
								class="input"
								type="datetime-local"
								aria-label="Moment it opens"
								bind:value={pins[e.slug]}
							/>
							<button class="btn primary" onclick={() => pin(e)} disabled={!pins[e.slug]}>
								Pin
							</button>
							<button class="btn ghost" onclick={() => (pinning = null)}>Cancel</button>
						{:else}
							<button class="btn ghost" onclick={() => (pinning = e.slug)}>
								<Icon name="calendar" size={15} />
								{e.pinned ? 'Change moment' : 'Pin a moment'}
							</button>
							{#if e.pinned}
								<button class="btn ghost" onclick={() => pin(e, true)}>Unpin</button>
							{/if}
							<button class="btn ghost" onclick={() => remove(e)}>
								<Icon name="trash" size={15} />
								Remove
							</button>
						{/if}
					</div>
				</div>
			</li>
		{/each}
	</ul>
{/if}

<style>
	.make {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 12px;
		padding: 16px;
		margin-bottom: 18px;
	}

	.make h3 {
		margin: 0;
		font-size: 1rem;
	}

	.make > .input {
		width: 100%;
	}

	.hint {
		margin: 0;
		font-size: 0.86rem;
		color: var(--text-dim);
	}

	.found {
		list-style: none;
		margin: 0;
		padding: 0;
		width: 100%;
		display: grid;
		gap: 2px;
	}

	.hit {
		display: flex;
		align-items: center;
		gap: 12px;
		width: 100%;
		padding: 6px 8px;
		border: 0;
		border-radius: var(--radius-sm);
		background: none;
		color: inherit;
		text-align: left;
		cursor: pointer;
	}

	.hit:hover,
	.hit:focus-visible {
		background: var(--bg-elev-2);
	}

	.hit img,
	.hit .blank,
	.picked img {
		flex: none;
		width: 34px;
		aspect-ratio: 2 / 3;
		border-radius: 4px;
		object-fit: cover;
		background: var(--bg-elev-2);
	}

	.picked {
		display: flex;
		align-items: center;
		gap: 12px;
		width: 100%;
	}

	.picked-words {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
		flex: 1;
	}

	.picked-words span {
		font-size: 0.82rem;
		color: var(--text-dim);
	}

	.fields {
		display: flex;
		flex-wrap: wrap;
		gap: 12px;
		width: 100%;
	}

	.fields label {
		display: flex;
		flex-direction: column;
		gap: 4px;
		flex: 1 1 160px;
		font-size: 0.82rem;
		font-weight: 600;
	}

	.fields em {
		font-style: normal;
		font-weight: 400;
		color: var(--text-faint);
	}

	.fields .input {
		color-scheme: dark;
	}

	:global(:root[data-tone='light']) .fields .input {
		color-scheme: light;
	}

	.badge {
		display: flex;
		align-items: center;
		gap: 12px;
		margin: 0;
	}

	.badge img {
		flex: none;
		width: 48px;
		height: 48px;
	}

	.events {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 14px;
	}

	.event {
		padding: 0;
		overflow: hidden;
		transition: opacity var(--fast) var(--ease);
	}

	.event.off .banner img {
		filter: grayscale(1) brightness(0.7);
	}

	/* The film's own picture, with its logo and the switch over it. */
	.banner {
		position: relative;
		aspect-ratio: 16 / 6;
		min-height: 120px;
		background: var(--bg-elev-2);
	}

	.banner > img {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: center 25%;
		transition: filter 300ms var(--ease);
	}

	.shade {
		position: absolute;
		inset: 0;
		background: linear-gradient(to top, rgb(0 0 0 / 0.72), rgb(0 0 0 / 0.1) 70%);
	}

	.over {
		position: absolute;
		inset: auto 0 0;
		display: flex;
		align-items: flex-end;
		justify-content: space-between;
		gap: 12px;
		padding: 14px 16px;
		color: #fff;
	}

	.name {
		min-width: 0;
		color: inherit;
		text-decoration: none;
	}

	.logo {
		display: block;
		max-width: min(220px, 100%);
		max-height: 56px;
		object-fit: contain;
		object-position: left bottom;
		filter: drop-shadow(0 2px 10px rgb(0 0 0 / 0.6));
	}

	.name strong {
		font-size: 1.15rem;
	}

	.switch {
		display: flex;
		align-items: center;
		gap: 10px;
		flex: none;
		font-size: 0.82rem;
		font-weight: 600;
		text-shadow: 0 1px 6px rgb(0 0 0 / 0.6);
		cursor: pointer;
	}

	.body {
		display: flex;
		flex-direction: column;
		gap: 12px;
		padding: 14px 16px 16px;
	}

	.when {
		display: flex;
		align-items: center;
		gap: 8px;
		margin: 0;
		font-size: 0.86rem;
		color: var(--text-dim);
	}

	.when :global(svg) {
		flex: none;
		color: var(--event-accent, var(--accent));
	}

	.tools {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
	}

	.tools .btn {
		min-height: 36px;
		font-size: 0.85rem;
	}

	.tools .input {
		min-height: 36px;
		width: auto;
		color-scheme: dark;
	}

	:global(:root[data-tone='light']) .tools .input {
		color-scheme: light;
	}
</style>
