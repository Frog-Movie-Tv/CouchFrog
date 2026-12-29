<script lang="ts">
	/**
	 * Home's hero: a strip of posters that drifts by, with the name, one line
	 * and one button of the title in the middle, and its backdrop behind it
	 * all. Events, what is next, what airs this week, recommendations and
	 * what is trending go round together (`home-slides.ts`). `carousel.ts`
	 * says where the cards stand and `carousel-gl.ts` draws them.
	 */
	import { goto } from '$app/navigation';
	import { addAs, addFrom, seenIt } from '#lib/add';
	import { api, img } from '#lib/api';
	import {
		archPoint,
		archRadius,
		away,
		cardPoint,
		cardWidth,
		drift,
		GAP,
		inView,
		landed,
		onCard,
		OPENING,
		OPENING_S,
		TALL,
		wrap,
		type Point
	} from '#lib/carousel';
	import { createStrip, face, HIGH, WIDE, type Card, type Strip } from '#lib/carousel-gl';
	import { clockParts, isOut, opening as opens, label, pad, shouldCelebrate } from '#lib/events';
	import { clockTime, plural, relativeDate, year } from '#lib/format';
	import { keepOrder, posterPath, type Slide } from '#lib/home-slides';
	import { contextMenu, menu, type MenuSource } from '#lib/menu.svelte';
	import { nextEntry } from '#lib/menus';
	import { opening } from '#lib/opening.svelte';
	import { personName } from '#lib/people.svelte';
	import type { HeroStyle } from '#lib/settings.svelte';
	import { episodeWords, firstMoment } from '#lib/thisweek';
	import { titleHref } from '#lib/titles';
	import { toasts } from '#lib/toast.svelte';
	import type { EventSummary, HomeRecommendation, LibraryItem, UpNextEntry } from '#lib/types';
	import { untrack } from 'svelte';
	import Confetti from './Confetti.svelte';
	import Icon from './Icon.svelte';

	interface Props {
		slides: Slide[];
		style: HeroStyle;
		menuOf: (item: LibraryItem) => MenuSource;
		menuOfNext: (entry: UpNextEntry) => MenuSource;
		/** The next episode, watched. */
		ontick: (entry: UpNextEntry) => void | Promise<void>;
		/** An event hidden here: it leaves at once. */
		onhide: (slug: string) => void;
		/** A recommendation answered here. */
		onanswered: (id: number) => void;
		/** A trending title added here. */
		onadded: (titleId: number) => void;
		/** Something changed that Home should read again. */
		onchanged: () => void;
	}

	let { slides, style, menuOf, menuOfNext, ontick, onhide, onanswered, onadded, onchanged }: Props =
		$props();

	const clamp = (v: number, low: number, high: number) => Math.min(high, Math.max(low, v));

	// --- the strip ----------------------------------------------------------
	/** What goes round, each in the place it had when Home was last read. */
	let ring = $state.raw<Slide[]>([]);
	/** The one in the middle, whose words can be read and pressed. */
	let near = $state(0);
	const middle = $derived(ring[near] as Slide | undefined);

	let hero: HTMLElement | undefined = $state();
	let canvas: HTMLCanvasElement | undefined = $state();
	let slot: HTMLElement | undefined = $state();
	const backs: HTMLImageElement[] = $state([]);
	const words: HTMLElement[] = $state([]);
	const buttons: HTMLElement[] = $state([]);
	const cards: HTMLImageElement[] = $state([]);

	/** No WebGL2 here, or the browser took it back: the cards lie flat. */
	let flat = $state(false);
	let strip: Strip | null = null;

	// Where the strip is, in cards, and how it moves. Plain numbers: they
	// change every frame, and nothing but `frame` reads them.
	let at = 0;
	let speed = 0;
	let target: number | null = null;
	let drive = 0;
	let size = { wide: 0, tall: 0, card: 1, x: 0, y: 0 };
	/** Counts what else changes the picture, so a strip that stands still is
	 *  not drawn again. */
	let version = 0;
	let drawn = '';

	const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
	let paused = $state(false);
	/** The keyboard is in the hero. */
	let focused = $state(false);
	/** The card under the pointer, and how far from the middle it stands. */
	let over = $state.raw<{ slide: Slide; d: number } | null>(null);
	const pointer = { x: 0, y: 0, in: false };
	let tip: HTMLElement | undefined = $state();
	const tipAt = () => `translate(${pointer.x + 16}px, ${pointer.y + 18}px)`;

	$effect.pre(() => {
		const now = slides;
		untrack(() => {
			// Others came or went: the one it stands at, or is on its way to,
			// keeps its place.
			const goal = Math.round(target ?? at);
			const was = ring.length ? wrap(goal, ring.length) : 0;
			const key = ring[was]?.key;
			ring = keepOrder(ring, now);
			const same = ring.findIndex((s) => s.key === key);
			const place = same >= 0 ? same : Math.max(0, Math.min(was, ring.length - 1));
			at = same >= 0 ? place + (at - goal) : place;
			target = target === null ? null : place;
			near = ring.length ? wrap(Math.round(at), ring.length) : 0;
			version++;
		});
	});

	function go(to: number) {
		if (ring.length < 2) return;
		if (!still) return void (target = to);
		at = to;
	}

	/** From where it is going, so three quick presses are three titles. */
	const step = (by: number) => go(Math.round(target ?? at) + by);

	const point = (d: number, sx: number, sy: number): Point => {
		const [x, y] = cardPoint(d, sx, sy, size.card);
		return [size.x + x, size.y + y];
	};

	function measure() {
		if (!hero || !slot || !canvas) return;
		const room = slot.getBoundingClientRect();
		const top = hero.getBoundingClientRect().top;
		const wide = hero.clientWidth;
		const tall = opening.stage === 'done' ? hero.clientHeight : innerHeight;
		size = {
			wide,
			tall,
			card: cardWidth(wide, room.height),
			x: wide / 2,
			y: room.top - top + room.height / 2
		};
		strip?.resize(wide, tall);
		version++;
		// A canvas given a size is wiped: drawn again now, not a frame later.
		if (ring.length) strip?.draw(standing(shownAt));
	}

	function cardAt(x: number, y: number) {
		for (const [i, d] of inView(at, ring.length, size.card, size.wide)) {
			if (onCard(x - size.x, y - size.y, d, size.card)) return { slide: ring[i], d };
		}
		return null;
	}

	/** What the pointer is on, as cards also pass under one that rests. */
	function look() {
		const hit =
			pointer.in && !drag?.far && opening.stage === 'done' ? cardAt(pointer.x, pointer.y) : null;
		if (hit?.slide !== over?.slide || hit?.d !== over?.d) over = hit;
	}

	// --- pictures -----------------------------------------------------------
	/** On its card. */
	const poster = (s: Slide) => img(posterPath(s), 'w500');
	/** Behind the hero: its address, and at which widths it comes. It is dimmed
	 *  and behind the cards, so a phone takes the smaller one (`sizes`). */
	function behind(s: Slide): { src: string | null; srcset?: string } {
		const { backdrop_path: wide, poster_path: tall } = s.item;
		const path = style === 'poster' ? (tall ?? wide) : (wide ?? tall);
		if (path === tall) return { src: img(path, 'w780') };
		return {
			src: img(path, 'w1280'),
			srcset: `${img(path, 'w780')} 780w, ${img(path, 'w1280')} 1280w`
		};
	}

	/** The backdrops asked for: the middle title's and its neighbours', as the
	 *  strip comes to them. All eight at once held the posters back. */
	let asked = $state.raw<Record<string, true>>({});
	$effect(() => {
		const keys = [-1, 0, 1].flatMap((by) => ring[wrap(near + by, ring.length)]?.key ?? []);
		untrack(() => {
			if (keys.some((key) => !asked[key]))
				asked = { ...asked, ...Object.fromEntries(keys.map((key) => [key, true])) };
		});
	});

	const faces: Record<string, HTMLCanvasElement> = {};
	const pictureKey = (s: Slide) => `${s.key} ${poster(s)}`;

	/** A title with no picture is a card in its own colour, with its name. */
	function plainFace(s: Slide): HTMLCanvasElement {
		const plain = document.createElement('canvas');
		plain.width = WIDE;
		plain.height = HIGH;
		const ctx = plain.getContext('2d');
		if (!ctx) return plain;
		ctx.fillStyle = s.item.accent.shade;
		ctx.fillRect(0, 0, WIDE, HIGH);
		ctx.fillStyle = '#fff';
		ctx.font = "400 72px 'League Gothic', sans-serif";
		ctx.textAlign = 'center';
		ctx.fillText(s.item.name, WIDE / 2, HIGH / 2, WIDE - 60);
		return plain;
	}

	/** Once per picture: the ring and the opening both ask for it. */
	const loading: Record<string, Promise<void>> = {};
	const load = (s: Slide) => (loading[pictureKey(s)] ??= fetched(s));

	async function fetched(s: Slide) {
		const key = pictureKey(s);
		const src = poster(s);
		let made: HTMLCanvasElement | null = null;
		if (src) {
			const image = new Image();
			// The opening waits for these, so they go before the rows' pictures.
			image.fetchPriority = 'high';
			image.src = src;
			made = await image.decode().then(
				() => face(image),
				() => null
			);
		}
		faces[key] = made ?? plainFace(s);
		show(s);
	}

	/** Puts a picture that is there on its card. */
	function show(s: Slide) {
		const key = pictureKey(s);
		const picture = faces[key];
		if (!picture || !ring.some((r) => r.key === s.key)) return;
		if (strip && !strip.has(key)) strip.picture(key, picture);
		version++;
	}

	$effect(() => {
		const now = ring;
		strip?.keep(now.map(pictureKey));
		for (const s of now) {
			if (faces[pictureKey(s)]) show(s);
			else void load(s);
		}
	});

	// --- moving -------------------------------------------------------------
	function move(dt: number) {
		if (drag) return;
		if (target !== null) {
			// A spring to the title asked for.
			speed += ((target - at) * 42 - speed * 13) * dt;
			if (Math.abs(target - at) < 0.0006 && Math.abs(speed) < 0.004) {
				at = target;
				speed = 0;
				target = null;
				drive = 0;
				resting = 1.5;
			}
		} else {
			resting = Math.max(0, resting - dt);
			const rest = still || paused || focused || resting > 0 || ring.length < 2 || !!menu.open;
			drive += ((rest ? 0 : over ? 0.4 : 1) - drive) * Math.min(1, dt * 3);
			speed = drive < 0.001 ? 0 : drive * drift(at);
		}
		at += speed * dt;
	}
	/** Seconds it stays with a title that was gone to. */
	let resting = 0;

	/** Words and pictures follow the strip. */
	function follow() {
		const count = ring.length;
		const base = Math.floor(at);
		const part = at - base;
		const from = wrap(base, count);
		const to = wrap(base + 1, count);
		near = wrap(Math.round(at), count);
		for (let i = 0; i < count; i++) {
			const d = away(i, at, count);
			const back = backs[i];
			if (back) {
				back.style.opacity = i === from ? '1' : i === to ? `${part * part * (3 - 2 * part)}` : '0';
				back.style.zIndex = i === to && to !== from ? '1' : '0';
				back.style.transform = `translate3d(${d * 6}%, 0, 0) scale(${1.04 + Math.abs(d) * 0.05})`;
			}
			const seen = clamp(2.2 - Math.abs(d) * 4.4, 0, 1);
			for (const el of [words[i], buttons[i]]) {
				if (!el) continue;
				el.style.opacity = `${seen}`;
				el.style.visibility = seen ? 'visible' : 'hidden';
			}
			if (words[i] && !still)
				words[i].style.transform = `translate3d(${d * size.wide * 0.05}px, 0, 0)`;
		}
	}

	/** The cards as they stand now, for the canvas. */
	function standing(t: number): Card[] {
		const early = opening.stage !== 'done';
		const count = ring.length;
		// On the arch there are eight, whatever goes round.
		const places: [number, number][] =
			early && count > 1
				? Array.from({ length: 8 }, (_, k) => [wrap(k - 4, count), k - 4])
				: inView(at, count, size.card, size.wide);
		return places.map(([i, d]) => {
			const down = early ? landed(d, t) : 1;
			const lit = over && over.slide === ring[i] && over.d === d;
			return {
				key: pictureKey(ring[i]),
				light: lit ? 1.08 : 1 - 0.4 * Math.min(1, Math.abs(d)) * down,
				at: (sx, sy) => {
					const b = point(d, sx, sy);
					if (down === 1) return b;
					const a = archPoint(d, sx, sy, t, size.wide, size.tall);
					return [a[0] + (b[0] - a[0]) * down, a[1] + (b[1] - a[1]) * down];
				}
			};
		});
	}

	/** Without WebGL2: the same places, for plain pictures. */
	function layFlat() {
		ring.forEach((_, i) => {
			const d = away(i, at, ring.length);
			const [left, y] = point(d, -0.5, 0);
			const [right] = point(d, 0.5, 0);
			const card = cards[i];
			if (!card) return;
			const scale = Math.max(0, right - left) / size.card;
			card.style.width = `${size.card}px`;
			card.style.transform = `translate(${left}px, ${y - (size.card * TALL * scale) / 2}px) scale(${scale})`;
			card.style.filter = `brightness(${1 - 0.4 * Math.min(1, Math.abs(d))})`;
		});
	}

	let last = 0;
	let onScreen = true;
	/** How far the opening had played at the last frame. */
	let shownAt = 0;

	function frame(time: number) {
		const dt = clamp((time - last) / 1000, 0, 0.04);
		last = time;
		if (!onScreen || !ring.length) return;
		let t = 0;
		if (opening.stage === 'done') {
			move(dt);
			look();
		} else t = play(time);
		shownAt = t;
		const now = `${at} ${t} ${version} ${over?.d}`;
		if (now === drawn) return;
		drawn = now;
		if (flat) layFlat();
		else strip?.draw(standing(t));
		follow();
	}

	$effect(() => {
		if (hero && canvas) return untrack(() => run(hero!, canvas!));
	});

	/** From the hero being there until it goes. Set up once: a canvas whose
	 *  drawing was let go cannot start again. */
	function run(box: HTMLElement, room: HTMLCanvasElement) {
		strip = createStrip(room);
		flat = !strip;
		if (flat) opening.end();
		const lost = (e: Event) => {
			e.preventDefault();
			strip = null;
			flat = true;
			opening.end();
			version++;
		};
		room.addEventListener('webglcontextlost', lost);
		measure();
		ring.forEach(show);
		const sized = new ResizeObserver(measure);
		sized.observe(box);
		// The cards have what the words and buttons leave, and those change too.
		if (slot) sized.observe(slot);
		const seen = new IntersectionObserver((e) => (onScreen = e[e.length - 1].isIntersecting));
		seen.observe(box);
		let next = requestAnimationFrame(function again(time) {
			next = requestAnimationFrame(again);
			frame(time);
		});
		return () => {
			cancelAnimationFrame(next);
			// Left in the middle of the opening: the name goes back to its corner.
			brand?.cancel();
			sized.disconnect();
			seen.disconnect();
			room.removeEventListener('webglcontextlost', lost);
			strip?.destroy();
			strip = null;
		};
	}

	// --- the opening --------------------------------------------------------
	let began = 0;

	$effect(() => {
		if (untrack(() => opening.stage) !== 'wait') return;
		const first = untrack(() => ring.slice(0, 8));
		void Promise.all([
			document.fonts.load("400 60px 'League Gothic'").catch(() => undefined),
			...first.map(load)
		]).then(begin);
	});

	/** The name stands in the middle of the arch, then goes to its corner. */
	let brand: Animation | undefined;

	function begin() {
		if (opening.stage !== 'wait' || !hero) return;
		scrollTo(0, 0);
		opening.start();
		began = 0;
		measure();
		// The bar is the layout's: only its name takes part here.
		const mark = document.querySelector<HTMLElement>('.bar .brand');
		if (!mark) return;
		const r = mark.getBoundingClientRect();
		const k = Math.min(3.4, (innerWidth * 0.5) / r.width);
		const x = innerWidth / 2 - r.left - (r.width * k) / 2;
		const y = innerHeight / 2 + archRadius(size.wide, size.tall) * 0.2 - r.top - (r.height * k) / 2;
		const mid = `translate(${x}px, ${y}px) scale(${k})`;
		brand = mark.animate(
			[
				{ transform: mid, transformOrigin: '0 0', opacity: 0 },
				{ transform: mid, transformOrigin: '0 0', opacity: 1, offset: 0.16 },
				{
					transform: mid,
					transformOrigin: '0 0',
					offset: (OPENING.rise + OPENING.wait) / OPENING_S,
					easing: 'cubic-bezier(.6,0,.2,1)'
				},
				{ transform: 'none', transformOrigin: '0 0' }
			],
			{ duration: OPENING_S * 1000 }
		);
	}

	function play(time: number): number {
		if (opening.stage === 'wait') return 0;
		began ||= time;
		const t = (time - began) / 1000;
		if (t > OPENING.rise + OPENING.wait) opening.land();
		if (t > OPENING_S) opening.end();
		return t;
	}

	// However it ends, the canvas goes back to the hero's own size.
	$effect(() => {
		if (opening.stage !== 'done') return;
		brand?.cancel();
		untrack(measure);
	});

	// Nobody has to sit through it: any press, key or scroll ends it.
	$effect(() => {
		if (opening.stage === 'done') return;
		const stop = () => opening.stage !== 'wait' && opening.end();
		const ways = ['pointerdown', 'wheel', 'keydown', 'touchmove'];
		for (const way of ways) addEventListener(way, stop, { passive: true });
		return () => ways.forEach((way) => removeEventListener(way, stop));
	});

	// --- hands --------------------------------------------------------------
	let drag: { x: number; from: number; at: number; far: boolean } | null = null;
	let dragging = $state(false);
	/** The press moved the strip: the click that ends it opens nothing. */
	let moved = false;

	/** A finger's click comes a moment after it lifts. The card under it is let
	 *  go only then: let go at once, the link had no address left to open. */
	let lifting: ReturnType<typeof setTimeout> | undefined;
	function leave(e: PointerEvent) {
		clearTimeout(lifting);
		if (e.pointerType === 'mouse') pointer.in = false;
		else lifting = setTimeout(() => (pointer.in = false), 350);
	}

	function place(e: PointerEvent) {
		clearTimeout(lifting);
		const r = hero!.getBoundingClientRect();
		Object.assign(pointer, { x: e.clientX - r.left, y: e.clientY - r.top, in: true });
		if (tip) tip.style.transform = tipAt();
	}

	function down(e: PointerEvent) {
		moved = false;
		if (e.button || opening.stage !== 'done') return;
		place(e);
		look();
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
		drag = { x: e.clientX, from: e.clientX, at: e.timeStamp, far: false };
		speed = 0;
		target = null;
	}

	function drags(e: PointerEvent) {
		place(e);
		if (!drag) return;
		if (!drag.far && Math.abs(e.clientX - drag.from) < 7) return;
		drag.far = moved = dragging = true;
		if (ring.length < 2) return;
		const by = -(e.clientX - drag.x) / (size.card * GAP);
		const took = Math.max(0.004, (e.timeStamp - drag.at) / 1000);
		at += by;
		speed = speed * 0.6 + (by / took) * 0.4;
		drag.x = e.clientX;
		drag.at = e.timeStamp;
	}

	function up(e: PointerEvent) {
		if (!drag) return;
		const was = drag;
		drag = null;
		dragging = false;
		if (e.pointerType !== 'mouse') leave(e);
		if (!was.far) return;
		// Held still before letting go: it stays, instead of flying on.
		if (e.timeStamp - was.at > 90) speed = 0;
		go(Math.round(at + clamp(speed * 0.28, -2.5, 2.5)));
		if (still) speed = 0;
	}

	let settling: ReturnType<typeof setTimeout> | undefined;
	/** Two fingers sideways on a trackpad. Up and down stays the page's. */
	function wheel(e: WheelEvent) {
		if (Math.abs(e.deltaX) <= Math.abs(e.deltaY) || ring.length < 2) return;
		e.preventDefault();
		target = null;
		speed = 0;
		drive = 0;
		resting = 0.3;
		at += e.deltaX / (size.card * GAP);
		clearTimeout(settling);
		settling = setTimeout(() => go(Math.round(at)), 90);
	}

	function keys(e: KeyboardEvent) {
		if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
		e.preventDefault();
		// A title's own link or button leaves with it, and the next key would
		// go nowhere: the hero itself keeps the keyboard.
		if ((e.target as HTMLElement).closest('.words, .buttons')) hero?.focus({ preventScroll: true });
		step(e.key === 'ArrowRight' ? 1 : -1);
	}

	// --- words --------------------------------------------------------------
	let now = $state(Date.now());
	$effect(() => {
		// In step with the clock's own second, as the event page's countdown.
		let timer: ReturnType<typeof setTimeout>;
		const tick = () => {
			// Not read back from `now`: the effect would run itself again.
			const time = Date.now();
			now = time;
			timer = setTimeout(tick, 1005 - (time % 1000));
		};
		tick();
		return () => clearTimeout(timer);
	});

	/** The moment a slide counts down to, while it is still to come. */
	function zeroOf(s: Slide): string | null {
		const zero =
			s.kind === 'event' ? s.event.zero : s.kind === 'soon' ? firstMoment(s.entry) : null;
		return zero && Date.parse(zero) > now ? zero : null;
	}

	/** The one line under a name. A countdown follows it when there is one. */
	function lineOf(s: Slide): string {
		switch (s.kind) {
			case 'event':
				return zeroOf(s) ? opens(s.event).replace(/ \d.*$/, ' in') : label(s.event, true);
			case 'soon': {
				if (zeroOf(s)) return `${episodeWords(s.entry)} in`;
				const time = clockTime(firstMoment(s.entry));
				return [episodeWords(s.entry), relativeDate(s.entry.air_date) + (time ? ` at ${time}` : '')]
					.filter(Boolean)
					.join(', ');
			}
			case 'rec':
				return `Recommended by ${personName(s.rec.from)}${s.rec.note ? `: “${s.rec.note}”` : ''}`;
			case 'featured':
				return `#${s.rank} trending this week`;
			case 'next': {
				const next = s.entry.next;
				if (!next) return String(year(s.item.release_date) ?? '');
				return next.season_number
					? `Season ${next.season_number}, episode ${next.episode_number}`
					: 'A special';
			}
		}
	}

	const clock = (zero: string) => {
		const p = clockParts(Date.parse(zero) - now);
		const time = `${pad(p.hours)}:${pad(p.minutes)}:${pad(p.seconds)}`;
		return p.days ? `${plural(p.days, 'day')} ${time}` : time;
	};
	/** Read out to the minute. */
	const spoken = (zero: string) => {
		const p = clockParts(Date.parse(zero) - now);
		return `${plural(p.days, 'day')}, ${plural(p.hours, 'hour')} and ${plural(p.minutes, 'minute')}`;
	};

	// --- what a slide offers --------------------------------------------------
	let busy = $state(false);

	async function during(work: () => unknown) {
		busy = true;
		try {
			await work();
		} catch (err) {
			toasts.error(err);
		} finally {
			busy = false;
		}
	}

	const tickLabel = (entry: UpNextEntry) =>
		nextEntry(
			{ ...entry.item, status: entry.item.entry?.status ?? null, favourite: false },
			{ next: entry.next, watched: entry.item.watched_episodes },
			() => undefined
		)?.label ?? '';

	const accept = (rec: HomeRecommendation, e: MouseEvent) => {
		const from = e.currentTarget as HTMLElement;
		return during(async () => {
			if (!rec.item.entry && !(await addFrom(rec.item, from, e, onchanged))) return;
			await api.answerRecommendation(rec.id, 'added');
			onanswered(rec.id);
		});
	};

	const decline = (rec: HomeRecommendation) =>
		during(async () => {
			await api.answerRecommendation(rec.id, 'dismissed');
			onanswered(rec.id);
			toasts.undoable(`Dismissed ${rec.item.name}`, async () => {
				await api.answerRecommendation(rec.id, null);
				onchanged();
			});
		});

	const add = (item: LibraryItem, e: MouseEvent) => {
		const from = e.currentTarget as HTMLElement;
		return during(async () => {
			if (await addFrom(item, from, e, onchanged)) onadded(item.id);
		});
	};

	const hide = (ev: EventSummary) =>
		during(async () => {
			await api.hideEvent(ev.slug);
			onhide(ev.slug);
			toasts.undoable('Hidden from Home. It stays on Events, without reminders.', async () => {
				await api.showEvent(ev.slug);
				onchanged();
			});
		});

	const hideAll = () =>
		during(async () => {
			await api.hideAllEvents(true);
			onchanged();
			toasts.undoable('Events are hidden. Settings → Home brings them back.', async () => {
				await api.hideAllEvents(false);
				onchanged();
			});
		});

	function menuFor(s: Slide | undefined): MenuSource | undefined {
		if (!s) return undefined;
		if (s.kind === 'next') return menuOfNext(s.entry);
		if (s.kind !== 'event') return menuOf(s.item);
		return {
			title: s.item.name,
			items: () => [
				{ label: 'Event page', icon: 'calendar', run: () => void goto(`/events/${s.event.slug}`) },
				{ label: 'Hide from Home', icon: 'eye-off', run: () => hide(s.event) },
				{ label: 'Hide all events', icon: 'eye-off', run: () => hideAll() }
			]
		};
	}

	// --- confetti, once per account, at zero or on the first look after ------
	let party = $state<EventSummary | null>(null);
	/** Played here already, whatever the server's copy says until it is read again. */
	const played: string[] = [];
	$effect(() => {
		if (middle?.kind !== 'event' || opening.stage !== 'done' || !isOut(middle.event, now)) return;
		const ev = middle.event;
		untrack(() => {
			if (party || played.includes(ev.slug) || !shouldCelebrate(ev, Date.now())) return;
			played.push(ev.slug);
			party = ev;
			void api.eventSeen(ev.slug).catch(() => undefined);
		});
	});
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
	class="hero"
	bind:this={hero}
	aria-roledescription={ring.length > 1 ? 'carousel' : undefined}
	aria-label="Featured"
	tabindex="-1"
	onkeydown={keys}
	onfocusin={(e) => (focused = (e.target as HTMLElement).matches(':focus-visible'))}
	onfocusout={() => (focused = false)}
