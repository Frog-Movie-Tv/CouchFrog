<script lang="ts" module>
	import type {
		AiringEntry,
		FeaturedTitle,
		HomeRecommendation,
		LibraryItem,
		UpNextEntry
	} from '#lib/types';

	/** One thing the hero can show. */
	export type Slide =
		| { kind: 'rec'; rec: HomeRecommendation }
		| { kind: 'featured'; item: LibraryItem; rank: number }
		| { kind: 'new'; entry: AiringEntry }
		| { kind: 'today'; hero: UpNextEntry };

	/** At most this many slides. */
	export const MAX_SLIDES = 8;
	/** How long one slide stays before the next. */
	export const SLIDE_MS = 8000;

	/**
	 * What the hero rotates through: recommendations to you not answered yet,
	 * what is trending that you do not have, and what airs this week from what
	 * you follow, never what you are in the middle of. They take turns, one of
	 * each, so a long list of one never pushes the others out. With none of
	 * them, it is the one hero Home always had.
	 */
	export function slidesOf(
		recommended: HomeRecommendation[],
		featured: FeaturedTitle[],
		thisWeek: AiringEntry[],
		hero: UpNextEntry | null
	): Slide[] {
		const queues: Slide[][] = [
			recommended.map((rec) => ({ kind: 'rec', rec })),
			featured.map((f) => ({ kind: 'featured', item: f.item, rank: f.rank })),
			thisWeek.map((entry) => ({ kind: 'new', entry }))
		];
		const seen: number[] = [];
		const slides: Slide[] = [];
		while (slides.length < MAX_SLIDES && queues.some((q) => q.length)) {
			for (const queue of queues) {
				// Skip what another kind already showed: one title, one slide.
				let next = queue.shift();
				while (next && seen.includes(itemOf(next).id)) next = queue.shift();
				if (!next || slides.length >= MAX_SLIDES) continue;
				seen.push(itemOf(next).id);
				slides.push(next);
			}
		}
		if (!slides.length && hero) slides.push({ kind: 'today', hero });
		return slides;
	}

	export function itemOf(s: Slide): LibraryItem {
		switch (s.kind) {
			case 'rec':
				return s.rec.item;
			case 'featured':
				return s.item;
			case 'new':
				return s.entry.item;
			case 'today':
				return s.hero.item;
		}
	}

	export const slideKey = (s: Slide): string =>
		s.kind === 'rec' ? `rec:${s.rec.id}` : `${s.kind}:${itemOf(s).id}`;
</script>

