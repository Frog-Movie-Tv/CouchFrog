<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { chooseStatus, statusEntries } from '#lib/add';
	import { api, img } from '#lib/api';
	import BookCover from '#lib/components/BookCover.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import ScoreSlider from '#lib/components/ScoreSlider.svelte';
	import Scores from '#lib/components/Scores.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import StarPicker from '#lib/components/StarPicker.svelte';
	import Stars from '#lib/components/Stars.svelte';
	import { failure, type Failure } from '#lib/failure';
	import { formatScore, fromDisplay, toDisplay } from '#lib/format';
	import { InOrder } from '#lib/in-order';
	import { showFrom } from '#lib/menu.svelte';
	import {
		choiceForKey,
		choices,
		deckOf,
		ratedIn,
		takeBack,
		type DeckScope,
		type Step
	} from '#lib/rate';
	import { sliding } from '#lib/score-entry';
	import { settings } from '#lib/settings.svelte';
	import { titleHref } from '#lib/titles';
	import { toasts } from '#lib/toast.svelte';
	import {
		isReading,
		kindLabel,
		statusLabel,
		type EntryRecord,
		type LibraryItem,
		type Status,
		type TitleScore,
		byPage,
		stepWord
	} from '#lib/types';
	import { whenWatched } from '#lib/when.svelte';

	/*
	 * A library rated one card at a time: the title, what it was about and what
	 * other sites made of it, then a score and on to the next. Which titles are
	 * dealt, and what the buttons offer, live in `lib/rate.ts`.
	 *
	 * The cards still to rate are a queue, and every key and tap acts on its
	 * first card the moment it is pressed. A card on its way out is drawn
	 * apart from the queue (`flying`), so the next one is already in hand
	 * while the last one's stamp lands and it flies: nothing pressed during
	 * an animation is lost, and nothing is given to the wrong card. Saves go
	 * out one after another (`InOrder`), so an Undo never races the score it
	 * takes back. A save the server refuses brings its card back on top.
	 */

	let items = $state<LibraryItem[] | null>(null);
	let failed = $state<Failure | null>(null);
	let scope = $state<DeckScope>('finished');
	/** The cards still to go, the one in hand first. */
	let queue = $state<LibraryItem[]>([]);
	/** How many were dealt, for the bar along the top. */
	let dealt = $state(0);
	/** What each step did, newest last, so Undo can take it back. */
	let steps = $state<(Step<LibraryItem> & Undo)[]>([]);
	/** Cards on their way out: the stamp landing, then the flight. */
	let flying = $state<Flyer[]>([]);
	/** A card brought back by Undo comes in from the side it left by. */
	let returning = $state<-1 | 1 | null>(null);
	/** How far the card has been dragged sideways, in pixels. */
	let drag = $state(0);
	let dragging = $state(false);
	let scores = $state<Record<number, TitleScore[] | 'loading'>>({});
	let fixButton: HTMLButtonElement | undefined = $state();

	/** What it takes to take a step back on the server. */
	interface Undo {
		/** The rating before a score. */
		before?: number | null;
		/** The entry before a move or a removal, and how to put it back. */
		entries?: EntryRecord[];
		via?: 'restore' | 'unmark';
		/** The status the card showed before a move, for the card itself. */
		was?: Status;
	}

	interface Flyer {
		key: number;
		item: LibraryItem;
		/** Sideways, or up and away for a title taken out of the library. */
		dir: -1 | 1 | 0;
		stamp: string | null;
		stars: number | null;
		/** Where it was let go, for a card thrown by hand. */
		from?: string;
		flying: boolean;
	}

	const saves = new InOrder();
	let nextKey = 0;

	const format = $derived(settings.current.scoreFormat);
	const options = $derived(choices(format, settings.current.halfStars));
	/** A hundred points, or ten with a decimal: slid to, not picked. */
	const slide = $derived(sliding(format));
	const card = $derived<LibraryItem | undefined>(queue[0]);
	/** The card in hand and the two under it, top first. */
	const pile = $derived(queue.slice(0, 3));
	const left = $derived(queue.length);
	const rated = $derived(ratedIn(steps));

	function load() {
		failed = null;
		api
			.library()
			.then((r) => {
				items = r.items;
				deal(scope);
			})
			.catch(
				(e) =>
					(failed = failure(e, {
						title: 'Could not load your library',
						hint: 'Try again in a minute.'
					}))
			);
	}

	$effect(() => {
		load();
	});

	/** A fresh deck: its own count and its own history. */
	function deal(next: DeckScope) {
		scope = next;
		queue = deckOf(items ?? [], next);
		dealt = queue.length;
		steps = [];
		flying = [];
		returning = null;
	}

	// The card in hand and the next two have their scores waiting.
	$effect(() => {
		for (const it of pile) void scoresOf(it.id);
	});

	async function scoresOf(id: number) {
		if (scores[id]) return;
		scores[id] = 'loading';
		try {
			scores[id] = (await api.scores(id)).ratings;
		} catch {
			scores[id] = [];
		}
	}

	/** Other sites' scores, or TMDB's own while there are none. */
	function shown(it: LibraryItem): TitleScore[] {
		const s = scores[it.id];
		if (Array.isArray(s) && s.length) return s;
		return it.tmdb_vote ? [{ source: 'tmdb', score: it.tmdb_vote * 10, votes: null }] : [];
	}

	const moving = () => !window.matchMedia('(prefers-reduced-motion: reduce)').matches;

	/** How long a stamp holds, and how long a card takes to fly, in ms. */
	const HOLD = 260;
	const FLY = 320;

	/**
	 * The card in hand leaves the queue, and is drawn on its way out. A skip
	 * flies from where the hand left it (`from`), so a swiped card carries on
	 * instead of vanishing where it was let go.
	 */
	function send(
		it: LibraryItem,
		dir: -1 | 1 | 0,
		stamp: string | null,
		stars: number | null,
		from?: string
	) {
		returning = null;
		queue = queue.filter((i) => i.id !== it.id);
		drag = 0;
		// Back to the middle as the next card takes the top, or it would be
		// drawn where the last one was swiped to.
		if (swiper) centre(swiper);
		const key = ++nextKey;
		if (!moving()) return;
		flying = [...flying, { key, item: it, dir, stamp, stars, from, flying: false }];
		const fly = () => {
			flying = flying.map((f) => (f.key === key ? { ...f, flying: true } : f));
			setTimeout(() => (flying = flying.filter((f) => f.key !== key)), FLY);
		};
		if (stamp) setTimeout(fly, HOLD);
		// Drawn where it was first, then sent: a card that starts out gone
		// never moves.
		else requestAnimationFrame(() => requestAnimationFrame(fly));
	}

	function record(kind: Step<LibraryItem>['kind'], it: LibraryItem, left: boolean, undo: Undo) {
		const step = { key: ++nextKey, kind, item: it, left, ...undo };
		steps = [...steps, step];
		return step.key;
	}

	/** Give the card in hand a score, 0..100. */
	function rate(value: number) {
		const it = card;
		if (!it) return;
		const key = record('rate', it, true, { before: it.entry?.rating ?? null });
		send(it, 1, formatScore(value, format), format === 'star5' ? toDisplay(value, format) : null);
		const { done } = saves.run(() => api.track(it.id, { rating: value }));
		done
			.then(() => {
				if (it.entry) it.entry.rating = value;
			})
			.catch((e) => {
				// Refused: the card comes back to be rated again, and the count with it.
				if (!steps.some((s) => s.key === key)) return;
				giveBack(key, 1);
				toasts.error(e);
			});
	}

	function skip(dir: -1 | 1 = -1, from?: string) {
		const it = card;
		if (!it) return;
		record('skip', it, true, {});
		send(it, dir, null, null, from);
	}

	/** One step back, in the queue and on the screen; not on the server. */
	function giveBack(key: number, from: -1 | 1) {
		const back = takeBack(queue, steps, key);
		if (!back.step) return null;
		flying = flying.filter((f) => f.item.id !== back.step!.item.id);
		queue = back.queue;
		steps = back.steps;
		if (back.step.left) {
			returning = from;
			setTimeout(() => (returning = null), 400);
		}
		drag = 0;
		return back.step;
	}

	/** Take a step back, the newest one unless named: the page's Undo, or a toast's. */
	function undo(key = steps.at(-1)?.key) {
		if (key === undefined) return;
		const step = giveBack(key, steps.find((s) => s.key === key)?.kind === 'skip' ? -1 : 1);
		if (!step || step.kind === 'skip') return;
		const it = step.item;
		const { done } = saves.run(async () => {
			if (step.kind === 'rate') {
				await api.track(it.id, { rating: step.before ?? null });
				if (it.entry) it.entry.rating = step.before ?? null;
			} else if (step.entries) {
				await api.bulk({ action: step.via ?? 'restore', entries: step.entries });
				if (it.entry && step.was) it.entry.status = step.was;
			}
		});
		done.catch((e) => toasts.error(e));
	}

	/** Move the card in hand to another status. It stays in hand: it may still want a score. */
	async function move(status: Status, leaves = false) {
		const it = card;
		if (!it || !it.entry || status === it.entry.status) return;
		let answer = null;
		if (status === 'completed') {
			answer = await whenWatched.ask(
				it.name,
				it.kind === 'tv'
					? 'Every aired episode'
					: isReading(it.kind)
						? 'Marked as read'
						: 'Marked as watched',
				{ film: it.kind === 'movie', reading: isReading(it.kind) }
			);
			if (!answer) return;
		}
		const was = it.entry.status;
		try {
			const { done } = saves.run(() =>
				status === 'completed' && answer
					? api.bulk({ action: 'status', status: 'completed', title_ids: [it.id], ...answer })
					: api.bulk({
							action: 'status',
							status: status as Exclude<Status, 'completed'>,
							title_ids: [it.id]
						})
			);
			const { before } = await done;
			const key = record('move', it, leaves, {
				entries: before,
				via: status === 'completed' ? 'unmark' : 'restore',
				was
			});
			it.entry.status = status;
			if (leaves) send(it, 0, null, null);
			toasts.undoable(`Moved ${it.name} to ${statusLabel(status, it.kind)}`, () => undo(key));
		} catch (e) {
			toasts.error(e);
		}
	}

	/** Out of the library altogether: an import that brought in the wrong title. */
	async function remove() {
		const it = card;
		if (!it) return;
		try {
			const { done } = saves.run(() => api.bulk({ action: 'remove', title_ids: [it.id] }));
			const { before } = await done;
			const key = record('remove', it, true, { entries: before, via: 'restore' });
			send(it, 0, null, null);
			toasts.undoable(`Removed ${it.name}`, () => undo(key));
		} catch (e) {
			toasts.error(e);
		}
	}

	/** The status picker for the card in hand, from the "…" button or the S key. */
	async function pickStatus(e?: MouseEvent) {
		const it = card;
		if (!it?.entry || !fixButton) return;
		const status = await chooseStatus(it, fixButton, {
			event: e,
			current: it.entry.status,
			title: it.name
		});
		if (status) void move(status);
	}

	/** Everything a card can be fixed with, behind one button. */
	function fixes(e: MouseEvent) {
		const it = card;
		if (!it?.entry || !fixButton) return;
		showFrom(
			fixButton,
			{
				title: it.name,
				items: () => [
					{
						label: isReading(it.kind) ? 'Not read yet' : 'Not watched yet',
						icon: 'eye-off',
						run: () => void move('planned', true)
					},
					{
						label: 'Change status',
						icon: 'filter',
						key: 'S',
						children: () =>
							statusEntries(it.kind, (s) => void move(s), { current: it.entry?.status })
					},
					'rule',
					{
						label: 'Remove from library',
						icon: 'trash',
						danger: true,
						key: 'Del',
						run: () => void remove()
					}
				]
			},
			e
		);
	}

	function onKey(e: KeyboardEvent) {
		if (e.ctrlKey || e.metaKey || e.altKey) return;
		const target = e.target as HTMLElement | null;
		if (target?.closest('input, textarea, select, [role="dialog"], [role="slider"], [role="menu"]'))
			return;
		const pick = slide ? null : choiceForKey(e.key, options.length);
		if (pick !== null) {
			e.preventDefault();
			rate(fromDisplay(options[pick], format) ?? 0);
		} else if (e.key === 'ArrowLeft') {
			e.preventDefault();
			skip(-1);
		} else if (e.key === 'ArrowRight') {
			e.preventDefault();
			skip(1);
		} else if (e.key === 'Backspace' || e.key === 'z') {
			e.preventDefault();
			undo();
		} else if (e.key === 's' || e.key === 'S') {
			e.preventDefault();
			void pickStatus();
		} else if (e.key === 'Delete') {
			e.preventDefault();
			void remove();
		}
	}

	// Drag a card sideways and let go past the line to skip it. A pointer
	// reports far more often than the screen draws, so the card moves once a
	// frame, to where the pointer last was, and it is moved directly: going
	// through the page's state would redraw the card sixty times a second,
	// which a phone cannot keep up with. The state catches up on letting go.
	//
	// Each frame writes two things only, the card's transform and the Skip
	// stamp's opacity, so nothing inside the card is restyled or repainted:
	// an inherited custom property for the stamp used to restyle every element
	// in the card, every frame, and that is what a phone dropped frames on.
	const THROW = 110;
	let startX = 0;
	let lastX = 0;
	let frame = 0;
	let held: HTMLElement | null = null;
	let skipMark: HTMLElement | null = null;

	function down(e: PointerEvent) {
		if (e.button !== 0 || (e.target as HTMLElement).closest('a, button')) return;
		held = e.currentTarget as HTMLElement;
		skipMark = held.querySelector('.stamp.skip');
		dragging = true;
		startX = lastX = e.clientX;
		held.setPointerCapture(e.pointerId);
	}

	function move_(e: PointerEvent) {
		if (!dragging) return;
		lastX = e.clientX;
		frame ||= requestAnimationFrame(() => {
			frame = 0;
			if (!dragging || !held) return;
			const dx = lastX - startX;
			held.style.transform = `translateX(${dx}px) rotate(${dx / 22}deg)`;
			if (skipMark) {
				const pull = Math.min(1, Math.abs(dx) / THROW);
				skipMark.style.opacity = String(Math.max(0, (pull - 0.2) * 1.25));
			}
		});
	}

	function up() {
		if (!dragging) return;
		dragging = false;
		cancelAnimationFrame(frame);
		frame = 0;
		const moved = lastX - startX;
		const card = held;
		held = null;
		skipMark?.style.removeProperty('opacity');
		skipMark = null;
		if (Math.abs(moved) > THROW) {
			skip(moved < 0 ? -1 : 1, `translateX(${moved}px) rotate(${moved / 22}deg)`);
		} else {
			drag = 0;
			// Back to where the page has it: the transform it drew is the same
			// as before the drag, so it would not write it again.
			if (card) card.style.transform = placed(0);
		}
	}

	/*
	 * On a touch screen the browser moves the card, not this page. A sideways
	 * scroller lies over the pile and snaps to the middle or to either side,
	 * and the top card's slide and tilt are animations on that scroller's
	 * position (`animation-timeline`), which the compositor runs as the finger
	 * moves. Moving the card from a script cost a phone a style, paint and
	 * commit pass every frame, more than a 90 or 120 Hz screen has to give.
	 * Ending on a side is a skip. A mouse still drags the card (`down` and on),
	 * as does any browser without scroll-driven animations.
	 */
	const swipeable =
		typeof CSS !== 'undefined' &&
		CSS.supports('timeline-scope', '--a') &&
		CSS.supports('animation-timeline', '--a') &&
		matchMedia('(pointer: coarse)').matches;
	let swiper: HTMLElement | null = null;

	function centre(el: HTMLElement) {
		el.scrollTo({ left: (el.scrollWidth - el.clientWidth) / 2, behavior: 'instant' });
	}

	function swipe(el: HTMLElement) {
		swiper = el;
		centre(el);
		const settled = () => {
			const end = el.scrollWidth - el.clientWidth;
			const side = el.scrollLeft <= 2 ? 1 : el.scrollLeft >= end - 2 ? -1 : 0;
			if (!side) return;
			// Where `@keyframes swipe` left it, so its flight carries on from there.
			if (card) skip(side, `translateX(${side * 60}%) rotate(${side * 10}deg)`);
			else centre(el);
		};
		// `scrollend` is not sent every time (not for a card partly above the
		// screen, for one), so a pause in the scrolling with no finger down
		// settles it too. Settling twice does nothing: the first skip brings the
		// scroller back to the middle (`send`).
		let touching = false;
		let pause = 0;
		const later = () => {
			clearTimeout(pause);
			pause = window.setTimeout(() => !touching && settled(), 140);
		};
		const down = () => (touching = true);
		const lifted = () => {
			touching = false;
			later();
		};
		const resized = new ResizeObserver(() => centre(el));
		resized.observe(el);
		el.addEventListener('scrollend', settled);
		el.addEventListener('scroll', later, { passive: true });
		el.addEventListener('touchstart', down, { passive: true });
		el.addEventListener('touchend', lifted);
		el.addEventListener('touchcancel', lifted);
		return {
			destroy() {
				clearTimeout(pause);
				resized.disconnect();
				el.removeEventListener('scrollend', settled);
				el.removeEventListener('scroll', later);
				el.removeEventListener('touchstart', down);
				el.removeEventListener('touchend', lifted);
				el.removeEventListener('touchcancel', lifted);
				if (swiper === el) swiper = null;
			}
		};
	}

	/** The scroller lies over the card, so a tap goes on to what is under it. */
	function tapThrough(e: MouseEvent) {
		const el = e.currentTarget as HTMLElement;
		el.style.pointerEvents = 'none';
		const under = document.elementFromPoint(e.clientX, e.clientY);
		el.style.pointerEvents = '';
		(under?.closest('a, button') as HTMLElement | null)?.click();
	}

	/** Where a card in the pile sits: the top one follows the hand. */
	function placed(depth: number) {
		if (depth > 0) return `translateY(${depth * 14}px) scale(${1 - depth * 0.05})`;
		return `translateX(${drag}px) rotate(${drag / 22}deg)`;
	}

	/** Where a card on its way out is: holding for its stamp, then gone. */
	function away(f: Flyer) {
		if (!f.flying) return f.from ?? (f.stamp ? 'scale(1.02)' : 'none');
		if (f.dir === 0) return 'translateY(-115%) scale(0.92)';
		return `translateX(${f.dir * 125}%) translateY(-4%) rotate(${f.dir * 12}deg)`;
	}

	const year = (d: string | null) => (d ? d.slice(0, 4) : null);

	function facts(it: LibraryItem): string {
		const bits = [kindLabel(it)];
		const y = year(it.release_date);
		if (y) bits.push(y);
		if (it.entry) bits.push(statusLabel(it.entry.status, it.kind));
		return bits.join(' · ');
	}
