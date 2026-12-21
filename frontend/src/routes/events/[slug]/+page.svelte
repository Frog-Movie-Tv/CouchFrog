<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { addAs, seenIt } from '#lib/add';
	import { api, img } from '#lib/api';
	import Avatar from '#lib/components/Avatar.svelte';
	import Countdown from '#lib/components/Countdown.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { eventDay, isOut, label } from '#lib/events';
	import { failure, type Failure } from '#lib/failure';
	import { showFrom, type MenuEntry } from '#lib/menu.svelte';
	import { personName } from '#lib/people.svelte';
	import { titleHref } from '#lib/titles';
	import { toasts } from '#lib/toast.svelte';
	import type { EventPage, OrderEntry, TitleDetail } from '#lib/types';
	import { statusLabel } from '#lib/types';
	import { entryHref, FORM_LABEL, partLine } from '#lib/watch-order';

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
	async function loadDetail() {
		if (!e) return;
		try {
			detail = await api.title(e.title.id);
		} catch {
			// The event stands without it.
		}
	}

	$effect(() => {
		if (!e || detail?.item.id === e.title.id) return;
		void loadDetail();
	});

	/** After something here changed the library: the event and its title again. */
	async function reload() {
		await Promise.all([load(), loadDetail()]);
	}

	let now = $state(Date.now());
	$effect(() => {
		const every = setInterval(() => (now = Date.now()), 15_000);
		return () => clearInterval(every);
	});
	const out = $derived(!!e && isOut(e, now));
	const past = $derived(e?.phase === 'past');
	const film = $derived(e?.title.kind === 'movie');
	/** Seen already, by the title's own record. */
	const watched = $derived(!!e && film && e.title.entry?.status === 'completed');

	let busy = $state(false);

	async function watchlist() {
		if (!e) return;
		busy = true;
		try {
			await addAs({ id: e.title.id, name: e.title.name, kind: e.title.kind }, 'planned', reload);
		} finally {
			busy = false;
		}
	}

	async function seen() {
		if (!e) return;
		busy = true;
		try {
			await seenIt(
				{ id: e.title.id, name: e.title.name, kind: e.title.kind },
				!!e.title.entry,
				reload
			);
		} finally {
			busy = false;
		}
	}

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
				items: () => {
					const items: MenuEntry[] = [
						{
							label: here.title.kind === 'movie' ? 'Open the film' : 'Open the show',
							icon: here.title.kind === 'movie' ? 'film' : 'tv',
							run: () => void goto(`/t/${here.title.id}`)
						}
					];
					if (here.phase !== 'past') {
						items.push(
							here.hidden
								? { label: 'Show on Home', icon: 'eye', run: () => void unhide() }
								: { label: 'Hide from Home', icon: 'eye-off', run: () => void hide() }
						);
					}
					return items;
				}
			},
			ev
		);
	}

	const backdrop = $derived(e?.title.backdrop_path ?? null);
	const accent = $derived(e?.accent.accent ?? 'var(--accent)');
	const trailer = $derived(detail?.trailers.find((t) => t.site === 'YouTube') ?? null);

	/** Who made it, what it is and where it sits in its series. */
	const facts = $derived.by(() => {
		if (!e) return [];
		const directors = (detail?.crew ?? []).filter((c) => c.job === 'Director').map((c) => c.name);
		const franchise = detail?.watch_order?.franchise;
		const part = franchise ? partLine(franchise) : null;
		return [
			directors.slice(0, 2).join(', '),
			e.title.genres[0] ?? '',
			part ? part.toLowerCase() : ''
		].filter(Boolean);
	});

	/** How many of the people here keep it, and how many of those plan to. */
	const keeping = $derived((e?.people ?? []).filter((p) => p.status));
	const planning = $derived(keeping.filter((p) => p.status === 'planned'));
	const libraryLine = $derived.by(() => {
		if (!keeping.length) return 'Nobody here keeps it yet';
		const parts = [`${keeping.length} here ${keeping.length === 1 ? 'keeps' : 'keep'} it`];
		if (planning.length) {
			parts.push(
				`${planning.length} on ${planning.length === 1 ? 'a watchlist' : 'their watchlist'}`
			);
		}
		return parts.join(' · ');
	});

	/** The parts to see first: what stands before this one on its main line,
	 *  or, in a universe, what its story follows. The last four. */
	const before = $derived.by((): OrderEntry[] => {
		const f = detail?.watch_order?.franchise;
		if (!f) return [];
		let list: number[];
		if (f.shape === 'universe') {
			list = f.thread?.watch_first ?? [];
		} else {
			const line = f.release.filter((i) => f.entries[i].role === 'main');
			const here = line.findIndex((i) => f.entries[i].current);
			list = here > 0 ? line.slice(0, here) : [];
		}
		return list
			.map((i) => f.entries[i])
			.filter((x) => x && !x.this_title && !x.current)
			.slice(-4);
	});

	let marking = $state<string | null>(null);

	/** "Seen it" on an earlier film: the title page's own action, with its Undo. */
	async function seenBefore(x: OrderEntry) {
		marking = x.name;
		try {
			if (x.id) {
				await seenIt({ id: x.id, name: x.name, kind: 'movie' }, !!x.in_library, loadDetail);
			} else {
				await addAs({ kind: 'movie', tmdb_id: x.tmdb_id, name: x.name }, 'completed', loadDetail);
			}
		} finally {
			marking = null;
		}
	}
