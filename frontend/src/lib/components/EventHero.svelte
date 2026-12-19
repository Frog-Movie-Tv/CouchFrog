<script lang="ts">
	import { goto } from '$app/navigation';
	import { addAs, seenIt } from '#lib/add';
	import { api, img } from '#lib/api';
	import { isOut, label, opening, shouldCelebrate, turn, TURN_MS } from '#lib/events';
	import { year, runtime } from '#lib/format';
	import { showFrom } from '#lib/menu.svelte';
	import { titleHref } from '#lib/titles';
	import { toasts } from '#lib/toast.svelte';
	import type { EventSummary } from '#lib/types';
	import Confetti from './Confetti.svelte';
	import Countdown from './Countdown.svelte';
	import Icon from './Icon.svelte';

	interface Props {
		events: EventSummary[];
		/** Hidden from here: Home drops it at once. */
		onhide: (slug: string) => void;
		/** Something changed that Home should read again. */
		onchanged: () => void;
	}

	let { events, onhide, onchanged }: Props = $props();

	// With more than one on, the hero turns through them by itself, the most
	// anticipated first (the server's order), and the arrows, a swipe or a
	// dot go straight to one. It holds still while it is pointed at, has the
	// keyboard in it, is out of sight or a menu is open, and under reduced
	// motion turns only when asked.
	let at = $state(0);
	/** 1 when the last turn went on, −1 back: which side the words come from. */
	let way = $state(1);
	const place = $derived(Math.min(at, Math.max(events.length - 1, 0)));
	const e = $derived(events[place]);

	function go(by: number) {
		way = by < 0 ? -1 : 1;
		at = turn(place, by, events.length);
		started = Date.now();
	}
	function goTo(i: number) {
		if (i === place) return;
		way = i < place ? -1 : 1;
		at = i;
		started = Date.now();
	}

	let held = $state(false);
	let focused = $state(false);
	let visible = $state(true);
	let still = $state(false);
	/** When the current event came, for the dot that fills as its time runs. */
	let started = $state(Date.now());
	const turning = $derived(events.length > 1 && !held && !focused && visible && !still);

	$effect(() => {
		const query = matchMedia('(prefers-reduced-motion: reduce)');
		still = query.matches;
		const onChange = () => (still = query.matches);
		query.addEventListener('change', onChange);
		const onVisible = () => (visible = document.visibilityState === 'visible');
		document.addEventListener('visibilitychange', onVisible);
		return () => {
			query.removeEventListener('change', onChange);
			document.removeEventListener('visibilitychange', onVisible);
		};
	});

	$effect(() => {
		if (!turning) return;
		// Read so a manual step starts the wait again.
		void place;
		started = Date.now();
		const wait = setTimeout(() => go(1), TURN_MS);
		return () => clearTimeout(wait);
	});

	// A swipe across the picture on a touch screen.
	let from: { x: number; y: number } | null = null;
	function down(ev: PointerEvent) {
		if (ev.pointerType !== 'touch' || events.length < 2) return;
		from = { x: ev.clientX, y: ev.clientY };
	}
	function up(ev: PointerEvent) {
		if (!from) return;
		const dx = ev.clientX - from.x;
		const dy = ev.clientY - from.y;
		from = null;
		if (Math.abs(dx) > 48 && Math.abs(dx) > Math.abs(dy) * 1.5) go(dx < 0 ? 1 : -1);
	}
	const t = $derived(e?.title ?? null);

	// Out or not is the browser's clock, so the hero turns at zero without
	// asking the server again.
	let now = $state(Date.now());
	$effect(() => {
		const every = setInterval(() => (now = Date.now()), 15_000);
		return () => clearInterval(every);
	});
	const out = $derived(!!e && isOut(e, now));
	const accent = $derived(e?.accent.accent ?? 'var(--accent)');

	const backdrop = $derived(t?.backdrop_path ?? null);
	const srcset = $derived(
		backdrop
			? `${img(backdrop, 'w780')} 780w, ${img(backdrop, 'w1280')} 1280w, ${img(backdrop, 'original')} 1920w`
			: undefined
	);

	// --- confetti, once per account, at zero or on the first open after ---
	let party = $state<string | null>(null);
	/** Played here already, whatever the server's copy says until it is read again. */
	const played: string[] = [];
	function celebrate(ev: EventSummary) {
		if (party || played.includes(ev.slug)) return;
		if (!shouldCelebrate(ev, Date.now())) return;
		played.push(ev.slug);
		party = ev.slug;
		void api.eventSeen(ev.slug).catch(() => undefined);
	}
	$effect(() => {
		if (e && out) celebrate(e);
	});

	let busy = $state(false);

	async function watchlist() {
		if (!t) return;
		busy = true;
		try {
			await addAs({ id: t.id, name: t.name, kind: t.kind }, 'planned', onchanged);
		} finally {
			busy = false;
		}
	}

	async function seen() {
		if (!t) return;
		busy = true;
		try {
			await seenIt({ id: t.id, name: t.name, kind: t.kind }, !!t.entry, onchanged);
		} finally {
			busy = false;
		}
	}

	async function hide(ev: EventSummary) {
		try {
			await api.hideEvent(ev.slug);
			onhide(ev.slug);
			toasts.undoable('Hidden from Home. It stays on Events, without reminders.', async () => {
				await api.showEvent(ev.slug);
				onchanged();
			});
		} catch (err) {
			toasts.error(err);
		}
	}

	async function hideAll() {
		try {
			await api.hideAllEvents(true);
			onchanged();
			toasts.undoable('Events are hidden. Settings → Home brings them back.', async () => {
				await api.hideAllEvents(false);
				onchanged();
			});
		} catch (err) {
			toasts.error(err);
		}
	}

	function more(ev: MouseEvent) {
		const here = e;
		if (!here) return;
		held = true;
		showFrom(
			ev.currentTarget as HTMLElement,
			{
				title: here.title.name,
				items: () => [
					{ label: 'Event page', icon: 'calendar', run: () => void goto(`/events/${here.slug}`) },
					{ label: 'Hide from Home', icon: 'eye-off', run: () => hide(here) },
					{ label: 'Hide all events', icon: 'eye-off', run: () => void hideAll() }
				]
			},
			ev
		);
	}

	/** Seen already, by the title's own record. */
	const watched = $derived(!!t && t.kind === 'movie' && t.entry?.status === 'completed');
