<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, img } from '#lib/api';
	import Avatar from '#lib/components/Avatar.svelte';
	import Countdown from '#lib/components/Countdown.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { eventDay, isOut, label } from '#lib/events';
	import { failure, type Failure } from '#lib/failure';
	import { showFrom } from '#lib/menu.svelte';
	import { personName } from '#lib/people.svelte';
	import { titleHref } from '#lib/titles';
	import { toasts } from '#lib/toast.svelte';
	import type { EventPage, TitleDetail } from '#lib/types';
	import { STATUS_ICON, statusLabel } from '#lib/types';

	const slug = $derived(page.params.slug ?? '');

	let e = $state<EventPage | null>(null);
	let failed = $state<Failure | null>(null);
	let detail = $state<TitleDetail | null>(null);

	async function load() {
		failed = null;
		try {
			e = await api.event(slug);
		} catch (err) {
			failed = failure(err, { title: 'Could not load this event', hint: 'Try again in a minute.' });
		}
	}

	$effect(() => {
		if (slug) void load();
	});

	// The page is about the title itself: what it is and who is in it.
	$effect(() => {
		if (!e || detail?.item.id === e.title.id) return;
		void api
			.title(e.title.id)
			.then((d) => (detail = d))
			.catch(() => undefined);
	});

	let now = $state(Date.now());
	$effect(() => {
		const every = setInterval(() => (now = Date.now()), 15_000);
		return () => clearInterval(every);
	});
	const out = $derived(!!e && isOut(e, now));
	const past = $derived(e?.phase === 'past');

	async function hide() {
		if (!e) return;
		const s = e.slug;
		try {
			await api.hideEvent(s);
			e.hidden = true;
			toasts.undoable('Hidden from Home. It stays on Events, without reminders.', async () => {
				await api.showEvent(s);
				await load();
			});
		} catch (err) {
			toasts.error(err);
		}
	}

	async function unhide() {
		if (!e) return;
		try {
			await api.showEvent(e.slug);
			e.hidden = false;
		} catch (err) {
			toasts.error(err);
		}
	}

	function more(ev: MouseEvent) {
		if (!e) return;
		const here = e;
		showFrom(
			ev.currentTarget as HTMLElement,
			{
				title: here.title.name,
				items: () => [
					{
						label: here.title.kind === 'movie' ? 'Open the film' : 'Open the show',
						icon: here.title.kind === 'movie' ? 'film' : 'tv',
						run: () => void goto(`/t/${here.title.id}`)
					}
				]
			},
			ev
		);
	}

	const backdrop = $derived(e?.title.backdrop_path ?? null);
	const accent = $derived(e?.accent.accent ?? 'var(--accent)');
	const trailer = $derived(detail?.trailers.find((t) => t.site === 'YouTube') ?? null);
</script>

<svelte:head>
	<title>{pageTitle(e ? e.title.name : 'Event')}</title>
</svelte:head>