</script>

<svelte:head>
	<title>{pageTitle(e ? e.title.name : 'Event')}</title>
</svelte:head>

{#if failed}
	<div class="page">
		<PhoneHead title="Event" back="/events" />
		<LoadFailed {failed} onretry={load} />
	</div>
{:else if !e}
	<div class="page">
		<PhoneHead title="Event" back="/events" />
		<Spinner label="Loading event" />
	</div>
{:else}
	<div class="event" style:--event-accent={accent}>
		<div class="backdrop">
			{#if backdrop}
				<img
					src={img(backdrop, 'w1280')}
					srcset="{img(backdrop, 'w780')} 780w, {img(backdrop, 'w1280')} 1280w"
					sizes="100vw"
					alt=""
				/>
			{/if}
		</div>
		<div class="veil"></div>

		<header class="page head">
			<!-- On the picture a phone shows only the way back: the name is the
			     page's own heading, just under it. -->
			<PhoneHead back="/events" />
			<div class="head-body">
				<span class="label" class:out={out && !past}>
					{past ? `Opened ${eventDay(e.day)}` : label(e, out)}
				</span>
				<a class="name-link" href={titleHref(e.title)}>
					<h1>{e.title.name}</h1>
				</a>
				{#if facts.length}
					<p class="facts">{facts.join(' · ')}</p>
				{/if}
				{#if !out}
					<Countdown zero={e.zero} onzero={() => (now = Date.now())} />
				{/if}
				<div class="actions">
					{#if out && film && !watched}
						<button class="btn large primary" disabled={busy} onclick={seen}>
							<Icon name="check" size={20} />
							I've seen it
						</button>
						<a class="btn large glass" href={titleHref(e.title)}>View film</a>
					{:else if !e.title.entry}
						<button class="btn large primary" disabled={busy} onclick={watchlist}>
							<Icon name="plus" size={20} />
							<span class="wide">Add to watchlist</span>
							<span class="narrow">Watchlist</span>
						</button>
						<a class="btn large glass" href={titleHref(e.title)}>
							{film ? 'View film' : 'View show'}
						</a>
					{:else}
						<a class="btn large primary" href={titleHref(e.title)}>
							{film ? 'View film' : 'View show'}
						</a>
					{/if}
					<button
						class="btn large glass more"
						aria-label="More"
						aria-haspopup="menu"
						onclick={more}
					>
						<Icon name="more" size={20} />
					</button>
				</div>
				{#if e.hidden && !past}
					<p class="off">Hidden from Home, with its reminders.</p>
				{/if}
				{#if e.on === false}
					<p class="off">Switched off for everyone. Only administrators see it.</p>
				{/if}
			</div>

			{#if e.badges.length}
				<ul class="badges">
					{#each e.badges as b (b.key)}
						<li class="card" class:held={b.held}>
							<img src={b.picture} alt="" />
							<span class="words">
								<span class="over">Badge</span>
								<strong>{b.name}</strong>
								{#if b.about}<span class="small">{b.about}</span>{/if}
							</span>
							{#if b.held}<span class="pill yours">Yours</span>{/if}
						</li>
					{/each}
				</ul>
			{/if}
		</header>

		<div class="page body">
			<div class="main">
				{#if detail?.item.overview}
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
				{#if detail?.cast.length}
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
			</div>

			<div class="side">
				{#if e.people.length}
					<section class="people card">
						<h2>In everyone's library</h2>
						<ul class="faces">
							{#each e.people as p (p.who.username)}
								{@const name = p.me ? 'You' : personName(p.who)}
								{@const where = p.status ? statusLabel(p.status, e.title.kind) : 'Not yet'}
								<li>
									<a href="/people/{p.who.username}" title="{name} · {where}">
										<Avatar src={p.who.avatar} name={personName(p.who)} size={36} />
										<span class="sr-only">{name}: {where}</span>
									</a>
								</li>
							{/each}
						</ul>
						<p class="line">{libraryLine}</p>
					</section>
				{/if}

				{#if before.length}
					<section class="before card">
						<h2>Before it</h2>
						<ul>
							{#each before as x (x.name + (x.year ?? ''))}
								{@const href = entryHref(x)}
								<li>
									<svelte:element this={href ? 'a' : 'span'} class="part" {href}>
										<span class="cover">
											{#if x.poster_path}<img
													src={img(x.poster_path, 'w154')}
													alt=""
													loading="lazy"
												/>{/if}
										</span>
										<span class="words">
											<strong>{x.name}</strong>
											<span class="small">
												{FORM_LABEL[x.form]}{x.year ? ` · ${x.year}` : ''}
											</span>
										</span>
									</svelte:element>
									{#if x.watched}
										<span class="seen"><Icon name="check-circle" size={16} /> Seen</span>
									{:else if x.kind === 'movie' && (x.id || x.tmdb_id)}
										<button
											class="btn on"
											disabled={marking === x.name}
											onclick={() => seenBefore(x)}
										>
											<Icon name="check" size={16} />
											Seen it
										</button>
									{/if}
								</li>
							{/each}
						</ul>
					</section>
				{/if}
			</div>
		</div>
	</div>
{/if}

<style>
	.event {
		position: relative;
		isolation: isolate;
	}

	.backdrop,
	.veil {
		position: absolute;
		top: 0;
		left: 0;
		right: 0;
		height: 560px;
	}

	.backdrop {
		z-index: -2;
		background: linear-gradient(
			160deg,
			color-mix(in srgb, var(--event-accent) 60%, var(--bg)),
			var(--bg)
		);
	}

	.backdrop img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: center 20%;
	}

	/* The page's own colour: nearly whole at the words' side, and whole at
	   the foot, where the page takes over. */
	.veil {
		z-index: -1;
		background:
			linear-gradient(to top, var(--bg) 0, transparent 40%),
			linear-gradient(
				to right,
				color-mix(in srgb, var(--bg) 80%, transparent),
				color-mix(in srgb, var(--bg) 5%, transparent) 65%
			);
	}

	.head {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: 40px;
		min-height: 560px;
		padding-top: calc(var(--header-h) + 52px);
		padding-bottom: 40px;
		--tile-w: 104px;
		--tile-h: 80px;
		--tile-n: 2rem;
	}

	.head-body {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 14px;
		min-width: 0;
		max-width: 760px;
	}

	.label {
		display: inline-flex;
		align-items: center;
		max-width: 100%;
		padding: 5px 9px;
		border-radius: 9px;
		background: color-mix(in srgb, var(--accent) 26%, transparent);
		color: var(--text);
		font-size: 0.6875rem;
		font-weight: 600;
		line-height: 1.2;
		letter-spacing: 0.07em;
		text-transform: uppercase;
	}

	.label.out {
		background: color-mix(in srgb, var(--status-completed) 26%, transparent);
	}

	.name-link {
		color: inherit;
		text-decoration: none;
		max-width: 100%;
	}

	h1 {
		font-size: 3.75rem;
		line-height: 1.2;
	}

	.facts {
		font-size: 0.9375rem;
		line-height: 1.2;
		color: var(--text-dim);
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
	}

	.actions .btn {
		min-height: 50px;
		padding: 0 22px;
	}

	/* A second button on the picture: dark glass, light words in any theme. */
	.btn.glass {
		background: var(--on-picture);
		border-color: var(--on-picture-line);
		color: #fff;
	}

	.actions .more {
		width: 50px;
		padding: 0;
	}

	.narrow {
		display: none;
	}

	.off {
		font-size: 0.8125rem;
		color: var(--text-dim);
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
		font-size: 0.75rem;
		line-height: 1.25;
		color: var(--text-faint);
	}

	/* The badge it gives, beside the words on a computer. */
	.badges {
		flex: none;
		display: flex;
		flex-direction: column;
		gap: 12px;
		width: 380px;
		margin-top: 10px;
	}

	.badges li {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 16px;
		min-width: 0;
		background: var(--on-picture);
		border-color: var(--line-strong);
	}

	.badges img {
		flex: none;
		width: 72px;
		height: 72px;
		border: 3px solid var(--warn);
		border-radius: 50%;
	}

	.badges li:not(.held) img {
		filter: grayscale(1);
		opacity: 0.6;
	}

	.badges li {
		color: #fff;
	}

	.badges .small {
		color: rgb(255 255 255 / 0.62);
	}

	.over {
		font-size: 0.6875rem;
		font-weight: 600;
		letter-spacing: 0.07em;
		text-transform: uppercase;
		color: rgb(255 255 255 / 0.62);
	}

	.badges strong {
		font-size: 0.9375rem;
		font-weight: 600;
	}

	.yours {
		color: var(--warn);
		border-color: color-mix(in srgb, var(--warn) 45%, transparent);
	}

	.body {
		display: grid;
		grid-template-columns: minmax(0, 620px) minmax(0, 600px);
		justify-content: space-between;
		gap: 32px 40px;
		padding-top: 0;
	}

	.main,
	.side {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	.main {
		gap: 28px;
	}

	.side {
		gap: 14px;
	}

	.main h2 {
		margin-bottom: 12px;
		font-size: 1.25rem;
	}

	.about p {
		margin-bottom: 14px;
		font-size: 0.9375rem;
		line-height: 1.5;
		color: var(--text-dim);
	}

	.cast ul {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(104px, 1fr));
		gap: 18px 14px;
	}

	.cast a {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 4px;
		min-width: 0;
		color: inherit;
		text-align: center;
		text-decoration: none;
	}

	.cast strong {
		font-size: 0.75rem;
		font-weight: 600;
		line-height: 1.25;
	}

	.cast .small {
		font-size: 0.6875rem;
	}

	.face {
		display: block;
		width: 64px;
		height: 64px;
		margin-bottom: 4px;
		border-radius: 50%;
		overflow: hidden;
		background: var(--bg-elev-2);
	}

	.face img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.side .card {
		display: flex;
		flex-direction: column;
		gap: 12px;
		padding: 16px;
	}

	.side h2 {
		font-size: 1rem;
	}

	/* Faces overlap by a quarter, each ringed in the page's colour. */
	.faces {
		display: flex;
		flex-wrap: wrap;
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

	.line {
		font-size: 0.875rem;
		line-height: 1.25;
		color: var(--text-dim);
	}

	.before ul {
		display: flex;
		flex-direction: column;
	}

	.before li {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 72px;
		min-width: 0;
	}

	.part {
		flex: 1;
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
		color: inherit;
		text-decoration: none;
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
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.part strong {
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 1.25;
	}

	.seen {
		flex: none;
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-size: 0.8125rem;
		font-weight: 600;
		color: var(--status-completed);
	}

	.before .btn {
		flex: none;
	}

	@media (max-width: 1100px) {
		.head {
			flex-direction: column;
			justify-content: flex-start;
			gap: 20px;
		}

		.badges {
			margin-top: 0;
			max-width: 100%;
		}

		.body {
			grid-template-columns: minmax(0, 1fr);
		}
	}

	@media (max-width: 760px) {
		.backdrop,
		.veil {
			height: 380px;
		}

		/* The words run the picture's whole width here, so the shade comes up
		   from the foot instead of in from the side. */
		.veil {
			background: linear-gradient(
				to top,
				var(--bg) 6%,
				color-mix(in srgb, var(--bg) 62%, transparent) 55%,
				color-mix(in srgb, var(--bg) 25%, transparent)
			);
		}

		.head {
			gap: 10px;
			min-height: 0;
			padding-top: 16px;
			padding-bottom: 22px;
			--tile-h: 62px;
			--tile-n: 1.625rem;
		}

		/* The back button's own row, then the words 10px under it. */
		.head :global(.phone-head) {
			margin-bottom: 0;
		}

		.head-body {
			gap: 10px;
			width: 100%;
		}

		h1 {
			font-size: 1.875rem;
		}

		.facts {
			font-size: 0.8125rem;
		}

		.head :global(.countdown) {
			width: 100%;
		}

		.actions {
			flex-wrap: nowrap;
			width: 100%;
		}

		.actions .btn {
			min-height: 48px;
			padding: 0 16px;
		}

		.actions .btn.primary {
			flex: 1 1 auto;
		}

		.actions .more {
			width: 48px;
		}

		.wide {
			display: none;
		}

		.narrow {
			display: inline;
		}

		.badges {
			width: 100%;
		}

		.main {
			gap: 22px;
		}

		.main h2 {
			margin-bottom: 8px;
			font-size: 1.125rem;
		}

		.about p {
			font-size: 0.875rem;
		}

		.cast ul {
			grid-template-columns: repeat(3, minmax(0, 1fr));
		}
	}
</style>