</script>

{#if e && t}
	<section
		class="hero"
		style:--event-accent={accent}
		style:--way={way}
		aria-roledescription={events.length > 1 ? 'carousel' : undefined}
		aria-label={events.length > 1 ? 'Events' : `Countdown to ${t.name}`}
		onpointerenter={(ev) => ev.pointerType === 'mouse' && (held = true)}
		onpointerleave={() => (held = false)}
		onfocusin={() => (focused = true)}
		onfocusout={(ev) => {
			if (!(ev.currentTarget as HTMLElement).contains(ev.relatedTarget as Node)) focused = false;
		}}
		onpointerdown={down}
		onpointerup={up}
		onpointercancel={() => (from = null)}
	>
		{#key e.slug}
			<div class="backdrop">
				{#if backdrop}
					<img src={img(backdrop, 'w1280')} {srcset} sizes="100vw" alt="" fetchpriority="high" />
				{/if}
			</div>
		{/key}
		<div class="veil" aria-hidden="true"></div>

		<div class="stage">
			{#key e.slug}
				<div class="hero-body">
					<!-- Home already says what this is: before zero, only when. -->
					<span class="hero-label" class:out>{out ? label(e, true) : opening(e)}</span>

					<a class="name-link" href={titleHref(t)}>
						{#if t.logo_path}
							<img class="logo" src={img(t.logo_path, 'w500')} alt={t.name} fetchpriority="high" />
						{:else}
							<h1>{t.name}</h1>
						{/if}
					</a>

					{#if !out}
						<Countdown zero={e.zero} onzero={() => (now = Date.now())} />
					{:else}
						<p class="facts">
							{#if year(t.release_date)}<span>{year(t.release_date)}</span>{/if}
							{#if t.kind === 'movie' && t.runtime}<span>{runtime(t.runtime)}</span>{/if}
							{#if t.genres.length}<span>{t.genres.slice(0, 3).join(' · ')}</span>{/if}
						</p>
					{/if}

					<div class="hero-actions">
						{#if out}
							{#if t.kind === 'movie' && !watched}
								<button class="btn primary" disabled={busy} onclick={seen}>
									<Icon name="check" size={16} />
									I've seen it
								</button>
							{:else}
								<a class="btn primary" href={titleHref(t)}>
									<Icon name="play" size={14} filled />
									{t.kind === 'movie' ? 'View film' : 'Watch now'}
								</a>
							{/if}
						{:else if !t.entry}
							<button class="btn primary" disabled={busy} onclick={watchlist}>
								<Icon name="plus" size={16} />
								Add to watchlist
							</button>
						{:else}
							<a class="btn primary" href={titleHref(t)}>
								{t.kind === 'movie' ? 'View film' : 'View show'}
							</a>
						{/if}
						<button
							class="btn on-picture more"
							aria-label="More"
							aria-haspopup="menu"
							onclick={more}
						>
							<Icon name="more" size={18} />
						</button>
					</div>
				</div>
			{/key}
		</div>

		{#if events.length > 1}
			<div class="turns">
				<div class="dots" role="group" aria-label="Events">
					{#each events as ev, i (ev.slug)}
						<button
							class="dot"
							class:on={i === place}
							class:running={i === place && turning}
							style:--turn="{TURN_MS}ms"
							aria-label={ev.name}
							aria-current={i === place}
							onclick={() => goTo(i)}
						>
							{#key started}<span class="fill"></span>{/key}
						</button>
					{/each}
				</div>
				<button class="arrow" aria-label="Previous event" onclick={() => go(-1)}>
					<Icon name="chevron-left" size={18} />
				</button>
				<button class="arrow" aria-label="Next event" onclick={() => go(1)}>
					<Icon name="chevron-right" size={18} />
				</button>
			</div>
		{/if}

		{#if party === e.slug}
			<Confetti {accent} ondone={() => (party = null)} />
		{/if}
	</section>
{/if}

<style>
	.hero {
		position: relative;
		isolation: isolate;
		min-height: 88vh;
		display: flex;
		align-items: flex-end;
		padding: calc(var(--header-h) + 48px) var(--page-pad) 72px;
		overflow: hidden;
	}

	.backdrop {
		position: absolute;
		inset: 0;
		z-index: -2;
		overflow: hidden;
		mask-image: linear-gradient(to top, transparent 0, #000 34%);
		animation: picture-in 900ms cubic-bezier(0.4, 0, 0.2, 1) backwards;
	}

	.backdrop img {
		display: block;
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
			linear-gradient(to right, color-mix(in srgb, var(--bg) 86%, transparent), transparent 66%),
			linear-gradient(
				to top,
				color-mix(in srgb, var(--bg) 72%, transparent) 0,
				color-mix(in srgb, var(--bg) 40%, transparent) 34%,
				transparent 58%
			);
		mask-image: linear-gradient(to top, transparent 0, #000 28%);
	}

	.stage {
		display: grid;
		max-width: 1440px;
		margin: 0 auto;
		width: 100%;
	}

	.hero-body {
		grid-area: 1 / 1;
		align-self: end;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 16px;
		min-width: 0;
	}

	.hero-body > :global(*) {
		animation: words-in 620ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
	}
	.hero-body > :global(:nth-child(2)) {
		animation-delay: 60ms;
	}
	.hero-body > :global(:nth-child(3)) {
		animation-delay: 120ms;
	}
	.hero-body > :global(:nth-child(n + 4)) {
		animation-delay: 180ms;
	}

	/* Home's hero label, with the event's colour as a single dot. */
	/* Where it stands, as the title page says it: a quiet label on the
	   picture ("In cinemas", or when it opens). */
	.hero-label {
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
		max-width: min(620px, 82vw);
		max-height: 200px;
		object-fit: contain;
		object-position: left bottom;
		filter: drop-shadow(0 4px 18px rgba(0, 0, 0, 0.65));
	}

	:global(:root[data-tone='light']) .logo {
		filter: drop-shadow(0 0 1px rgb(0 0 0 / 0.6)) drop-shadow(0 1px 3px rgb(0 0 0 / 0.45))
			drop-shadow(0 6px 22px rgb(0 0 0 / 0.55));
	}

	.hero h1 {
		font-size: clamp(3rem, 7vw, 5.6rem);
		letter-spacing: -0.045em;
	}

	.facts {
		display: flex;
		flex-wrap: wrap;
		gap: 14px;
		font-size: 0.9rem;
		color: var(--text);
	}

	.hero-actions {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
		margin-top: 4px;
	}

	.hero-actions .btn.primary {
		min-height: 50px;
		padding: 0 28px;
		font-size: 1rem;
		box-shadow: 0 10px 30px -12px rgba(0, 0, 0, 0.6);
	}

	.hero-actions .btn.on-picture {
		min-height: 50px;
		padding: 0 22px;
		background: color-mix(in srgb, var(--bg) 46%, transparent);
		backdrop-filter: var(--frost);
		border-color: color-mix(in srgb, var(--accent) 35%, var(--line-strong));
		color: var(--text);
		font-size: 1rem;
	}

	.hero-actions .more {
		padding: 0;
		width: 50px;
		justify-content: center;
	}

	/* The turn through Home's events: a dot each, the one shown filling as
	   its time runs, and an arrow either way. */
	.turns {
		position: absolute;
		z-index: 2;
		bottom: 24px;
		right: max(var(--page-pad), calc((100% - 1440px) / 2 + var(--page-pad)));
		display: flex;
		align-items: center;
		gap: 8px;
	}

	.dots {
		display: flex;
		align-items: center;
		gap: 2px;
		margin-right: 6px;
	}

	.dot {
		display: grid;
		place-items: center;
		width: 22px;
		height: 32px;
		padding: 0;
		border: 0;
		background: none;
		cursor: pointer;
		transition: width 300ms var(--ease);
	}

	.dot::before,
	.dot .fill {
		grid-area: 1 / 1;
		height: 6px;
		border-radius: 3px;
	}

	.dot::before {
		content: '';
		width: 100%;
		max-width: 6px;
		background: color-mix(in srgb, var(--text) 45%, transparent);
		box-shadow: 0 1px 6px rgb(0 0 0 / 0.4);
		transition:
			max-width 300ms var(--ease),
			background var(--fast) var(--ease);
	}

	.dot:hover::before {
		background: color-mix(in srgb, var(--text) 75%, transparent);
	}

	.dot.on {
		width: 40px;
	}

	.dot.on::before {
		max-width: 28px;
	}

	.dot .fill {
		justify-self: start;
		margin-left: 6px;
		width: 0;
		background: var(--text);
	}

	.dot.on .fill {
		width: 28px;
	}

	.dot.running .fill {
		animation: fill var(--turn) linear backwards;
	}

	.arrow {
		display: grid;
		place-items: center;
		width: 40px;
		height: 40px;
		padding: 0;
		border-radius: 50%;
		border: 1px solid var(--line-strong);
		background: color-mix(in srgb, var(--bg) 46%, transparent);
		backdrop-filter: var(--frost);
		color: var(--text);
		cursor: pointer;
		transition:
			background var(--fast) var(--ease),
			transform var(--fast) var(--ease);
	}

	.arrow:hover {
		background: color-mix(in srgb, var(--bg) 20%, transparent);
	}

	.arrow:active {
		transform: scale(0.94);
	}

	@keyframes fill {
		from {
			width: 0;
		}
	}

	@keyframes words-in {
		from {
			opacity: 0;
			transform: translate(calc(var(--way, 1) * 28px), 0);
		}
	}

	@keyframes picture-in {
		from {
			opacity: 0;
		}
	}

	@media (max-width: 720px) {
		.hero {
			min-height: 76vh;
			padding-top: calc(var(--header-h) + 24px);
			padding-bottom: 52px;
		}

		.logo {
			max-height: 120px;
		}

		/* A phone's hero is the whole screen wide: its buttons are the size
		   of every other button there, not a television's. */
		.hero-actions {
			gap: 8px;
		}

		.hero-actions .btn.primary,
		.hero-actions .btn.on-picture {
			min-height: 44px;
			padding: 0 18px;
			font-size: 0.9rem;
		}

		.hero-actions .more {
			width: 44px;
			padding: 0;
		}

		.turns {
			left: var(--page-pad);
			right: var(--page-pad);
			bottom: 10px;
			justify-content: center;
		}

		/* A phone swipes: the arrows would only crowd the dots. */
		.arrow {
			display: none;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.backdrop,
		.hero-body > :global(*),
		.dot .fill {
			animation: none;
		}
	}
</style>
