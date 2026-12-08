<script lang="ts">
	import { NAME } from '#lib/brand';
	import { api, img } from '#lib/api';
	import { eventDay } from '#lib/events';
	import { toasts } from '#lib/toast.svelte';
	import type { EventSummary } from '#lib/types';
	import Empty from './Empty.svelte';
	import Icon from './Icon.svelte';
	import Premiere from './Premiere.svelte';

	/*
	 * Administration → Events: what packs bring, and the three things an
	 * administrator may do with one. Switch it off for everyone, pin the
	 * moment it opens, and watch its premiere without marking anything seen.
	 * Anything new comes as a pack, made with the /event skill.
	 */

	let events = $state<EventSummary[]>([]);
	let loading = $state(true);
	let previewing = $state<EventSummary | null>(null);
	/** The moment being typed for each pack, as the date field holds it. */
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
</script>

{#if loading}
	<p class="muted">Loading…</p>
{:else if !events.length}
	<Empty art="none" title="No events" hint="Events come with {NAME}'s releases." />
{:else}
	<ul class="events">
		{#each events as e (e.slug)}
			<li class="event card" class:off={e.on === false} style:--event-accent={e.accent.accent}>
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
							<button class="btn ghost" onclick={() => (previewing = e)}>
								<Icon name="play" size={14} filled />
								Preview premiere
							</button>
						{/if}
					</div>
				</div>
			</li>
		{/each}
	</ul>
{/if}

{#if previewing}
	<Premiere event={previewing} preview ondone={() => (previewing = null)} />
{/if}

<style>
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