{#if failed}
	<div class="page"><LoadFailed {failed} onretry={load} /></div>
{:else if !e}
	<div class="page"><Spinner label="Loading event" /></div>
{:else}
	<div class="event" style:--event-accent={accent}>
		<header class="head">
			<div class="backdrop">
				{#if backdrop}
					<img src={img(backdrop, 'w1280')} alt="" />
				{/if}
			</div>
			<div class="veil"></div>
			<div class="head-body">
				<span class="label">
					{past ? `Opened ${eventDay(e.day)}` : label(e, out)}
				</span>
				<a class="name-link" href={titleHref(e.title)}>
					{#if e.title.logo_path}
						<img class="logo" src={img(e.title.logo_path, 'w500')} alt={e.title.name} />
					{:else}
						<h1>{e.title.name}</h1>
					{/if}
				</a>
				{#if !out}
					<Countdown zero={e.zero} compact onzero={() => (now = Date.now())} />
				{/if}
				<div class="actions">
					<a class="btn primary" href={titleHref(e.title)}>
						{e.title.kind === 'movie' ? 'View film' : 'View show'}
					</a>
					{#if !past}
						{#if e.hidden}
							<button class="btn on-picture" onclick={unhide}>
								<Icon name="eye" size={16} />
								Show on Home
							</button>
						{:else}
							<button class="btn on-picture" onclick={hide}>
								<Icon name="eye-off" size={16} />
								Hide from Home
							</button>
						{/if}
					{/if}
					<button class="btn on-picture more" aria-label="More" aria-haspopup="menu" onclick={more}>
						<Icon name="more" size={18} />
					</button>
				</div>
				{#if e.on === false}
					<p class="off">Switched off for everyone. Only administrators see it.</p>
				{/if}
			</div>
		</header>

		<div class="page body">
			{#if detail}
				{#if detail.item.overview}
					<section class="about">
						<h2>About</h2>
						<p>{detail.item.overview}</p>
						{#if trailer}
							<a
								class="btn"
								href="https://www.youtube.com/watch?v={trailer.key}"
								target="_blank"
								rel="noopener noreferrer"
							>
								<Icon name="play" size={14} filled /> Trailer
							</a>
						{/if}
					</section>
				{/if}
				{#if detail.cast.length}
					<section class="cast">
						<h2>Cast and crew</h2>
						<ul>
							{#each detail.cast.slice(0, 12) as c (c.id)}
								<li>
									<a href="/person/{c.id}">
										<span class="face">
											{#if c.profile_path}<img
													src={img(c.profile_path, 'w185')}
													alt=""
													loading="lazy"
												/>{/if}
										</span>
										<strong>{c.name}</strong>
										{#if c.character}<span class="small">{c.character}</span>{/if}
									</a>
								</li>
							{/each}
						</ul>
					</section>
				{/if}
			{/if}

			{#if e.people.length}
				<section class="people">
					<h2>In everyone's library</h2>
					<ul>
						{#each e.people as p (p.who.username)}
							<li>
								<Avatar src={p.who.avatar} name={personName(p.who)} size={34} />
								<span class="who">{p.me ? 'You' : personName(p.who)}</span>
								{#if p.status}
									<span class="status-tag" data-status={p.status}
										><Icon name={STATUS_ICON[p.status]} size={12} />{statusLabel(
											p.status,
											e.title.kind
										)}</span
									>
								{:else}
									<span class="small">Not yet</span>
								{/if}
							</li>
						{/each}
					</ul>
				</section>
			{/if}

			{#if e.badges.length}
				<section class="badges">
					<h2>Badges</h2>
					<ul>
						{#each e.badges as b (b.key)}
							<li class:held={b.held}>
								<img src={b.picture} alt="" />
								<span class="words">
									<strong>{b.name}</strong>
									{#if b.about}<span class="small">{b.about}</span>{/if}
								</span>
								{#if b.held}<span class="pill ready-chip">Yours</span>{/if}
							</li>
						{/each}
					</ul>
				</section>
			{/if}
		</div>
	</div>
{/if}

<style>
	.head {
		position: relative;
		isolation: isolate;
		min-height: 62vh;
		display: flex;
		align-items: flex-end;
		padding: calc(var(--header-h) + 40px) var(--page-pad) 40px;
		overflow: hidden;
	}

	.backdrop {
		position: absolute;
		inset: 0;
		z-index: -2;
		mask-image: linear-gradient(to top, transparent 0, #000 40%);
	}

	.backdrop img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: center 20%;
	}

	.veil {
		position: absolute;
		inset: 0;
		z-index: -1;
		background:
			linear-gradient(to right, color-mix(in srgb, var(--bg) 86%, transparent), transparent 70%),
			linear-gradient(to top, var(--bg) 0, transparent 60%);
	}

	.head-body {
		width: 100%;
		max-width: 1440px;
		margin: 0 auto;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 14px;
		min-width: 0;
	}

	.label {
		display: inline-flex;
		align-items: center;
		width: fit-content;
		padding: 3px 11px;
		border-radius: var(--radius-pill);
		border: 1px solid var(--line-strong);
		background: color-mix(in srgb, var(--bg) 45%, transparent);
		backdrop-filter: var(--frost);
		color: var(--text);
		font-size: 0.8rem;
		font-weight: 650;
		letter-spacing: 0;
		text-transform: none;
		text-shadow: none;
	}

	.name-link {
		color: inherit;
		text-decoration: none;
		max-width: 100%;
	}

	.logo {
		display: block;
		max-width: min(520px, 82vw);
		max-height: 160px;
		object-fit: contain;
		object-position: left bottom;
		filter: drop-shadow(0 4px 18px rgba(0, 0, 0, 0.65));
	}

	h1 {
		font-size: clamp(2.4rem, 6vw, 4.6rem);
		letter-spacing: -0.045em;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
	}

	.actions .btn.primary {
		min-height: 46px;
		padding: 0 24px;
	}

	.actions .btn.on-picture {
		min-height: 46px;
		background: color-mix(in srgb, var(--bg) 46%, transparent);
		backdrop-filter: var(--frost);
		border-color: color-mix(in srgb, var(--accent) 35%, var(--line-strong));
		color: var(--text);
	}

	.actions .more {
		width: 46px;
		padding: 0;
		justify-content: center;
	}

	.off {
		font-size: 0.86rem;
		color: var(--text-dim);
	}

	.body {
		padding-top: 8px;
	}

	ul {
		list-style: none;
		padding: 0;
		margin: 0;
	}

	.words {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 3px;
	}

	.small {
		font-size: 0.8rem;
		color: var(--text-dim);
	}

	section.about,
	section.cast,
	section.people,
	section.badges {
		margin: 32px 0;
	}

	section h2 {
		margin-bottom: 12px;
	}

	.about p {
		max-width: 64ch;
		line-height: 1.55;
		margin-bottom: 14px;
	}

	.cast ul {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
		gap: 14px;
	}

	.cast a {
		display: flex;
		flex-direction: column;
		gap: 4px;
		color: inherit;
		text-decoration: none;
		min-width: 0;
	}

	.face {
		display: block;
		aspect-ratio: 1;
		border-radius: 50%;
		overflow: hidden;
		background: var(--bg-elev-2);
	}

	.face img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.people ul {
		display: flex;
		flex-direction: column;
		gap: 10px;
	}

	.people li {
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
	}

	.who {
		flex: 1;
		min-width: 0;
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.ready-chip {
		color: var(--accent);
		border-color: color-mix(in srgb, var(--accent) 40%, transparent);
	}

	.badges ul {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
		gap: 12px;
	}

	.badges li {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 12px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
		min-width: 0;
	}

	.badges li:not(.held) img {
		filter: grayscale(1);
		opacity: 0.5;
	}

	.badges img {
		flex: none;
		width: 56px;
		height: 56px;
	}

	@media (max-width: 640px) {
		.head {
			min-height: 54vh;
			padding-top: calc(var(--header-h) + 20px);
		}

		.logo {
			max-height: 110px;
		}
	}
</style>