</script>

<svelte:head>
	<title>{pageTitle('Rate')}</title>
</svelte:head>

<svelte:window onkeydown={onKey} />

{#snippet face(it: LibraryItem)}
	{#if isReading(it.kind)}
		<div class="bound">
			<BookCover card first src={img(it.poster_path, 'w342')} name={it.name} />
		</div>
	{:else if it.poster_path}
		<img class="poster" src={img(it.poster_path, 'w342')} alt="" draggable="false" />
	{:else}
		<span class="nameplate">{it.name}</span>
	{/if}
{/snippet}

<div class="page">
	<PhoneHead title="Rate your library" back="/" />
	<div class="page-head">
		<h1>Rate your library</h1>
		<div class="chips" role="group" aria-label="Which titles">
			<button
				class="chip"
				class:on={scope === 'finished'}
				aria-pressed={scope === 'finished'}
				onclick={() => deal('finished')}>Finished</button
			>
			<button
				class="chip"
				class:on={scope === 'all'}
				aria-pressed={scope === 'all'}
				onclick={() => deal('all')}>Everything</button
			>
		</div>
	</div>

	{#if failed}
		<LoadFailed {failed} onretry={load} />
	{:else if !items}
		<Spinner label="Dealing your library" />
	{:else if !card && !flying.length}
		<Empty
			art="done"
			title={rated ? 'All rated' : 'Nothing to rate'}
			hint={(rated ? `${rated} rated. ` : '') +
				(scope === 'finished'
					? 'Every title you finished has a rating.'
					: 'Every title in your library has a rating.')}
		>
			{#if steps.length}
				<button class="btn" onclick={() => undo()}><Icon name="undo" size={15} /> Undo</button>
			{/if}
			<a class="btn primary" href="/library">Back to Library</a>
		</Empty>
	{:else}
		<div class="layout">
			<aside class="panel tally">
				<strong>{rated} of {dealt} rated</strong>
				<span class="progress" aria-hidden="true">
					<i style:width="{dealt ? ((dealt - left) / dealt) * 100 : 0}%"></i>
				</span>
				<span class="faint togo">{left} to go</span>
			</aside>

			<div class="deck">
				<div class="table" class:swiping={swipeable}>
					{#each [...pile].reverse() as it (it.id)}
						{@const depth = pile.indexOf(it)}
						<article
							class="card"
							class:top={depth === 0}
							class:dragging={depth === 0 && dragging}
							class:back={depth === 0 && returning !== null}
							style:--from={returning ?? 1}
							style:transform={placed(depth)}
							style:z-index={10 - depth}
							style:--tint={it.accent.shade}
							aria-hidden={depth > 0}
							onpointerdown={depth === 0 ? down : undefined}
							onpointermove={depth === 0 ? move_ : undefined}
							onpointerup={depth === 0 ? up : undefined}
							onpointercancel={depth === 0 ? up : undefined}
						>
							{@render face(it)}
							{#if depth === 0}
								<span class="stamp skip" aria-hidden="true">Skip</span>
							{/if}
						</article>
					{/each}
					{#each flying as f (f.key)}
						<article
							class="card flyer"
							class:gone={f.flying}
							style:transform={away(f)}
							style:--tint={f.item.accent.shade}
							aria-hidden="true"
						>
							{@render face(f.item)}
							{#if f.stamp}
								<span class="stamp">
									{#if f.stars !== null}<Stars value={f.stars} size={34} />{:else}{f.stamp}{/if}
								</span>
							{/if}
						</article>
					{/each}
					{#if swipeable}
						<!-- Only for the finger: the card's link and the buttons below are
				     reached by keyboard and screen readers as they are. -->
						<div class="swipe" aria-hidden="true" use:swipe onclick={tapThrough}>
							<div class="lane"><i></i><i></i><i></i></div>
						</div>
					{/if}
				</div>

				{#if card}
					<div class="about">
						<h2><a href={titleHref(card)}>{card.name}</a></h2>
						<p class="facts">
							{facts(card)}{#if card.kind === 'tv' && card.total_episodes}
								· {card.watched_episodes} of {card.total_episodes} episodes{:else if isReading(card.kind) && card.watched_episodes}
								· {card.watched_episodes}{card.total_episodes ? ` of ${card.total_episodes}` : ''}
								{stepWord(card.kind, byPage(card))}s{/if}
						</p>
						<div class="scores">
							{#if scores[card.id] === 'loading' && !shown(card).length}
								<span class="faint">Finding scores…</span>
							{:else if shown(card).length}
								<Scores scores={shown(card)} />
							{:else}
								<span class="faint">No scores yet</span>
							{/if}
						</div>
					</div>

					{#if slide}
						<div class="typed">
							<ScoreSlider {format} autofocus reset={card.id} onsubmit={(v) => rate(v)} />
						</div>
					{:else if format === 'star5'}
						<div class="filled">
							<StarPicker
								halves={settings.current.halfStars}
								size={44}
								reset={card.id}
								onpick={(stars) => rate(fromDisplay(stars, format) ?? 0)}
							/>
						</div>
					{:else}
						<div class="choices" role="group" aria-label="Your rating">
							{#each options as option, i (option)}
								<button
									class="choice"
									title={i < 10 ? `Key ${i === 9 ? 0 : i + 1}` : undefined}
									onclick={() => rate(fromDisplay(option, format) ?? 0)}
								>
									{formatScore(fromDisplay(option, format), format)}
								</button>
							{/each}
						</div>
					{/if}
				{/if}

				<div class="moves">
					<button class="btn" onclick={() => undo()} disabled={!steps.length}>
						<Icon name="chevron-left" size={16} /> Undo
					</button>
					<button class="btn" disabled={!card} onclick={() => skip(-1)}>Skip</button>
					<button
						class="btn icon"
						bind:this={fixButton}
						disabled={!card}
						aria-label="Fix this title"
						title="Fix this title"
						aria-haspopup="menu"
						onclick={fixes}
					>
						<Icon name="more" size={18} />
					</button>
				</div>
			</div>

			<aside class="panel keys">
				<h2>Keys</h2>
				<dl>
					{#if !slide}
						<div>
							<dt><kbd>1 to 0</kbd></dt>
							<dd>Rate</dd>
						</div>
					{/if}
					<div>
						<dt><kbd>←</kbd> <kbd>→</kbd></dt>
						<dd>Skip</dd>
					</div>
					<div>
						<dt><kbd>Z</kbd></dt>
						<dd>Undo</dd>
					</div>
					<div>
						<dt><kbd>S</kbd></dt>
						<dd>Another status</dd>
					</div>
					<div>
						<dt><kbd>Delete</kbd></dt>
						<dd>Remove from library</dd>
					</div>
				</dl>
			</aside>
		</div>
	{/if}
</div>

<style>
	/* A card dragged past the edge never widens the page: a wider page moves
	   everything on it, every frame of the drag. */
	.page {
		overflow-x: clip;
	}

	.page-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		margin-bottom: 28px;
	}

	.page-head h1 {
		font-size: 2.5rem;
		font-weight: 700;
	}

	/* The deck in the middle, how far along on its left, the keys on its right. */
	.layout {
		display: grid;
		gap: 20px;
	}

	.deck {
		min-width: 0;
		max-width: 600px;
		width: 100%;
		margin-inline: auto;
	}

	.panel {
		padding: 16px;
		border: 1px solid var(--line);
		border-radius: 20px;
		background: var(--bg-elev);
	}

	/* Under the deck on anything narrower: a line and its bar. */
	.tally {
		order: 2;
		display: grid;
		grid-template-columns: 1fr auto;
		align-items: baseline;
		gap: 8px;
		max-width: 600px;
		width: 100%;
		margin-inline: auto;
		padding: 0;
		border: 0;
		background: none;
		font-size: 0.875rem;
	}

	.tally .progress {
		order: 3;
		grid-column: 1 / -1;
	}

	.togo {
		font-size: 0.8125rem;
	}

	.keys {
		display: none;
	}

	@media (min-width: 1100px) {
		.layout {
			grid-template-columns: 280px minmax(0, 1fr) 280px;
			gap: 40px;
			align-items: start;
		}

		.tally {
			order: 0;
			display: grid;
			grid-template-columns: 1fr;
			gap: 10px;
			margin-top: 20px;
			padding: 16px;
			border: 1px solid var(--line);
			background: var(--bg-elev);
			font-size: 1rem;
		}

		.tally .progress {
			order: 0;
		}

		.keys {
			display: block;
			margin-top: 20px;
		}
	}

	.keys h2 {
		margin-bottom: 10px;
		font-size: 1rem;
		font-weight: 700;
	}

	.keys dl {
		display: grid;
		gap: 12px;
		margin: 0;
	}

	.keys dl div {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		font-size: 0.8125rem;
	}

	.keys dd {
		margin: 0;
		color: var(--text-dim);
	}

	.keys kbd {
		display: inline-block;
		padding: 3px 8px;
		border-radius: 7px;
		background: var(--bg-elev-2);
		font-family: inherit;
		font-size: 0.75rem;
		font-weight: 600;
	}

	.progress {
		display: block;
		height: 6px;
		border-radius: var(--radius-pill);
		background: var(--bg-elev-2);
		overflow: hidden;
	}

	.progress i {
		display: block;
		height: 100%;
		background: var(--accent);
		transition: width 340ms var(--ease);
	}

	/* The pile: cards on top of each other, the top one in hand. */
	/* Tall enough for the card, short enough that the scores below it are
	   always on screen: the deck is never scrolled to be used. */
	/* The cards under the top one sit up to two places lower (`placed`), so
	   the pile keeps that much room under it for the stars and buttons. */
	/* 480 is what stands around the pile on a computer, measured: with 420
	   Undo and Skip were under the screen's edge at 800 px tall. */
	/* A poster's shape, so its width follows the height the screen leaves. */
	.table {
		position: relative;
		height: clamp(240px, calc(100dvh - 500px), 420px);
		aspect-ratio: 2 / 3;
		margin: 0 auto 40px;
	}

	.card {
		position: absolute;
		inset: 0;
		overflow: hidden;
		border-radius: 20px;
		border: 1px solid var(--line);
		/* Solid: the cards are stacked, and the next one must never read
		   through the one on top. */
		background: color-mix(in srgb, var(--tint, var(--bg-float)) 55%, var(--bg-float));
		box-shadow: var(--shadow-3);
		touch-action: pan-y;
		user-select: none;
		transform-origin: 50% 90%;
		/* Each card is its own layer, so moving one never repaints it. */
		will-change: transform;
		transition:
			transform 340ms cubic-bezier(0.2, 0.8, 0.2, 1),
			opacity 340ms ease;
	}

	/* Under dark words on a light theme, only a hint of the poster's shade. */
	:global(:root[data-tone='light']) .card {
		background: color-mix(in srgb, var(--tint, var(--bg-float)) 14%, var(--bg-float));
	}

	.card {
		animation: join 260ms ease-out backwards;
	}

	.card.top {
		cursor: grab;
	}

	/* Brought back by Undo: in from the side it went. */
	.card.back {
		animation: return 360ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
	}

	.card:not(.top) {
		pointer-events: none;
	}

	/* The shadow stays as it is: changing it repaints the whole card at the
	   moment the finger lands, which is the first frame of the drag stuttering. */
	.card.dragging {
		cursor: grabbing;
		transition: none;
	}

	.card.gone {
		opacity: 0;
	}

	/* A card on its way out sits over the pile and goes where it was sent;
	   it was already drawn, so it does not fade in. */
	.card.flyer {
		z-index: 20;
		pointer-events: none;
		animation: none;
	}

	/* A card new to the pile fades in where it lies: only opacity, so it never
	   fights the move that puts it there. */
	@keyframes join {
		from {
			opacity: 0;
		}
	}

	@keyframes return {
		from {
			opacity: 0;
			transform: translateX(calc(var(--from) * 110%)) rotate(calc(var(--from) * 10deg));
		}
	}

	.poster {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
		pointer-events: none;
	}

	/* A book stands whole on the card, on its own shade. */
	.bound {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
		grid-template-columns: 74%;
		justify-content: center;
		pointer-events: none;
	}

	/* No poster: the name on the card's own shade. */
	.nameplate {
		position: absolute;
		inset: auto 0 0;
		padding: 16px;
		font-size: 1.5rem;
		font-weight: 700;
		line-height: 1.15;
	}

	.about {
		display: grid;
		justify-items: center;
		gap: 4px;
		margin-bottom: 16px;
		text-align: center;
	}

	.about h2 {
		font-size: 1.5rem;
		font-weight: 700;
	}

	.about h2 a {
		color: inherit;
		text-decoration: none;
	}

	.about h2 a:hover {
		text-decoration: underline;
		text-underline-offset: 4px;
	}

	.facts {
		font-size: 0.875rem;
		color: var(--text-dim);
	}

	.scores {
		min-height: 24px;
		font-size: 0.8125rem;
	}

	/* The score just given, stamped across the card it was given to, which
	   then carries it away. */
	.stamp {
		position: absolute;
		z-index: 20;
		top: 50%;
		left: 50%;
		padding: 10px 26px;
		border-radius: var(--radius);
		border: 3px solid var(--accent);
		color: var(--accent);
		background: color-mix(in srgb, var(--bg) 82%, transparent);
		font-family: var(--font-display);
		font-size: 2.6rem;
		font-weight: 800;
		line-height: 1.1;
		white-space: nowrap;
		pointer-events: none;
		transform: translate(-50%, -50%) rotate(-6deg);
		box-shadow: var(--shadow-3);
		animation: stamp 240ms cubic-bezier(0.3, 1.5, 0.5, 1) backwards;
	}

	@keyframes stamp {
		from {
			opacity: 0;
			transform: translate(-50%, -50%) rotate(-6deg) scale(1.7);
		}
	}

	/* While a card is dragged, the side it would go says so, as far as the
	   drag has gone (its opacity, set as it moves). On its own layer, so the
	   fade is the compositor's and never repaints the card. */
	.stamp.skip {
		opacity: 0;
		will-change: opacity;
		transition: none;
		top: 22px;
		left: 22px;
		padding: 6px 16px;
		border-color: var(--text-dim);
		color: var(--text-dim);
		font-size: 1.4rem;
		transform: rotate(-8deg);
		box-shadow: none;
		animation: none;
	}

	/* The scroller over the pile (`swipe`). Its lane is a side, the card's
	   width, and a side: 0.6 of the card each, so letting go past 0.3 of the
	   card, about the width of the old throw line, ends on a side. */
	.table.swiping {
		timeline-scope: --swipe;
	}

	.swipe {
		position: absolute;
		inset: 0;
		z-index: 30;
		overflow-x: scroll;
		overflow-y: hidden;
		scroll-snap-type: x mandatory;
		scroll-timeline: --swipe x;
		overscroll-behavior-x: contain;
		scrollbar-width: none;
	}

	.swipe::-webkit-scrollbar {
		display: none;
	}

	.lane {
		display: flex;
		width: 220%;
		height: 100%;
	}

	.lane i {
		flex: none;
		width: calc(100% * 0.6 / 2.2);
		scroll-snap-align: start;
	}

	.lane i:nth-child(2) {
		width: calc(100% / 2.2);
	}

	.lane i:last-child {
		scroll-snap-align: end;
	}

	/* The top card follows the scroller one to one: `translate` and `rotate`,
	   which add to the `transform` the pile and the stamps use. */
	.swiping .card.top {
		animation:
			join 260ms ease-out backwards,
			swipe linear both;
		animation-timeline: auto, --swipe;
	}

	.swiping .card.top.back {
		animation:
			return 360ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards,
			swipe linear both;
		animation-timeline: auto, --swipe;
	}

	.swiping .card.top .stamp.skip {
		animation: skip-mark linear both;
		animation-timeline: --swipe;
	}

	/* The finger to the right is the scroller at its start. */
	@keyframes swipe {
		from {
			translate: 60% 0;
			rotate: 10deg;
		}
		50% {
			translate: 0 0;
			rotate: 0deg;
		}
		to {
			translate: -60% 0;
			rotate: -10deg;
		}
	}

	/* Fading in as the old throw line nears, from either side. */
	@keyframes skip-mark {
		0%,
		26% {
			opacity: 1;
		}
		45%,
		55% {
			opacity: 0;
		}
		74%,
		100% {
			opacity: 1;
		}
	}

	.typed {
		margin-bottom: 14px;
	}

	/* One row of squares, a number each. */
	.choices {
		display: flex;
		justify-content: center;
		gap: 8px;
		margin-bottom: 18px;
	}

	.choice {
		flex: 0 1 52px;
		min-width: 0;
		height: 52px;
		padding: 0;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--bg-elev);
		color: var(--text-dim);
		font-size: 1.0625rem;
		font-weight: 500;
		cursor: pointer;
		transition:
			background var(--fast) var(--ease),
			transform var(--fast) var(--ease);
	}

	.choice:hover,
	.choice:focus-visible {
		background: var(--fill, var(--accent));
		border-color: transparent;
		color: #fff;
		font-weight: 700;
	}

	.choice:active {
		transform: scale(0.95);
	}

	.filled {
		display: flex;
		justify-content: center;
		margin-bottom: 14px;
	}

	.moves {
		display: flex;
		justify-content: center;
		gap: 10px;
	}

	.moves .btn:not(.icon) {
		min-width: 120px;
		justify-content: center;
	}

	/* A phone: what stands around the pile (the head, the chips, the name,
	   the score, Undo and Skip, the tabs) is about 520 px, measured
	   2026-12-21 at 844 tall. With the slider the tally is a short scroll
	   away; Undo and Skip stay above the tabs. */
	@media (max-width: 760px) {
		.page-head {
			margin-bottom: 12px;
		}

		.page-head h1 {
			display: none;
		}

		.table {
			height: clamp(220px, calc(100dvh - 520px), 330px);
			margin-bottom: 36px;
		}

		.about h2 {
			font-size: 1.375rem;
		}

		.choices {
			gap: 5px;
		}

		.choice {
			flex: 1 1 0;
			height: 42px;
			border-radius: 11px;
			font-size: 0.875rem;
		}

		.moves .btn:not(.icon) {
			flex: 1;
			min-width: 0;
		}

		.stamp {
			font-size: 2rem;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.card,
		.progress i {
			transition: none;
		}

		.card,
		.card.back,
		.stamp {
			animation: none;
		}

		/* Still under the finger: following it is not an effect. */
		.swiping .card.top,
		.swiping .card.top.back {
			animation: swipe linear both;
			animation-timeline: --swipe;
		}
	}
</style>