<script lang="ts">
	import { byPage, isReading, StepWord } from '#lib/types';
	import { untrack } from 'svelte';
	import { fade } from 'svelte/transition';
	import { addFrom } from '#lib/add';
	import { api, img } from '#lib/api';
	import Avatar from './Avatar.svelte';
	import Icon from './Icon.svelte';
	import { airTime, episodeCode, prettyDate, relativeDate, runtime, year } from '#lib/format';
	import { avatarOf, personName } from '#lib/people.svelte';
	import type { HeroStyle } from '#lib/settings.svelte';
	import { episodeRange, firstMoment } from '#lib/thisweek';
	import { titleHref } from '#lib/titles';
	import { toasts } from '#lib/toast.svelte';

	interface Props {
		slides: Slide[];
		style: HeroStyle;
		/** A recommendation was answered here: it leaves the rotation. */
		onanswered: (id: number) => void;
		/** A trending title was added here: it leaves the rotation. */
		onadded: (titleId: number) => void;
		/** Taken back: Home reads itself again. */
		onchanged: () => void;
	}

	let { slides, style, onanswered, onadded, onchanged }: Props = $props();

	let index = $state(0);
	const count = $derived(slides.length);
	// A slide answered away leaves the index past the end: back inside.
	const at = $derived(count ? Math.min(index, count - 1) : 0);
	const slide = $derived(slides[at] as Slide | undefined);
	const item = $derived(slide ? itemOf(slide) : null);

	interface Picture {
		src: string;
		/** Wide screens get the full-size picture: a backdrop fills them. */
		srcset: string | null;
	}

	function picture(s: Slide | undefined): Picture | null {
		if (!s) return null;
		const i = itemOf(s);
		if (style === 'backdrop' && i.backdrop_path) {
			const p = i.backdrop_path;
			return {
				src: img(p, 'w1280')!,
				srcset: `${img(p, 'w780')} 780w, ${img(p, 'w1280')} 1280w, ${img(p, 'original')} 1920w`
			};
		}
		if (style === 'poster' && i.poster_path)
			return { src: img(i.poster_path, 'w780')!, srcset: null };
		return null;
	}

	// --- pictures, one fading in over the last ------------------------------
	// The picture showing stays, fully there, until the next has loaded and
	// faded in over it, so a turn never passes through an empty screen.
	interface Layer extends Picture {
		id: number;
		shown: boolean;
	}
	let layers = $state<Layer[]>([]);
	let layerId = 0;

	$effect(() => {
		const p = picture(slide);
		untrack(() => {
			if (!p) {
				layers = [];
				return;
			}
			if (layers.at(-1)?.src === p.src) return;
			// One under it at most: a picture never shown is not worth fading from.
			const under = layers.filter((l) => l.shown).slice(-1);
			layers = [...under, { ...p, id: ++layerId, shown: false }];
		});
	});

	/** How long a picture takes to fade in, and then a little: past this,
	    whatever is under it goes whether or not its fade reported back. */
	const FADE_MS = 900;

	/**
	 * Shown once its picture is there, whether loaded now or long ago. A
	 * cached picture waits two frames, so the browser has drawn it hidden
	 * first and the fade runs: shown in the frame it arrived, it skipped the
	 * fade, no `transitionend` came, and the picture before it stayed under
	 * it, showing through its soft lower edge.
	 */
	function appear(node: HTMLImageElement, layer: Layer) {
		let timer: ReturnType<typeof setTimeout> | undefined;
		const show = () => {
			layer.shown = true;
			timer = setTimeout(() => drop(layer), FADE_MS + 300);
		};
		if (node.complete && node.naturalWidth)
			requestAnimationFrame(() => requestAnimationFrame(show));
		else {
			node.addEventListener('load', show, { once: true });
			node.addEventListener('error', show, { once: true });
		}
		return { destroy: () => clearTimeout(timer) };
	}

	/** Everything under a picture that has faded in goes. */
	function drop(layer: Layer) {
		if (layers.some((l) => l.id < layer.id)) layers = layers.filter((l) => l.id >= layer.id);
	}

	/** Faded in: what was under it can go. */
	function settled(layer: Layer, e: TransitionEvent) {
		if (e.target !== e.currentTarget || e.propertyName !== 'opacity' || !layer.shown) return;
		drop(layer);
	}

	/** A picture with a newer one shown over it fades out as well, so nothing of
	    it lingers in the newer one's soft edge even before it is dropped. */
	const covered = (layer: Layer) => layers.some((l) => l.id > layer.id && l.shown);

	// --- turning -----------------------------------------------------------
	let hovered = $state(false);
	let focused = $state(false);
	let hidden = $state(typeof document !== 'undefined' && document.hidden);
	const still =
		typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
	const paused = $derived(hovered || focused || hidden || still);

	function go(to: number) {
		if (count) index = (to + count) % count;
	}

	// The hero turns when the active dot has filled (`onanimationend`), so
	// pausing the fill pauses the turn, to the frame, and a click starts both
	// again from the slide now shown.

	$effect(() => {
		const onVisible = () => (hidden = document.hidden);
		document.addEventListener('visibilitychange', onVisible);
		return () => document.removeEventListener('visibilitychange', onVisible);
	});

	// The next picture is fetched while this one shows, so turning never waits.
	$effect(() => {
		if (count < 2) return;
		const next = picture(slides[(at + 1) % count]);
		if (!next) return;
		const ahead = new Image();
		if (next.srcset) {
			ahead.sizes = '100vw';
			ahead.srcset = next.srcset;
		}
		ahead.src = next.src;
	});

	function keys(e: KeyboardEvent) {
		if (count < 2 || (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight')) return;
		e.preventDefault();
		go(at + (e.key === 'ArrowRight' ? 1 : -1));
	}

	// A swipe sideways on a touch screen turns it.
	let touch: { x: number; y: number } | null = null;
	function down(e: PointerEvent) {
		touch = e.pointerType === 'touch' ? { x: e.clientX, y: e.clientY } : null;
	}
	function up(e: PointerEvent) {
		if (!touch) return;
		const dx = e.clientX - touch.x;
		const dy = e.clientY - touch.y;
		touch = null;
		if (Math.abs(dx) > 48 && Math.abs(dx) > Math.abs(dy) * 1.5) go(at + (dx < 0 ? 1 : -1));
	}

	// --- what today's hero says -------------------------------------------
	const next = $derived(slide?.kind === 'today' ? slide.hero.next : null);
	const caughtUp = $derived(!!next && !next.aired);
	const fresh = $derived(
		!!item &&
			slide?.kind === 'today' &&
			item.kind === 'tv' &&
			item.watched_episodes === 0 &&
			!caughtUp
	);
	const label = $derived.by(() => {
		if (!slide || !item) return '';
		if (slide.kind === 'rec') return `Recommended by ${personName(slide.rec.from)}`;
		if (slide.kind === 'featured') return 'Trending this week';
		if (slide.kind === 'new') {
			const day = slide.entry.air_date ? relativeDate(slide.entry.air_date) : 'This week';
			return `${day} · ${airTime(firstMoment(slide.entry))}`;
		}
		return caughtUp
			? 'Caught up'
			: fresh
				? 'Start watching'
				: isReading(item.kind) && item.entry?.status === 'watching'
					? 'Continue reading'
					: next || item.entry?.status === 'watching'
						? 'Continue watching'
						: // Nothing in progress: the hero is simply the newest addition.
							'Recently added';
	});

	// --- answering a recommendation ---------------------------------------
	let busy = $state(false);

	async function accept(rec: HomeRecommendation, e: MouseEvent) {
		busy = true;
		try {
			if (!rec.item.entry) {
				const done = await addFrom(rec.item, e.currentTarget as HTMLElement, e, onchanged);
				if (!done) return;
			}
			await api.answerRecommendation(rec.id, 'added');
			onanswered(rec.id);
		} catch (err) {
			toasts.error(err);
		} finally {
			busy = false;
		}
	}

	/** Words leave quickly; the next slide's arrive a beat later, in order. */
	const LEAVE_MS = 160;

	/** The leaving slide fades out, and can no longer be pressed, focused or
	 *  read out while it does: only the arriving slide is there. */
	function leave(node: HTMLElement) {
		node.inert = true;
		return fade(node, { duration: still ? 0 : LEAVE_MS });
	}

	async function add(featured: LibraryItem, e: MouseEvent) {
		busy = true;
		try {
			const done = await addFrom(featured, e.currentTarget as HTMLElement, e, onchanged);
			if (done) onadded(featured.id);
		} catch (err) {
			toasts.error(err);
		} finally {
			busy = false;
		}
	}

	async function decline(rec: HomeRecommendation) {
		busy = true;
		try {
			await api.answerRecommendation(rec.id, 'dismissed');
			onanswered(rec.id);
			toasts.undoable(`Dismissed ${rec.item.name}`, async () => {
				await api.answerRecommendation(rec.id, null);
				onchanged();
			});
		} catch (err) {
			toasts.error(err);
		} finally {
			busy = false;
		}
	}
</script>

{#if slide && item}
	<div class="hero-frame">
		<header
			class="hero"
			class:pictured={layers.length > 0}
			class:paused
			class:still
			role={count > 1 ? 'region' : undefined}
			aria-roledescription={count > 1 ? 'carousel' : undefined}
			aria-label={count > 1 ? 'Featured' : undefined}
			onpointerenter={(e) => {
				if (e.pointerType === 'mouse') hovered = true;
			}}
			onpointerleave={() => (hovered = false)}
			onfocusin={() => (focused = true)}
			onfocusout={(e) => {
				const to = e.relatedTarget as Node | null;
				if (!to || !(e.currentTarget as HTMLElement).contains(to)) focused = false;
			}}
			onpointerdown={down}
			onpointerup={up}
			onpointercancel={() => (touch = null)}
			onkeydown={keys}
			style:--slide-ms="{SLIDE_MS}ms"
			style:--leave-ms="{still ? 0 : LEAVE_MS}ms"
		>
			{#each layers as layer (layer.id)}
				<div
					class="backdrop"
					class:shown={layer.shown}
					class:covered={covered(layer)}
					ontransitionend={(e) => settled(layer, e)}
				>
					<img
						class:poster={style === 'poster'}
						src={layer.src}
						srcset={layer.srcset}
						sizes={layer.srcset ? '100vw' : undefined}
						alt=""
						fetchpriority={layer.id === 1 ? 'high' : undefined}
						use:appear={layer}
					/>
				</div>
			{/each}
			<div class="veil" aria-hidden="true"></div>

			<div class="stage">
				{#key slideKey(slide)}
					<div
						class="hero-body"
						out:leave
						role={count > 1 ? 'group' : undefined}
						aria-roledescription={count > 1 ? 'slide' : undefined}
						aria-label={count > 1 ? `${at + 1} of ${count}` : undefined}
					>
						{#if slide.kind === 'rec'}
							<span class="hero-label from">
								<Avatar
									src={avatarOf(slide.rec.from)}
									name={personName(slide.rec.from)}
									size={18}
								/>
								{label}
							</span>
						{:else if slide.kind === 'featured'}
							<span class="hero-label trending">
								<span class="rank" aria-label="Number {slide.rank}">#{slide.rank}</span>
								{label}
							</span>
						{:else}
							<span class="hero-label" class:when={slide.kind === 'new'}>{label}</span>
						{/if}

						<a class="name-link" href={titleHref(item)}><h2>{item.name}</h2></a>

						<p class="facts">
							{#if item.tmdb_vote}
								<span class="vote" aria-label="Rated {item.tmdb_vote.toFixed(1)} on TMDB">
									<Icon name="star" size={14} filled />
									{item.tmdb_vote.toFixed(1)}
								</span>
							{/if}
							{#if year(item.release_date)}<span>{year(item.release_date)}</span>{/if}
							{#if item.kind === 'movie' && item.runtime}
								<span>{runtime(item.runtime)}</span>
							{:else if item.kind === 'tv' && item.season_count}
								<span>{item.season_count} {item.season_count === 1 ? 'season' : 'seasons'}</span>
							{/if}
							{#if item.genres.length}<span>{item.genres.slice(0, 3).join(' · ')}</span>{/if}
						</p>

						{#if slide.kind === 'rec'}
							{#if slide.rec.note}<p class="note">“{slide.rec.note}”</p>{/if}
							<div class="hero-actions">
								<button
									class="btn primary large"
									disabled={busy}
									aria-haspopup={slide.rec.item.entry ? undefined : 'menu'}
									onclick={(e) => slide?.kind === 'rec' && accept(slide.rec, e)}
								>
									<Icon name={slide.rec.item.entry ? 'check' : 'plus'} size={20} />
									{slide.rec.item.entry ? 'Accept' : 'Add to library'}
								</button>
								<button
									class="btn large"
									disabled={busy}
									onclick={() => slide?.kind === 'rec' && decline(slide.rec)}
								>
									Not for me
								</button>
							</div>
						{:else if slide.kind === 'featured'}
							{#if item.overview}<p class="overview">{item.overview}</p>{/if}
							<div class="hero-actions">
								<button
									class="btn primary large"
									disabled={busy}
									aria-haspopup="menu"
									onclick={(e) => slide?.kind === 'featured' && add(slide.item, e)}
								>
									<Icon name="plus" size={20} />
									Add to library
								</button>
								<a class="btn large" href={titleHref(item)}>
									<Icon name="info" size={20} />
									More info
								</a>
							</div>
						{:else if slide.kind === 'new'}
							<p class="upnext">
								<strong>{episodeRange(slide.entry)}</strong>
								{#if slide.entry.episodes.length === 1}
									{slide.entry.episodes[0].name ?? ''}
								{:else}
									{slide.entry.episodes.length} episodes
								{/if}
							</p>
							<div class="hero-actions">
								<a class="btn primary large" href={titleHref(item)}>View show</a>
							</div>
						{:else}
							{#if next}
								<p class="upnext">
									{#if caughtUp}
										Next episode {next.air_date ? prettyDate(next.air_date) : 'to be announced'}
										{#if next.air_date}· {airTime(next.air_at)}{/if}
									{:else}
										<strong>{episodeCode(next.season_number, next.episode_number)}</strong>
										{next.name ?? ''}
									{/if}
								</p>
							{/if}
							<div class="hero-actions">
								{#if caughtUp}
									<a class="btn large" href={titleHref(item)}>View show</a>
								{:else}
									<a class="btn primary large" href={titleHref(item)}>
										{fresh
											? 'Open'
											: byPage(item)
												? 'Continue reading'
												: isReading(item.kind)
													? `${StepWord(item.kind)} ${item.watched_episodes + 1}`
													: next
														? 'Next episode'
														: 'Open'}
									</a>
								{/if}
							</div>
						{/if}
					</div>
				{/key}
			</div>

			{#if count > 1}
				<div class="dots" role="group" aria-label="Choose a slide">
					{#each slides as s, i (slideKey(s))}
						<button
							class="dot"
							class:on={i === at}
							aria-label="{i + 1} of {count}: {itemOf(s).name}"
							aria-current={i === at ? 'true' : undefined}
							onclick={() => go(i)}
						>
							<span class="mark">
								{#if i === at}
									<!-- Its filling is the slide's time: when it is full, the next. -->
									<span class="fill" onanimationend={() => go(at + 1)}></span>
								{/if}
							</span>
						</button>
					{/each}
				</div>
				<div class="arrows">
					<button class="turn" aria-label="Previous" onclick={() => go(at - 1)}>
						<Icon name="chevron-left" size={14} />
					</button>
					<button class="turn" aria-label="Next" onclick={() => go(at + 1)}>
						<Icon name="chevron-right" size={14} />
					</button>
				</div>
			{/if}
		</header>
	</div>
{/if}

<style>
	/* Home's hero is a card on a computer, a page wide and 360 tall, and on a
	   phone a picture that runs to the top of the screen, under the wordmark
	   and the bell the layout draws there. The same shape as an event's. */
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
	}

	.hero:not(.pictured) {
		border: 1px solid var(--line);
	}

	/* Each picture is a layer that fades in over the last. The layer stays
	   put; only the picture inside it moves. */
	.backdrop,
	.veil {
		position: absolute;
		inset: 0;
		border-radius: inherit;
		overflow: hidden;
	}

	.backdrop {
		z-index: -2;
		opacity: 0;
		transition: opacity 900ms cubic-bezier(0.4, 0, 0.2, 1);
	}

	.backdrop.shown {
		opacity: 1;
	}

	/* Out once the new one is most of the way in, so the turn never dims. */
	.backdrop.shown.covered {
		opacity: 0;
		transition: opacity 500ms cubic-bezier(0.4, 0, 0.2, 1) 450ms;
	}

	.backdrop img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: center 20%;
		transform-origin: 60% 30%;
	}

	.backdrop img.poster {
		object-position: center 12%;
	}

	/* A slow settle for as long as it stays: still pictures, but never a
	   still screen. */
	.backdrop.shown img {
		animation: drift calc(var(--slide-ms) + 3s) cubic-bezier(0.25, 0.6, 0.3, 1) forwards;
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

	.hero:not(.pictured) .veil {
		display: none;
	}

	/* What the slide is, as a small tinted label over the name. */
	.hero-label {
		display: inline-flex;
		align-items: center;
		gap: 6px;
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

	/* A face beside the words: the label keeps its height. */
	.hero-label.from {
		padding-block: 2px;
		padding-left: 4px;
	}

	/* Its place on the list leads the label. */
	.rank {
		font-weight: 800;
		font-variant-numeric: tabular-nums;
		color: var(--accent-tint);
	}

	/* The leaving slide's words and the arriving ones share one place, so
	   the hero never jumps in height between them. */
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

	/* Each line arrives a moment after the one above it, once the last
	   slide's words are gone. */
	.hero-body > :global(*) {
		animation: words-in 620ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
		animation-delay: calc(var(--leave-ms) + var(--n, 0) * 60ms);
	}
	.hero-body > :global(:nth-child(2)) {
		--n: 1;
	}
	.hero-body > :global(:nth-child(3)) {
		--n: 2;
	}
	.hero-body > :global(:nth-child(4)) {
		--n: 3;
	}
	.hero-body > :global(:nth-child(n + 5)) {
		--n: 4;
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

	/* Each fact carries its dot in its own left margin, which the line's
	   left edge cuts off, so a wrapped line never starts with one. */
	.facts {
		--gap: 0.9em;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		row-gap: 2px;
		margin-left: calc(-1 * var(--gap));
		clip-path: inset(-4px -4px -4px var(--gap));
		font-size: 0.875rem;
		line-height: 1.2;
		color: var(--text-dim);
	}

	.facts > span {
		position: relative;
		padding-left: var(--gap);
	}

	.facts > span::before {
		content: '·' / '';
		position: absolute;
		left: 0;
		width: var(--gap);
		text-align: center;
	}

	.vote {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}

	.vote :global(svg) {
		color: #f5c518;
	}

	.upnext {
		font-size: 0.875rem;
		line-height: 1.4;
		color: var(--text-dim);
	}

	.upnext strong {
		color: var(--text);
		font-weight: 600;
		font-variant-numeric: tabular-nums;
		margin-right: 6px;
	}

	/* Two lines at most: the card is 360 tall and the buttons come next. */
	.note,
	.overview {
		max-width: 56ch;
		font-size: 0.875rem;
		line-height: 1.5;
		color: var(--text-dim);
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	.note {
		color: var(--text);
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

	/* A mark each at the card's lower left, the one shown filling for as
	   long as it stays, and an arrow either way at the lower right. */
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
		display: block;
		height: 100%;
		border-radius: inherit;
		background: color-mix(in srgb, var(--text) 95%, transparent);
		transform-origin: left center;
		animation: fill var(--slide-ms) linear forwards;
	}

	.hero.paused .fill {
		animation-play-state: paused;
	}

	/* Nothing turns by itself: the mark is simply full. */
	.hero.still .fill {
		animation: none;
	}

	.arrows {
		position: absolute;
		z-index: 2;
		right: 44px;
		bottom: 24px;
		display: flex;
		gap: 8px;
	}

	.turn {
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

	.turn:hover {
		background: color-mix(in srgb, var(--bg) 72%, transparent);
	}

	.turn:active {
		transform: scale(0.94);
	}

	@keyframes fill {
		from {
			transform: scaleX(0);
		}
	}

	@keyframes drift {
		from {
			transform: scale(1.06);
		}
		to {
			transform: scale(1);
		}
	}

	@keyframes words-in {
		from {
			opacity: 0;
			transform: translateY(8px);
		}
	}

	@media (hover: none) {
		.arrows {
			display: none;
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

		/* With no picture there is nothing to fill a screen with: the words
		   start under the wordmark. */
		.hero:not(.pictured) {
			min-height: 0;
			border: 0;
		}

		/* It dims under the wordmark and fades into the page below, with no
		   edge where the page begins. */
		.backdrop {
			mask-image: linear-gradient(to bottom, #000 150px, transparent);
		}

		/* And it rises from the foot behind the words, in the page's own
		   colour, so they read over any picture in a light theme as in a
		   dark one. */
		.veil {
			background:
				linear-gradient(
					to bottom,
					color-mix(in srgb, var(--bg) 55%, transparent),
					transparent 150px
				),
				linear-gradient(
					to top,
					color-mix(in srgb, var(--bg) 82%, transparent) 0,
					color-mix(in srgb, var(--bg) 70%, transparent) 50%,
					transparent 80%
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

		.facts,
		.upnext,
		.note,
		.overview {
			font-size: 0.8125rem;
		}

		.hero-actions {
			flex-wrap: nowrap;
			width: 100%;
		}

		.hero-actions .btn {
			padding: 0 16px;
		}

		.hero-actions .btn.primary {
			flex: 1;
			min-width: 0;
		}

		.dots {
			left: 0;
			right: 0;
			bottom: -14px;
			justify-content: center;
		}

		.arrows {
			display: none;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.backdrop,
		.backdrop.shown img,
		.hero-body > :global(*) {
			animation: none;
			transition: none;
		}
	}
</style>