>
	<div class="backs" aria-hidden="true">
		{#each ring as slide, i (slide.key)}
			{@const back = asked[slide.key] ? behind(slide) : null}
			<img
				src={back?.src}
				srcset={back?.srcset}
				sizes="(max-width: 760px) 50vw, 100vw"
				alt=""
				decoding="async"
				style:background={slide.item.accent.shade}
				bind:this={backs[i]}
			/>
		{/each}
	</div>

	<!-- The whole strip is one link, to the card under the pointer: opening in
	     a new tab and the browser's own gestures work as on any other. The
	     name below is the same link for the keyboard and a screen reader. -->
	<a
		class="stage"
		class:over={!!over}
		class:dragging
		href={over ? titleHref(over.slide.item) : undefined}
		tabindex="-1"
		aria-hidden="true"
		draggable="false"
		use:contextMenu={menuFor(over?.slide)}
		onpointerdown={down}
		onpointermove={drags}
		onpointerup={up}
		onpointercancel={up}
		onpointerleave={leave}
		onwheel={wheel}
		onclick={(e) => moved && e.preventDefault()}
	>
		<canvas class:gone={flat} bind:this={canvas}></canvas>
		{#if flat}
			{#each ring as slide, i (slide.key)}
				<img class="flat" src={poster(slide)} alt="" draggable="false" bind:this={cards[i]} />
			{/each}
		{/if}
	</a>

	<div class="words" data-rises>
		{#each ring as slide, i (slide.key)}
			{@const zero = zeroOf(slide)}
			<div bind:this={words[i]} inert={i !== near}>
				<a class="name-link" href={titleHref(slide.item)} use:contextMenu={menuFor(slide)}>
					<h2>{slide.item.name}</h2>
				</a>
				<p>
					{lineOf(slide)}
					{#if zero}
						<span class="clock" role="timer" aria-label={spoken(zero)}>{clock(zero)}</span>
					{/if}
				</p>
			</div>
		{/each}
	</div>

	<div class="slot" bind:this={slot}></div>

	<div class="controls" data-rises>
		{#if ring.length > 1}
			<button class="quiet hit" aria-label="Previous" onclick={() => step(-1)}>
				<Icon name="chevron-left" size={20} />
			</button>
		{/if}
		<div class="buttons">
			{#each ring as slide, i (slide.key)}
				<div bind:this={buttons[i]} inert={i !== near}>{@render does(slide)}</div>
			{/each}
		</div>
		{#if ring.length > 1}
			<button class="quiet hit" aria-label="Next" onclick={() => step(1)}>
				<Icon name="chevron-right" size={20} />
			</button>
			{#if !still}
				<button
					class="quiet pause hit"
					aria-label={paused ? 'Play' : 'Pause'}
					onclick={() => (paused = !paused)}
				>
					<Icon name={paused ? 'play' : 'pause'} size={18} />
				</button>
			{/if}
		{/if}
	</div>

	{#if over && !dragging}
		<span class="tip" aria-hidden="true" style:transform={tipAt()} bind:this={tip}
			>Open {over.slide.item.name}</span
		>
	{/if}
	{#if party}
		<Confetti accent={party.accent.accent} ondone={() => (party = null)} />
	{/if}
</section>

{#snippet open(item: LibraryItem, words: string)}
	<a class="do" href={titleHref(item)}>{words}</a>
{/snippet}

{#snippet does(s: Slide)}
	{#if s.kind === 'event'}
		{#if isOut(s.event, now) && s.item.kind === 'movie' && s.item.entry?.status !== 'completed'}
			<button
				class="do"
				disabled={busy}
				onclick={() => during(() => seenIt(s.item, !!s.item.entry, onchanged))}
			>
				I've seen it
			</button>
		{:else if !isOut(s.event, now) && !s.item.entry}
			<button
				class="do"
				disabled={busy}
				onclick={() => during(() => addAs(s.item, 'planned', onchanged))}
			>
				Add to watchlist
			</button>
		{:else}
			{@render open(s.item, 'More info')}
		{/if}
	{:else if s.kind === 'rec'}
		<button
			class="do"
			disabled={busy}
			aria-haspopup={s.rec.item.entry ? undefined : 'menu'}
			onclick={(e) => accept(s.rec, e)}
		>
			{s.rec.item.entry ? 'Accept' : 'Add to library'}
		</button>
		<button class="do second" disabled={busy} onclick={() => decline(s.rec)}>Not for me</button>
	{:else if s.kind === 'featured'}
		<button class="do" disabled={busy} aria-haspopup="menu" onclick={(e) => add(s.item, e)}>
			Add to library
		</button>
	{:else if s.kind === 'next' && s.entry.next?.aired && tickLabel(s.entry)}
		<button
			class="do"
			disabled={busy}
			aria-label={tickLabel(s.entry)}
			onclick={() => during(() => ontick(s.entry))}
		>
			Watched
		</button>
	{:else}
		{@render open(s.item, s.item.kind === 'tv' ? 'View show' : 'Open')}
	{/if}
{/snippet}

<style>
	.hero {
		position: relative;
		isolation: isolate;
		overflow: hidden;
		display: flex;
		flex-direction: column;
		height: var(--home-hero-h);
		padding: 104px 0 10px;
	}

	/* The page shows through them: enough for the words to stand out, and all
	   of it at the foot, where the rows begin. */
	.backs {
		mask-image: linear-gradient(
			rgb(0 0 0 / 0.4),
			rgb(0 0 0 / 0.5) 22%,
			rgb(0 0 0 / 0.72) 50%,
			rgb(0 0 0 / 0.5) 76%,
			transparent
		);
		position: absolute;
		inset: 0;
		z-index: -1;
		overflow: hidden;
		transition: opacity 0.7s;
	}

	.backs img {
		position: absolute;
		left: -9%;
		top: -3%;
		width: 118%;
		height: 106%;
		object-fit: cover;
		opacity: 0;
		will-change: transform, opacity;
	}

	.stage {
		position: absolute;
		inset: 0;
		touch-action: pan-y;
		cursor: grab;
		user-select: none;
		-webkit-user-select: none;
	}

	.stage.over {
		cursor: pointer;
	}

	.stage.dragging {
		cursor: grabbing;
	}

	.stage canvas {
		display: block;
		width: 100%;
		height: 100%;
	}

	.stage canvas.gone {
		display: none;
	}

	.flat {
		position: absolute;
		left: 0;
		top: 0;
		transform-origin: 0 0;
		aspect-ratio: 2 / 3;
		border-radius: 5% / 3.4%;
		object-fit: cover;
	}

	/* Every title's words stand in one place, so nothing jumps in height. */
	.words,
	.buttons {
		position: relative;
		display: grid;
		justify-items: center;
		pointer-events: none;
	}

	.words {
		margin-top: 14px;
		text-shadow: 0 0 18px var(--bg);
	}

	.words > div,
	.buttons > div {
		grid-area: 1 / 1;
		opacity: 0;
		visibility: hidden;
		will-change: transform, opacity;
	}

	.words > div {
		display: flex;
		flex-direction: column;
		align-items: center;
		max-width: 100%;
		text-align: center;
	}

	.buttons > div {
		display: flex;
		gap: 10px;
	}

	.words > div:not([inert]) a,
	.buttons > div:not([inert]) .do {
		pointer-events: auto;
	}

	.name-link {
		max-width: 100%;
	}

	h2 {
		/* Room under the line for a g or a y, which the clamp would cut. */
		margin: 0 16px;
		padding-bottom: 0.08em;
		font: 400 clamp(46px, min(5vw, 8.4vh), 76px) / 1 var(--font-poster);
		letter-spacing: 0.005em;
		text-wrap: balance;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	p {
		max-width: min(100%, 680px);
		margin: 0;
		padding: 0 16px;
		font-size: 0.9375rem;
		line-height: 23px;
		color: color-mix(in srgb, var(--text) 90%, transparent);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.clock {
		font-variant-numeric: tabular-nums;
	}

	.slot {
		flex: 1;
		min-height: 0;
	}

	.controls {
		position: relative;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 12px;
		margin-top: 18px;
		pointer-events: none;
	}

	.do {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		min-width: 132px;
		height: 44px;
		padding: 0 24px;
		border: 0;
		border-radius: 22px;
		background: var(--text);
		color: var(--bg);
		font: 600 0.875rem/1 var(--font);
		white-space: nowrap;
		cursor: pointer;
		transition: opacity var(--fast) var(--ease);
	}

	.do:hover {
		opacity: 0.88;
	}

	.do:disabled {
		opacity: 0.5;
		cursor: default;
	}

	.do.second {
		background: color-mix(in srgb, var(--text) 16%, transparent);
		color: var(--text);
	}

	/* There for whoever reaches for them, and otherwise not in the way. */
	.quiet {
		display: grid;
		place-items: center;
		width: 44px;
		height: 44px;
		padding: 0;
		border: 0;
		border-radius: 50%;
		background: none;
		color: var(--text);
		opacity: 0;
		pointer-events: auto;
		cursor: pointer;
		transition: opacity var(--fast) var(--ease);
	}

	.hero:hover .quiet,
	.quiet:focus-visible {
		opacity: 0.75;
	}

	.hero .quiet:hover {
		opacity: 1;
	}

	.pause {
		position: absolute;
		right: var(--page-pad);
	}

	/* A finger turns the strip itself, and still needs a way to stop it: Pause
	   stands beside the buttons, which give way when two of them need the room. */
	@media (hover: none) {
		.quiet:not(.pause, :focus-visible) {
			display: none;
		}

		.controls {
			display: grid;
			grid-template-columns: minmax(0, 1fr) auto minmax(min-content, 1fr);
			padding-inline: var(--page-pad);
			gap: 0;
		}

		.controls > * {
			grid-row: 1;
		}

		.buttons {
			grid-column: 2;
		}

		.quiet:first-child {
			grid-column: 1;
			justify-self: end;
		}

		.quiet:not(:first-child) {
			grid-column: 3;
			justify-self: start;
		}

		.quiet.pause {
			position: static;
			justify-self: end;
			width: 36px;
			margin-right: -12px;
			opacity: 0.75;
		}
	}

	@media (hover: none) and (max-width: 350px) {
		.do {
			min-width: 0;
			padding: 0 16px;
		}
	}

	.tip {
		position: absolute;
		left: 0;
		top: 0;
		max-width: 260px;
		padding: 7px 13px;
		border-radius: 16px;
		background: var(--text);
		color: var(--bg);
		font-size: 0.8125rem;
		font-weight: 600;
		line-height: 1.2;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		pointer-events: none;
	}

	@media (hover: none) {
		.tip {
			display: none;
		}
	}

	@media (max-width: 760px) {
		.hero {
			padding: calc(env(safe-area-inset-top, 0px) + 80px) 0 6px;
		}

		p {
			font-size: 0.875rem;
			display: -webkit-box;
			-webkit-line-clamp: 2;
			line-clamp: 2;
			-webkit-box-orient: vertical;
			white-space: normal;
		}
	}

	/* The opening: the covers have the whole screen, and what is behind and
	   around them comes once they land. */
	:global(:root[data-opening]) .hero {
		overflow: clip visible;
		z-index: 5;
	}

	:global(:root[data-opening]) .stage {
		inset: 0 0 auto;
		height: 100svh;
		cursor: default;
	}

	:global(:root[data-opening]:not([data-opening='lands'])) .backs {
		opacity: 0;
	}
</style>
