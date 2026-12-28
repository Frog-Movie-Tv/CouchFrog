<script lang="ts">
	import { goto } from '$app/navigation';
	import { addAs, seenIt } from '#lib/add';
	import { api, img } from '#lib/api';
	import { isOut, label, opening, shouldCelebrate, turn, TURN_MS } from '#lib/events';
	import { year, runtime } from '#lib/format';
	import { isReading, statusLabel } from '#lib/types';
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

	/** The line under the name: where it stands with you, then what it is. */
	const facts = $derived.by(() => {
		if (!t) return '';
		const mine = t.entry
			? t.entry.status === 'planned'
				? isReading(t.kind)
					? 'On your list'
					: 'On your watchlist'
				: statusLabel(t.entry.status, t.kind)
			: '';
		return [
			mine,
			// Before it opens the label over the name already says when.
			out ? year(t.release_date) : '',
			t.kind === 'movie' && t.runtime ? runtime(t.runtime) : '',
			t.genres.slice(0, mine ? 2 : 3).join(' · ')
		]
			.filter(Boolean)
			.join(' · ');
	});
</script>

{#if e && t}
	<div class="hero-frame">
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
						<span class="hero-label" class:out>
							{out ? label(e, true) : `Countdown · ${opening(e)}`}
						</span>

						<a class="name-link" href={titleHref(t)}><h2>{t.name}</h2></a>

						{#if facts}<p class="facts">{facts}</p>{/if}

						{#if !out}
							<Countdown zero={e.zero} onzero={() => (now = Date.now())} />
						{/if}

						<div class="hero-actions">
							{#if out}
								{#if t.kind === 'movie' && !watched}
									<button class="btn primary large" disabled={busy} onclick={seen}>
										<Icon name="check" size={20} />
										I've seen it
									</button>
									<a class="btn large" href={titleHref(t)}>More info</a>
								{:else}
									<a class="btn primary large" href={titleHref(t)}>
										<Icon name="info" size={20} />
										More info
									</a>
								{/if}
							{:else if !t.entry}
								<button class="btn primary large" disabled={busy} onclick={watchlist}>
									<Icon name="plus" size={20} />
									<span><span class="long">Add to w</span><span class="short">W</span>atchlist</span
									>
								</button>
								<a class="btn large" href={titleHref(t)}>More info</a>
							{:else}
								<a class="btn primary large" href={titleHref(t)}>More info</a>
							{/if}
							<button
								class="btn large icon more"
								aria-label="More"
								aria-haspopup="menu"
								onclick={more}
							>
								<Icon name="more" size={20} />
							</button>
						</div>
					</div>
				{/key}
			</div>

			{#if events.length > 1}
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
							<span class="mark"
								>{#key started}<span class="fill"></span>{/key}</span
							>
						</button>
					{/each}
				</div>
				<div class="arrows">
					<button class="arrow" aria-label="Previous event" onclick={() => go(-1)}>
						<Icon name="chevron-left" size={14} />
					</button>
					<button class="arrow" aria-label="Next event" onclick={() => go(1)}>
						<Icon name="chevron-right" size={14} />
					</button>
				</div>
			{/if}

			{#if party === e.slug}
				<Confetti {accent} ondone={() => (party = null)} />
			{/if}
		</section>
	</div>
{/if}

<style>
	/* Home's hero is a card on a computer, a page wide and 360 tall, and on a
	   phone a picture that runs to the top of the screen, under the wordmark
	   and the bell the layout draws there. */
	.hero-frame {
		max-width: 1440px;
		margin: 0 auto;
		padding: calc(var(--header-h) + 24px) var(--page-pad) 0;
	}

	.hero {
		position: relative;
		isolation: isolate;
		min-height: 360px;
		display: flex;
		align-items: flex-end;
		padding: 38px 44px 58px;
		border-radius: var(--radius-lg);
		background: var(--bg-elev);
		touch-action: pan-y;
		/* The words slide in from either side: past the screen's edge they
		   widened a phone's page for a moment, and its tab bar moved with it. */
		overflow-x: clip;
	}

	.backdrop,
	.veil {
		position: absolute;
		inset: 0;
		border-radius: inherit;
		overflow: hidden;
	}

	.backdrop {
		z-index: -2;
		animation: picture-in 900ms cubic-bezier(0.4, 0, 0.2, 1) backwards;
	}

	.backdrop img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: center 20%;
	}

	/* Shade behind the words, on the left where they stand. */
	.veil {
		z-index: -1;
		background: linear-gradient(
			to right,
			color-mix(in srgb, var(--bg) 88%, transparent),
			transparent 65%
		);
	}

	/* Dark words need more behind them than light ones: a light theme's
	   shade holds as far as the words run. */
	:global(:root[data-tone='light']) .veil {
		background: linear-gradient(
			to right,
			color-mix(in srgb, var(--bg) 95%, transparent),
			color-mix(in srgb, var(--bg) 88%, transparent) 38%,
			transparent 76%
		);
	}

	.stage {
		display: grid;
		width: 100%;
		min-width: 0;
	}

	.hero-body {
		grid-area: 1 / 1;
		align-self: end;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 12px;
		min-width: 0;
		max-width: 720px;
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

	/* What this is and when, as a small tinted label over the name. */
	.hero-label {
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

	.name-link {
		color: inherit;
		text-decoration: none;
		max-width: 100%;
	}

	.hero h2 {
		font-size: 2.875rem;
		line-height: 1.2;
		text-wrap: balance;
	}

	.facts {
		font-size: 0.875rem;
		line-height: 1.2;
		color: var(--text-dim);
	}

	.hero-actions {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
		max-width: 100%;
	}

	/* A hero's buttons stand a little taller than a page's large ones. */
	.hero-actions .btn {
		min-height: 50px;
	}

	.hero-actions .btn.primary {
		min-width: 150px;
	}

	.hero-actions .more {
		width: 50px;
	}

	.short {
		display: none;
	}

	/* The turn through Home's events: a mark each at the card's lower left,
	   the one shown filling as its time runs, and an arrow either way at the
	   lower right. */
	.dots {
		position: absolute;
		z-index: 2;
		left: 41px;
		bottom: 9px;
		display: flex;
		align-items: center;
	}

	/* A target a pointer can hit around a mark six pixels tall. */
	.dot {
		display: grid;
		place-items: center;
		height: 24px;
		padding: 0 3px;
		border: 0;
		background: none;
		cursor: pointer;
	}

	.mark {
		display: block;
		width: 8px;
		height: 6px;
		border-radius: 3px;
		background: color-mix(in srgb, var(--text) 30%, transparent);
		overflow: hidden;
		transition:
			width 300ms var(--ease),
			background var(--fast) var(--ease);
	}

	.dot:hover .mark {
		background: color-mix(in srgb, var(--text) 55%, transparent);
	}

	.dot.on .mark {
		width: 26px;
	}

	.fill {
		display: none;
		width: 100%;
		height: 100%;
		border-radius: inherit;
		background: color-mix(in srgb, var(--text) 95%, transparent);
	}

	.dot.on .fill {
		display: block;
	}

	.dot.running .fill {
		animation: fill var(--turn) linear backwards;
	}

	.arrows {
		position: absolute;
		z-index: 2;
		right: 44px;
		bottom: 24px;
		display: flex;
		gap: 8px;
	}

	.arrow {
		display: grid;
		place-items: center;
		width: 36px;
		height: 36px;
		padding: 0;
		border-radius: 10px;
		border: 1px solid var(--on-picture-line);
		background: color-mix(in srgb, var(--bg) 50%, transparent);
		color: var(--text);
		cursor: pointer;
		transition:
			background var(--fast) var(--ease),
			transform var(--fast) var(--ease);
	}

	.arrow:hover {
		background: color-mix(in srgb, var(--bg) 72%, transparent);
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

	@media (max-width: 760px) {
		.hero-frame {
			padding: 0;
		}

		/* The picture is the top of the screen; the words stand at its foot
		   and the marks on its lower edge. */
		.hero {
			min-height: calc(var(--header-h) + 436px);
			padding: calc(var(--header-h) + 78px) var(--page-pad) 36px;
			border-radius: 0;
			background: none;
		}

		/* It dims under the wordmark and fades into the page below, with no
		   edge where the page begins. */
		.backdrop {
			mask-image: linear-gradient(to bottom, #000 150px, transparent);
		}

		.veil {
			background: linear-gradient(
				to bottom,
				color-mix(in srgb, var(--bg) 55%, transparent),
				transparent 150px
			);
		}

		:global(:root[data-tone='light']) .veil {
			background:
				linear-gradient(
					to bottom,
					color-mix(in srgb, var(--bg) 70%, transparent),
					transparent 150px
				),
				linear-gradient(
					to top,
					color-mix(in srgb, var(--bg) 96%, transparent) 0,
					color-mix(in srgb, var(--bg) 88%, transparent) 52%,
					transparent 82%
				);
		}

		.hero-body {
			gap: 10px;
			max-width: none;
			width: 100%;
		}

		.hero h2 {
			font-size: 2rem;
		}

		.facts {
			font-size: 0.8125rem;
		}

		.hero-body > :global(.countdown) {
			width: 100%;
		}

		.hero-actions {
			flex-wrap: nowrap;
			width: 100%;
		}

		.hero-actions .btn {
			padding: 0 16px;
		}

		.hero-actions .btn.primary {
			flex: 1 1 auto;
			min-width: 0;
		}

		/* Every word stays whole: the filled button takes what is left. */
		.hero-actions .btn {
			white-space: nowrap;
		}

		.hero-actions .btn:not(.primary):not(.more) {
			flex: none;
		}

		.long {
			display: none;
		}

		.short {
			display: inline;
		}

		.dots {
			left: 0;
			right: 0;
			bottom: -14px;
			justify-content: center;
		}

		/* A phone swipes: the arrows would only crowd the picture. */
		.arrows {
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
