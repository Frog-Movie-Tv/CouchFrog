<script lang="ts">
	import { NAME } from '#lib/brand';
	import { goto, pushState } from '$app/navigation';
	import { tick } from 'svelte';
	import Score from '#lib/components/Score.svelte';
	import { page } from '$app/state';
	import { ApiError, api, img } from '#lib/api';
	import Empty from '#lib/components/Empty.svelte';
	import AddToShelf from '#lib/components/AddToShelf.svelte';
	import BookCover from '#lib/components/BookCover.svelte';
	import { SHEET_QUERY } from '#lib/onscreen';
	import Icon from '#lib/components/Icon.svelte';
	import DatePicker from '#lib/components/DatePicker.svelte';
	import Poster from '#lib/components/Poster.svelte';
	import Rail from '#lib/components/Rail.svelte';
	import Later from '#lib/components/Later.svelte';
	import Scores from '#lib/components/Scores.svelte';
	import SeasonList from '#lib/components/SeasonList.svelte';
	import EpisodeBoard from '#lib/components/EpisodeBoard.svelte';
	import KeepersLine from '#lib/components/KeepersLine.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import Monogram from '#lib/components/Monogram.svelte';
	import TrackControls from '#lib/components/TrackControls.svelte';
	import ChapterCount from '#lib/components/ChapterCount.svelte';
	import WatchOrderCard from '#lib/components/WatchOrderCard.svelte';
	import EpisodeOrderList from '#lib/components/EpisodeOrderList.svelte';
	import Select from '#lib/components/Select.svelte';
	import { inFranchise, inOrder, sourceRef } from '#lib/watch-order';
	import { forgetWatchOrder, keepWatchOrder, watchOrderOf } from '#lib/watch-order-load';
	import { failure, idParam, type Failure } from '#lib/failure';
	import { held, letGo, takeOver } from '#lib/held';
	import { localDay } from '#lib/day';
	import Avatar from '#lib/components/Avatar.svelte';
	import {
		airTime,
		clockTime,
		episodeCode,
		prettyDate,
		relativeDate,
		runtime,
		year
	} from '#lib/format';
	import { factRows, nowhereLine, releaseChip, studiosBesides } from '#lib/title-facts';
	import { providerLink } from '#lib/providers';
	import { settings } from '#lib/settings.svelte';
	import { toasts } from '#lib/toast.svelte';
	import { sameTitle, titleHref, titleKey } from '#lib/titles';
	import { showFrom, type MenuEntry, type MenuSource } from '#lib/menu.svelte';
	import { uniqueBy } from '#lib/unique';
	import { whenWatched } from '#lib/when.svelte';
	import { reachable } from '#lib/people.svelte';
	import { recommendTitle } from '#lib/recommend';
	import { watchedFilmWith, watchShowWith, withLine } from '#lib/together';
	import type {
		Companion,
		LibraryItem,
		Provider,
		SearchItem,
		TitleDetail,
		TitleScore,
		TitleScores
	} from '#lib/types';
	import { isReading, STATUS_ICON, statusLabel } from '#lib/types';
	import type { Adaptations, EpisodeOrderSummary, WatchOrder } from '#lib/types';

	let detail = $state<TitleDetail | null>(null);
	/** Who this show is being watched with now: a quiet line once anyone is. */
	let companions = $state<Companion[]>([]);
	let loading = $state(true);
	let error = $state<Failure | null>(null);
	let trailerOpen = $state<string | null>(null);
	const today = localDay();
	let outside = $state<TitleScores | null>(null);

	/** Frog's id for the title: the page's own address. */
	const titleId = $derived(idParam(page.params.id));

	/** The server drew this page's backdrop already: the hero's takes its
	 *  place without coming in, which would show the picture twice. */
	const backdropHeld = held();
	// A page that ends up drawing no backdrop has nothing to take over with.
	$effect(() => {
		if (!loading && !detail?.item.backdrop_path) letGo();
	});
	$effect(() => letGo);

	$effect(() => {
		const it = detail?.item;
		companions = [];
		if (!it || !it.entry || !reachable.together) return;
		if (it.kind === 'movie') {
			// A film's come with the page: who it was watched with, newest first.
			companions = (it.watched_with ?? []).map((m) => ({ ...m, avatar: false }));
			return;
		}
		if (it.kind !== 'tv') return;
		const id = it.id;
		void api
			.togetherOf(id)
			.then((r) => {
				if (detail?.item.id === id) companions = r.with;
			})
			.catch(() => {});
	});

	$effect(() => {
		void load(titleId);
	});

	let token = 0;

	const NOT_ON_TMDB = {
		title: "This title isn't here",
		hint: 'The link may be wrong, or the title has been removed.'
	};

	async function load(id: number | null) {
		const mine = ++token;
		if (id === null) {
			error = { missing: true, heading: 'Not found', ...NOT_ON_TMDB };
			detail = null;
			loading = false;
			return;
		}
		loading = true;
		error = null;
		try {
			// One quiet retry: an update restarting the server, or TMDB slow for
			// a moment, should not be a page that says it went wrong.
			const res = await api.title(id).catch(async (e) => {
				const status = e instanceof ApiError ? e.status : -1;
				if (status !== 0 && status < 500) throw e;
				await new Promise((r) => setTimeout(r, 1200));
				if (mine !== token) throw e;
				return api.title(id);
			});
			if (mine !== token) return;
			// Known from AniList alone before, and on TMDB now: that is its page.
			if (res.moved_to) {
				await goto(`/t/${res.moved_to.id}`, { replaceState: true });
				return;
			}
			// The order came with the page: the card draws with it.
			if (res.watch_order) keepWatchOrder(id, res.watch_order);
			detail = res;
			outside = null;
			noteDraft = null;
			noting = false;
			overviewOpen = false;
			allStudios = false;
			crewAll = false;
			// Scores may ask another site; the page never waits for them.
			void api
				.scores(id)
				.then((r) => {
					if (mine === token) outside = r;
				})
				.catch(() => {
					// The title's own score is already on the page.
				});
		} catch (e) {
			if (mine !== token) return;
			error = failure(e, NOT_ON_TMDB);
			detail = null;
		} finally {
			if (mine === token) loading = false;
		}
	}

	function updateItem(item: LibraryItem, fresh = true) {
		if (!detail) return;
		const before = detail.item.entry;
		const watchedBefore = detail.item.watched_episodes;
		cheerIfFinished(detail.item, item);
		detail = { ...detail, item };
		// Started, finished and rewatched follow the status and the watches,
		// so the line under the title is read again when either moves.
		const after = item.entry;
		const moved =
			before?.status !== after?.status ||
			before?.started_at !== after?.started_at ||
			before?.finished_at !== after?.finished_at ||
			before?.rewatch_count !== after?.rewatch_count ||
			watchedBefore !== item.watched_episodes;
		if (fresh && moved) void refreshHistory();
	}

	/** Only the history line, read again behind what is drawn. */
	async function refreshHistory() {
		const mine = token;
		const id = titleId;
		if (id === null) return;
		try {
			const fresh = await api.title(id);
			if (mine !== token || fresh.item.id !== detail?.item.id) return;
			detail = { ...detail, history: fresh.history };
		} catch {
			// It is right on the next open.
		}
	}

	/** The last episode or chapter just went in: Pip jumps for it. */
	function cheerIfFinished(before: LibraryItem, after: LibraryItem) {
		const total = after.total_episodes;
		if (after.kind === 'movie' || total <= 0 || before.id !== after.id) return;
		if (before.watched_episodes >= total || after.watched_episodes < total) return;
		// Still airing or publishing: there is more to come, so it is caught up.
		const going = /returning|production|releasing|hiatus/i.test(after.tmdb_status ?? '');
		toasts.cheer(going ? `All caught up on ${after.name}` : `You finished ${after.name}`);
	}

	async function refreshAfterEpisodes(item: LibraryItem) {
		// The whole page is read again below, history included.
		updateItem(item, false);
		// Pull "up next" and the progress again, cheaply, after a tick change.
		// Only for this page: another title may have opened in the meantime.
		const mine = token;
		try {
			if (titleId === null) return;
			const fresh = await api.title(titleId);
			if (mine !== token || fresh.item.id !== detail?.item.id) return;
			detail = fresh;
		} catch {
			// The optimistic update already landed; the rest can wait.
		}
	}

	const item = $derived(detail?.item);
	const accent = $derived(settings.current.followPoster && item ? item.accent : null);

	// Poster light: the page's glows in the poster's own colours while this
	// title is open. Set on the body, where the page's light layer reads it,
	// so leaving the page puts the theme's back as it was.
	$effect(() => {
		const palette = settings.current.posterBackdrop && item ? item.accent : null;
		if (!palette) return;
		const body = document.body.style;
		body.setProperty(
			'--room',
			`radial-gradient(60vmax 50vmax at 12% -8%, color-mix(in srgb, ${palette.accent} 42%, transparent), transparent 62%),
			 radial-gradient(52vmax 46vmax at 96% 8%, color-mix(in srgb, ${palette.tint} 34%, transparent), transparent 60%),
			 radial-gradient(70vmax 56vmax at 70% 108%, color-mix(in srgb, ${palette.shade} 40%, transparent), transparent 62%),
			 var(--bg)`
		);
		return () => body.removeProperty('--room');
	});

	/** Text on the poster's colour: dark on a light one, white on a dark one. */
	function inkFor(hex: string): string {
		const n = parseInt(hex.replace('#', '').padEnd(6, '0').slice(0, 6), 16);
		const lin = (c: number) => {
			const v = c / 255;
			return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
		};
		const l = 0.2126 * lin((n >> 16) & 255) + 0.7152 * lin((n >> 8) & 255) + 0.0722 * lin(n & 255);
		return l > 0.36 ? '#0b1410' : '#ffffff';
	}

	/** What is being typed; null shows the saved note. */
	let noteDraft = $state<string | null>(null);
	/** The note box is open: asked for, or a draft is under way. */
	let noting = $state(false);
	/** The whole overview on a phone, where it starts at five lines. */
	let overviewOpen = $state(false);
	/** Every studio, not the first four. */
	let allStudios = $state(false);
	let savingNote = $state(false);
	const savedNote = $derived(item?.entry?.notes ?? '');
	const noteText = $derived(noteDraft ?? savedNote);

	let noteBox = $state<HTMLTextAreaElement>();
	/** Open the note where it is on the page, and bring it into view. */
	async function openNote() {
		noting = true;
		await tick();
		document.getElementById('note')?.scrollIntoView({ block: 'center', behavior: 'smooth' });
		noteBox?.focus({ preventScroll: true });
	}
	function closeNote() {
		noteDraft = null;
		noting = false;
	}

	async function saveNote() {
		if (!item) return;
		const id = item.id;
		const before = savedNote;
		const text = noteText.trim();
		savingNote = true;
		try {
			const { item: updated } = await api.track(id, { notes: text || null });
			updateItem(updated);
			noteDraft = null;
			noting = false;
			if (!text && before) {
				toasts.undoable('Note removed', async () => {
					const { item: back } = await api.track(id, { notes: before });
					updateItem(back);
				});
			} else {
				toasts.push('Note saved');
			}
		} catch (e) {
			toasts.error(e);
		} finally {
			savingNote = false;
		}
	}

	/** Its own provider's score straight away, the rest as they arrive. */
	const scores = $derived.by<TitleScore[]>(() => {
		if (outside?.ratings.length) return outside.ratings;
		if (!item?.tmdb_vote) return [];
		const primary = detail?.external?.primary;
		const source =
			primary === 'openlibrary' || primary === 'hardcover'
				? primary
				: detail?.anilist_only
					? 'anilist'
					: 'tmdb';
		return [{ source, score: item.tmdb_vote * 10, votes: null }];
	});

	const metaLine = $derived.by(() => {
		if (!item) return [];
		const bits: string[] = [];
		const y = year(item.release_date);
		if (y) bits.push(y);
		const age = detail?.age_rating ?? outside?.age_rating;
		if (age) bits.push(`Rated ${age}`);
		if (item.kind === 'movie' && item.runtime) bits.push(runtime(item.runtime));
		if (item.kind === 'tv' && item.season_count) {
			bits.push(`${item.season_count} season${item.season_count === 1 ? '' : 's'}`);
		}
		if (item.kind === 'tv' && item.episode_count) {
			bits.push(`${item.episode_count} episode${item.episode_count === 1 ? '' : 's'}`);
		}
		if (item.tmdb_status && item.kind === 'tv' && !chip) bits.push(item.tmdb_status);
		if (item.kind === 'book') {
			if (item.pages) {
				bits.push(`${item.pages.toLocaleString()} pages`);
				bits.push(readingTime(item.pages));
			}
			if (item.episode_count) {
				bits.push(`${item.episode_count} chapter${item.episode_count === 1 ? '' : 's'}`);
			}
		} else if (item.kind === 'manga') {
			if (item.season_count) {
				bits.push(`${item.season_count} volume${item.season_count === 1 ? '' : 's'}`);
			}
			if (item.episode_count) {
				bits.push(`${item.episode_count} chapter${item.episode_count === 1 ? '' : 's'}`);
			}
			const state = item.tmdb_status ? PUBLISHING[item.tmdb_status] : null;
			if (state) bits.push(state);
		} else if (detail?.anilist_only) bits.push('From AniList');
		// The genres close the same quiet line rather than taking one of their own.
		if (item.genres.length) bits.push(item.genres.slice(0, 3).join(', '));
		return [...new Set(bits)];
	});

	/** A manga's state, in a reader's words rather than TMDB's for a show. */
	const PUBLISHING: Record<string, string> = {
		Ended: 'Finished',
		'Returning Series': 'Publishing',
		Planned: 'Not yet published',
		Canceled: 'Cancelled'
	};

	/** One card per person: a writer-director reads as one name, not two. */
	const crew = $derived.by(() => {
		const people: { id: number; name: string; jobs: string[] }[] = [];
		// Whoever made a manga wrote it.
		const job = (j: string) => (item?.kind === 'manga' && j === 'Creator' ? 'Author' : j);
		for (const c of detail?.crew ?? []) {
			const known = people.find((p) => p.id === c.id);
			if (known) {
				if (!known.jobs.includes(job(c.job))) known.jobs.push(job(c.job));
			} else {
				people.push({ id: c.id, name: c.name, jobs: [job(c.job)] });
			}
		}
		return people;
	});

	/** Who wrote and drew a manga, for the line under its name. */
	const authors = $derived(
		item?.kind === 'manga' ? crew.filter((c) => c.jobs.includes('Author')) : []
	);

	const cast = $derived(uniqueBy(detail?.cast ?? [], (p) => p.id));
	/** Top billing first (the server's order); the rest behind Show all. */
	const CAST_SHOWN = 12;
	let castAll = $state(false);
	const castShown = $derived(castAll ? cast : cast.slice(0, CAST_SHOWN));
	// Anyone in the cast without a portrait borrows this title's poster.
	const poster = $derived(img(detail?.item.poster_path, 'w185'));
	const studios = $derived(uniqueBy(detail?.studios ?? [], (s) => s.id));
	/** Studios without the network, which Information already names (Netflix). */
	const shownStudios = $derived(studiosBesides(studios, detail?.facts?.networks ?? []));
	const STUDIOS_SHOWN = 6;
	/** The few who made it most, then Show all: a director, writers, a composer. */
	const CREW_SHOWN = 6;
	let crewAll = $state(false);

	/** The episode a show airs next, in words: "S02E05 · in 3 days, 21:00". */
	const comingNext = $derived.by(() => {
		const next = detail?.coming;
		if (!next) return null;
		const when = relativeDate(next.air_at ?? next.air_date);
		const time = next.air_at ? clockTime(next.air_at) : '';
		return `${episodeCode(next.season, next.episode)} · ${time ? `${when}, ${time}` : when}`;
	});

	/** The page's Information: a line only where there is something to say. */
	const facts = $derived(item ? factRows(item, detail?.facts, comingNext) : []);

	/** A book's page: its cover drawn as the book, its series named over
	 *  its name and listed in reading order under the description. */
	const isBook = $derived(item?.kind === 'book');
	const series = $derived(detail?.facts?.series ?? null);
	/** Its place as written: 1.5 is a novella between the first two. */
	const place = (at: number) => (Number.isInteger(at) ? String(at) : at.toFixed(1));
	const seriesLine = $derived.by(() => {
		if (!series) return null;
		return series.position ? `${series.name}, book ${place(series.position)}` : series.name;
	});
	/** Its other books, when Hardcover lists more than this one. */
	const seriesBooks = $derived((series?.books ?? []).length > 1 ? (series?.books ?? []) : []);

	/** About how long a book takes: some 300 words a page, read at 250 a minute. */
	function readingTime(pages: number): string {
		const hours = Math.round((pages * 1.2) / 60);
		return hours < 1
			? 'Under an hour to read'
			: `About ${hours} hour${hours === 1 ? '' : 's'} to read`;
	}

	const links = $derived(uniqueBy(detail?.links ?? [], (l) => l.site));

	/** Whether a book's description runs past the lines it is given: only
	 *  then is there a More to press. Measured, since how much fits depends
	 *  on the column's width. */
	let blurbCut = $state(false);

	function cut(node: HTMLElement) {
		const check = () => (blurbCut = node.scrollHeight > node.clientHeight + 1);
		const seen = new ResizeObserver(check);
		seen.observe(node);
		return { destroy: () => seen.disconnect() };
	}
	const trailers = $derived(uniqueBy(detail?.trailers ?? [], (t) => t.key));
	/** More like this never lists the title's own franchise: the watch order has it. */
	const recommendations = $derived(
		uniqueBy(detail?.recommendations ?? [], titleKey).filter(
			(r) => !inFranchise(watchOrder?.franchise, r)
		)
	);

	const playing = $derived(trailers.find((t) => t.key === trailerOpen) ?? null);

	/**
	 * The book or manga a title was made from, and the films and shows made
	 * from it. Asked apart from the page: the first look may take Wikidata a
	 * few seconds, and the page never waits for it. While the server is still
	 * looking it says so, and the page asks again a little later. It hangs on
	 * the id alone, so a tick or a rating never makes the row blink.
	 */
	const pageId = $derived(detail?.item.id);
	let adaptations = $state<Adaptations | null>(null);
	$effect(() => {
		const id = pageId;
		adaptations = null;
		if (!id) return;
		let timer: ReturnType<typeof setTimeout> | undefined;
		let gone = false;
		const ask = (wait: number) => {
			void api
				.adaptations(id)
				.then((a) => {
					if (gone) return;
					adaptations = a;
					// 2, 4, 8, 16 seconds: about half a minute in all.
					if (a.pending && wait <= 16_000) timer = setTimeout(() => ask(wait * 2), wait);
				})
				.catch(() => {
					// A nicety: the page stands without it.
				});
		};
		ask(2000);
		return () => {
			gone = true;
			clearTimeout(timer);
		};
	});

	/**
	 * The franchise this title is part of, and the screen works it is only
	 * related to (a remake's original, the film a series was based on). Asked
	 * apart from the page, kept for the visit, and asked again when what is
	 * watched here changes, since the card shows progress.
	 */
	let watchOrder = $state<WatchOrder | null>(null);
	/** Bumped when episodes change outside the season list, which draws them again. */
	let seasonsVersion = $state(0);
	const orderKey = $derived(
		pageId
			? `${pageId}|${item?.entry?.status ?? ''}|${item?.watched_episodes ?? 0}|${seasonsVersion}`
			: ''
	);
	let lastOrderKey = '';
	$effect(() => {
		const key = orderKey;
		const id = pageId;
		if (!id) {
			watchOrder = null;
			return;
		}
		// The same title with something new watched: ask again, keep what is drawn.
		if (lastOrderKey && lastOrderKey !== key && lastOrderKey.startsWith(`${id}|`)) {
			forgetWatchOrder(id);
		} else {
			watchOrder = null;
		}
		lastOrderKey = key;
		return watchOrderOf(id, (order) => {
			if (pageId === id) watchOrder = order;
		});
	});
	const franchise = $derived(watchOrder?.franchise ?? null);
	const orderOpen = $derived(!!page.state.watchOrder && !!franchise);
	/** The whole order is its own chunk, fetched when it is first opened. */
	const orderView = () => import('#lib/components/WatchOrderView.svelte');
	function openOrder() {
		void orderView();
		pushState(`/t/${titleId}/order`, { watchOrder: true });
	}
	function closeOrder() {
		if (page.state.watchOrder) window.history.back();
	}

	/**
	 * TMDB's other orders for a show's episodes (DVD, story, production),
	 * offered beside the seasons when there are any. Separate from the
	 * franchise's order: this is one show's episodes, read another way.
	 */
	let episodeOrders = $state<EpisodeOrderSummary[]>([]);
	let episodeOrder = $state('');
	$effect(() => {
		const id = pageId;
		const show = detail?.item.kind === 'tv' && !detail?.anilist_only;
		episodeOrders = [];
		episodeOrder = '';
		if (!id || !show) return;
		let gone = false;
		void api
			.episodeOrders(id)
			.then((r) => {
				if (!gone) episodeOrders = uniqueBy(r.orders, (o) => o.id);
			})
			.catch(() => {});
		return () => {
			gone = true;
		};
	});
	const episodeOrderOptions = $derived([
		{ value: '', label: 'Aired order' },
		...episodeOrders.map((o) => ({ value: o.id, label: o.name, hint: o.kind }))
	]);

	/** "Related: Fargo (1996)": linked, never in the order. */
	const RELATION_WORD: Record<string, string> = {
		'based-on': 'Based on',
		'adapted-as': 'Adapted as',
		'remake-of': 'Remake of'
	};
	const relatedScreens = $derived(watchOrder?.related ?? []);

	/**
	 * A film or show's book or manga, as a line under the synopsis, whether
	 * or not it has a watch order: what Wikidata and AniList pair with it,
	 * then what its franchise names that they did not. Books and manga keep
	 * their rail.
	 */
	const basedOn = $derived.by((): SearchItem[] => {
		if (!item || isReading(item.kind)) return [];
		const paired = adaptations?.based_on ?? [];
		const named = (franchise?.source_material ?? [])
			.map(sourceRef)
			.filter((s) => titleHref(s) && !paired.some((p) => sameTitle(p, s)))
			.map((s) => ({ ...s, kind: s.kind ?? 'book' }) as SearchItem);
		const fold = (n: string) => n.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
		// A manga's English edition is the same story as the manga.
		const manga = [...paired, ...named].filter((b) => b.kind === 'manga').map((b) => fold(b.name));
		return uniqueBy([...paired, ...named], titleKey).filter(
			(b) => b.kind !== 'book' || !manga.includes(fold(b.name))
		);
	});

	/** The other films and shows of the same story, outside its watch order. */
	const alsoMade = $derived(
		item && !isReading(item.kind)
			? uniqueBy(
					uniqueBy(adaptations?.also ?? [], titleKey),
					// TMDB's and AniList's card of one film are one film.
					(a) => `${a.name.toLowerCase()}|${a.year ?? ''}`
				).filter(
					(a) =>
						!inOrder(franchise, a) &&
						!relatedScreens.some((r) => sameTitle(r, a)) &&
						!sameTitle(a, { id: item.id })
				)
			: []
	);
	const onScreen = $derived(
		item && isReading(item.kind) ? uniqueBy(adaptations?.adapted_as ?? [], titleKey) : []
	);

	let shelfPicker = $state<AddToShelf | undefined>();

	/** What the "…" beside the status offers, read as it opens. */
	function moreItems(): MenuEntry[] {
		if (!item?.entry) return [];
		const t = item;
		const entry = t.entry!;
		const out: MenuEntry[] = [];
		if (t.kind === 'movie' && entry.status !== 'completed') {
			out.push({ label: 'Mark watched', icon: 'check', run: markFilmWatched });
		}
		if (entry.status === 'completed' && !isReading(t.kind)) {
			out.push({ label: 'Watched it again', icon: 'repeat', run: watchedAgain });
		}
		if ((history?.rewatches ?? 0) > 0) {
			out.push({ label: 'Take back a rewatch', icon: 'undo', run: takeBackRewatch });
		}
		if (
			(t.kind === 'tv' || comingFilm) &&
			['watching', 'planned', 'paused'].includes(entry.status)
		) {
			out.push({
				label: t.kind === 'movie' ? 'Release alert' : 'New episode alerts',
				icon: entry.notify ? 'bell' : 'bell-off',
				checked: entry.notify,
				run: toggleNotify
			});
		}
		if (t.kind === 'tv' && entry.status !== 'completed' && reachable.together) {
			out.push({
				label: companions.length ? 'Who you watch it with…' : 'Watching with…',
				icon: 'users',
				run: sayWith
			});
		}
		if (filmDay && reachable.together) {
			out.push({
				label: companions.length ? 'Who you watched it with…' : 'Watched with…',
				icon: 'users',
				run: sayWith
			});
		}
		if (reachable.recommend) {
			out.push({ label: 'Recommend', icon: 'share', run: () => recommendTitle(t) });
		}
		// A phone has no room for the shelf and note buttons beside the rest,
		// and the status needs it to say its word.
		if (window.matchMedia(SHEET_QUERY).matches) {
			out.push({
				label: 'Add to shelf',
				icon: 'layers',
				// After the menu's own click has finished closing things.
				run: () => void setTimeout(() => shelfPicker?.show(), 0)
			});
			out.push({
				label: savedNote ? 'Edit your note' : 'Add a note',
				icon: 'pencil',
				run: () => void setTimeout(openNote, 0)
			});
		}
		return out;
	}

	/** A card in those rows: open it, or say it is the wrong one. */
	function adaptationMenu(other: SearchItem): MenuSource {
		return {
			title: other.name,
			items: () => {
				const href = titleHref(other);
				const entries: MenuEntry[] = [];
				if (href) entries.push({ label: 'Open', icon: 'external', run: () => goto(href) });
				entries.push({
					label: 'Not an adaptation',
					icon: 'link-break',
					run: () => void unlinkAdaptation(other)
				});
				return entries;
			}
		};
	}

	async function unlinkAdaptation(other: SearchItem) {
		if (!item) return;
		const id = item.id;
		const ref: [string, string] | null = other.openlibrary_id
			? ['openlibrary', `OL${other.openlibrary_id}W`]
			: other.tmdb_id
				? ['tmdb', `${other.kind}/${other.tmdb_id}`]
				: other.anilist_id
					? ['anilist', String(other.anilist_id)]
					: null;
		if (!ref) return;
		try {
			adaptations = await api.unlinkAdaptation(id, ref[0], ref[1]);
			toasts.push(`${other.name} is no longer linked`);
		} catch (e) {
			toasts.error(e);
		}
	}

	/**
	 * The trailer playing without sound behind the hero, when Settings asks
	 * for it: a moment after the page has drawn, never on data saver or with
	 * motion reduced, and not while the trailer itself is open. It starts
	 * under the title's picture, which lifts once it has played a moment, so
	 * a title with no picture has nothing to start it under and plays none.
	 */
	let ambient = $state<string | null>(null);
	let ambientFrame: HTMLIFrameElement | undefined = $state();
	/** The video is really playing: until then nothing of it shows. */
	let ambientPlaying = $state(false);
	/** Trailers open on studio logos and credits; this is where the film starts. */
	const AMBIENT_FROM = 12;
	/**
	 * How many seconds of the trailer must have played, by the player's own
	 * clock, before the picture lifts. YouTube says "playing" before it has
	 * drawn a frame, while it is still seeking to the start with its play
	 * button up, and says it too when the browser then refuses to autoplay;
	 * only its time moving shows the video is really on screen. And its newer
	 * player, controls off or not, draws a pause button in the middle and its
	 * title along the top for the first few seconds of playing, and again
	 * after every seek (measured on 2026-12-11: from about one second to
	 * about five). Six seconds of play is past all of it.
	 */
	const AMBIENT_SETTLE = 6;
	/** How long after the page has drawn the trailer starts loading. */
	const AMBIENT_AFTER = 800;
	/**
	 * Back to AMBIENT_FROM this long before the end, so YouTube's end screen never
	 * comes. The player reports its time about twice a second and its length in
	 * whole seconds, so a narrower margin can fall between two reports.
	 */
	const AMBIENT_LOOP = 3;
	/** More than this between two reports of the time, about half a second
	 *  apart while playing, is a seek rather than playing. */
	const AMBIENT_JUMP = 2;
	let looping = false;
	/** YouTube's state for the trailer behind the page, -1 to 5. */
	let ambientNow = -1;
	/** Where its time was when it was first seen moving past AMBIENT_FROM. */
	let movingFrom: number | null = null;
	let lastTime: number | null = null;

	/** Tell the trailer behind the page to do something, as YouTube's script would. */
	function command(func: string, args: unknown[] = []) {
		ambientFrame?.contentWindow?.postMessage(
			JSON.stringify({ event: 'command', func, args, id: 1 }),
			'https://www.youtube-nocookie.com'
		);
	}

	/** The picture covers the trailer again, and its time is watched afresh. */
	function ambientCover() {
		ambientPlaying = false;
		movingFrom = null;
	}

	/** The trailer behind the page changed state: -1 to 5, YouTube's numbers. */
	function ambientState(state: number) {
		ambientNow = state;
		// Playing is only a promise: the picture lifts once the time moves
		// (ambientTime).
		if (state === 1) return;
		// Anything else (buffering, paused, ended, refused) and the picture
		// covers it at once, so nothing of the player itself is ever seen.
		ambientCover();
		looping = false;
		if (state === 0) {
			// At the end: round again from past the credits.
			command('seekTo', [AMBIENT_FROM, true]);
			command('playVideo');
		}
	}
	$effect(() => {
		ambient = null;
		ambientCover();
		ambientNow = -1;
		lastTime = null;
		ambientLength = 0;
		const key = trailers[0]?.key;
		if (!key || !settings.current.trailerAutoplay || settings.current.dataSaver) return;
		if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
		const timer = setTimeout(() => (ambient = key), AMBIENT_AFTER);
		return () => clearTimeout(timer);
	});

	/** The trailer's length: YouTube says it once, and the time on its own after. */
	let ambientLength = 0;

	/**
	 * Where the trailer behind the page is. The picture lifts once the time
	 * has moved AMBIENT_SETTLE seconds past AMBIENT_FROM while playing, and the
	 * trailer loops before YouTube's end screen.
	 */
	function ambientTime(info: { currentTime?: number; duration?: number; playerState?: number }) {
		if (typeof info.playerState === 'number') ambientState(info.playerState);
		if (typeof info.duration === 'number' && info.duration > 0) ambientLength = info.duration;
		const at = info.currentTime;
		if (typeof at !== 'number') return;
		const before = lastTime;
		lastTime = at;
		const duration = ambientLength;
		if (duration && at >= duration - AMBIENT_LOOP) {
			if (looping || duration < AMBIENT_FROM + 10) return;
			looping = true;
			ambientCover();
			command('seekTo', [AMBIENT_FROM, true]);
			return;
		}
		// Back from the end, buffered or not: the next end loops again.
		looping = false;
		const moving = ambientNow === 1 && before !== null && at > before && at > AMBIENT_FROM;
		if (!moving) {
			// Jumped back (a seek) or not playing: watched afresh. The same time
			// said twice is only a report with nothing new.
			if (ambientNow !== 1 || before === null || at < before) movingFrom = null;
			return;
		}
		// A jump ahead is a seek too (the player catching up after buffering),
		// and YouTube shows its controls after one: covered, and settled again.
		if (at - before > AMBIENT_JUMP) {
			ambientCover();
			movingFrom = at;
			return;
		}
		movingFrom ??= before;
		if (at - movingFrom >= AMBIENT_SETTLE && !document.hidden) ambientPlaying = true;
	}

	// A tab in the background pauses the video, and YouTube shows its button
	// as it resumes: the picture is back before that can be seen.
	$effect(() => {
		const onHide = () => {
			if (!document.hidden) return;
			ambientCover();
		};
		document.addEventListener('visibilitychange', onHide);
		return () => document.removeEventListener('visibilitychange', onHide);
	});

	const providers = $derived(detail?.providers);
	const providerGroups = $derived(
		providers
			? [
					{
						label: isReading(item?.kind) ? 'Read' : 'Stream',
						list: uniqueBy(providers.flatrate, (p) => p.id)
					},
					{ label: 'Rent', list: uniqueBy(providers.rent, (p) => p.id) },
					{ label: 'Buy', list: uniqueBy(providers.buy, (p) => p.id) }
				].filter((g) => g.list.length)
			: []
	);
	const hasProviders = $derived(providerGroups.length > 0);
	/** In cinemas, Airing, Ended: one word in the hero for where it stands. */
	const chip = $derived(
		item && !detail?.anilist_only ? releaseChip(item, today, hasProviders, !!detail?.coming) : null
	);
	/** Where to watch is a card of its own for films and shows, said even when empty. */
	const watchCard = $derived(
		!!item &&
			(hasProviders ||
				(!isReading(item.kind) && !detail?.anilist_only && !!detail?.provider_region))
	);
	/** JustWatch's list is TMDB's for films and shows; AniList and reading sites are not. */
	const fromJustWatch = $derived(!!item && !isReading(item.kind) && !detail?.anilist_only);

	/** When it was started and finished, and how often watched again. */
	const history = $derived(detail?.history ?? null);

	/**
	 * The day a film was last watched, when the diary has one. Marking a film
	 * watched asks nothing, so who it was with is said here, of that day.
	 */
	const filmDay = $derived(
		item?.kind === 'movie' && item.entry ? (item.last_watched_at?.slice(0, 10) ?? null) : null
	);
	/** Watched today: the page offers to say who with, while it is fresh. */
	const justWatched = $derived(
		!!filmDay && !!reachable.together && filmDay === new Date().toISOString().slice(0, 10)
	);

	/** Who a show is being watched with, or who a film was watched with. */
	async function sayWith() {
		const t = item;
		if (!t) return;
		if (t.kind === 'movie') {
			if (!filmDay) return;
			const now = await watchedFilmWith(t, filmDay, companions);
			if (!now) return;
			companions = now;
			if (detail && detail.item.id === t.id) {
				detail = { ...detail, item: { ...detail.item, watched_with: now } };
			}
			return;
		}
		const now = await watchShowWith(t, companions);
		if (now) companions = now;
	}
	const others = $derived(uniqueBy(detail?.others ?? [], (o) => o.username));

	function times(n: number): string {
		return n === 1 ? 'once' : n === 2 ? 'twice' : `${n} times`;
	}

	/**
	 * A start or finish day picked on the page moves that day's watches there
	 * at once: nothing asks, and the diary follows.
	 */
	async function moveDay(edge: 'started' | 'finished', day: string) {
		if (!item || !day) return;
		const id = item.id;
		try {
			const res = await api.moveDay(id, edge, day);
			if (detail && detail.item.id === id) detail = { ...detail, history: res.history };
		} catch (e) {
			toasts.error(e);
		}
	}

	async function watchedAgain() {
		if (!item) return;
		const answer = await whenWatched.ask(item.name, 'Watched again', {
			film: item.kind === 'movie',
			confirm: 'Add rewatch'
		});
		if (!answer) return;
		const id = item.id;
		const body =
			answer.when === 'date' && answer.date
				? { watched_at: `${answer.date}T20:00:00Z` }
				: answer.when === 'release' && item.release_date
					? { watched_at: `${item.release_date}T20:00:00Z` }
					: answer.when === 'unknown'
						? { undated: true }
						: {};
		try {
			const res = await api.rewatch(id, body);
			if (detail && detail.item.id === id) detail = { ...detail, history: res.history };
			toasts.push('Rewatch added');
		} catch (e) {
			toasts.error(e);
		}
	}

	/** The last time through goes: Undo puts its watches back as they were. */
	async function takeBackRewatch() {
		if (!item) return;
		const id = item.id;
		try {
			const res = await api.takeBackRewatch(id);
			if (detail && detail.item.id === id) detail = { ...detail, history: res.history };
			toasts.undoable('Rewatch taken back', async () => {
				const back = await api.restoreRewatch(id, res.taken);
				if (detail && detail.item.id === id) detail = { ...detail, history: back.history };
			});
		} catch (e) {
			toasts.error(e);
		}
	}

	/** The rewatch count opens what can be done with it. */
	function rewatchMenu(e: MouseEvent) {
		const button = e.currentTarget as HTMLElement;
		showFrom(
			button,
			{
				items: () => [
					{ label: 'Watched it again', icon: 'repeat', run: watchedAgain },
					{ label: 'Take back a rewatch', icon: 'undo', run: takeBackRewatch }
				]
			},
			e
		);
	}

	/*
	 * YouTube will not play some trailers inside another site: those it
	 * age-restricts, and those whose owner turned embedding off. The player
	 * says so through messages to this page, and then the trailer is offered
	 * on YouTube itself, where it plays.
	 */
	let blocked = $state<string | null>(null);
	let frame: HTMLIFrameElement | undefined = $state();

	$effect(() => {
		const onMessage = (e: MessageEvent) => {
			if (!/^https:\/\/www\.youtube(-nocookie)?\.com$/.test(e.origin)) return;
			let data: { event?: string; info?: unknown } | null;
			try {
				data = typeof e.data === 'string' ? JSON.parse(e.data) : e.data;
			} catch {
				return;
			}
			const behind = !!ambientFrame && e.source === ambientFrame.contentWindow;
			// The player's state, said either way it reports it.
			const info = data?.info as { playerState?: number } | number | undefined;
			const state = typeof info === 'number' ? info : info?.playerState;
			if (behind && data?.event === 'onStateChange' && typeof state === 'number') {
				ambientState(state);
			}
			if (behind && data?.event === 'infoDelivery' && info && typeof info === 'object') {
				ambientTime(info as { currentTime?: number; duration?: number });
			}
			if (data?.event !== 'onError') return;
			// The trailer behind the page goes quietly; the one opened says so.
			if (behind) ambient = null;
			else if (trailerOpen) blocked = trailerOpen;
		};
		window.addEventListener('message', onMessage);
		return () => window.removeEventListener('message', onMessage);
	});

	/**
	 * Ask the player to report its errors, as YouTube's own script would, and
	 * for the trailer behind the page, when it starts playing.
	 */
	function listen(player: HTMLIFrameElement | undefined = frame) {
		const target = player?.contentWindow;
		if (!target) return;
		const origin = 'https://www.youtube-nocookie.com';
		target.postMessage(JSON.stringify({ event: 'listening', id: 1, channel: 'widget' }), origin);
		for (const name of player === ambientFrame ? ['onError', 'onStateChange'] : ['onError']) {
			target.postMessage(
				JSON.stringify({ event: 'command', func: 'addEventListener', args: [name], id: 1 }),
				origin
			);
		}
	}

	function play(key: string) {
		blocked = null;
		trailerOpen = key;
	}

	let markingAll = $state(false);
	/** Bumped to remount the season list after a whole-show change. */

	async function markAllWatched() {
		if (!item) return;
		const answer = await whenWatched.ask(item.name, 'Every aired episode');
		if (!answer) return;
		markingAll = true;
		try {
			const { item: updated } = await api.setShowWatched(item.id, true, answer);
			await refreshAfterEpisodes(updated);
			seasonsVersion++;
			toasts.push(
				updated.watched_episodes
					? `Marked ${updated.watched_episodes} episodes watched`
					: 'Nothing has aired yet'
			);
		} catch (e) {
			toasts.error(e);
		} finally {
			markingAll = false;
		}
	}

	/** A film still to come can be announced on its day, as a show's episodes are. */
	const comingFilm = $derived(
		item?.kind === 'movie' && (!item.release_date || item.release_date >= today)
	);

	async function toggleNotify() {
		if (!item?.entry) return;
		const notify = !item.entry.notify;
		try {
			const { item: updated } = await api.track(item.id, { notify });
			updateItem(updated);
			const film = item.kind === 'movie';
			toasts.push(
				notify
					? film
						? 'Alert on for its release'
						: 'Alerts on for new episodes'
					: film
						? 'Alert off for this film'
						: 'Alerts off for this show'
			);
		} catch (e) {
			toasts.error(e);
		}
	}

	async function markFilmWatched() {
		if (!item) return;
		try {
			const { item: updated } = await api.track(item.id, { status: 'completed' });
			updateItem(updated);
			toasts.push('Marked as watched');
		} catch (e) {
			toasts.error(e);
		}
	}
</script>

<!-- A note on any title, from the hero: filled when there is one. -->
{#snippet noteButton()}
	<button
		class="btn icon note-button"
		class:has-note={!!savedNote}
		title={savedNote ? 'Your note' : 'Add a note'}
		aria-label={savedNote ? 'Your note' : 'Add a note'}
		aria-expanded={noting}
		onclick={openNote}
	>
		<Icon name="pencil" size={17} />
	</button>
{/snippet}

{#snippet providerGroup(label: string, list: Provider[])}
	{#if list.length}
		<div class="pgroup">
			<span class="eyebrow">{label}</span>
			<div class="logos">
				{#each list as p (p.id)}
					{@const href = p.url ?? providerLink(p.name, item?.name ?? '')}
					<a
						class="plogo"
						class:mark={!!p.color && !!p.logo_path}
						class:named={!p.logo_path}
						style:--brand={p.color}
						{href}
						target="_blank"
						rel="noreferrer noopener"
						title="Find {item?.name ?? ''} on {p.name}"
					>
						{#if p.logo_path}
							<img src={img(p.logo_path, 'w92')} alt={p.name} loading="lazy" />
						{:else}
							<span>{p.name}</span>
						{/if}
					</a>
				{/each}
			</div>
		</div>
	{/if}
{/snippet}

{#snippet otherList()}
	<ul>
		{#each others as o (o.username)}
			<li>
				<a href="/people/{encodeURIComponent(o.username)}">
					<Avatar src={o.avatar} name={o.display_name ?? o.username} size={36} />
					<span class="who">
						<strong>{o.display_name ?? o.username}</strong>
						<span class="what">
							<span class="status-tag" data-status={o.status}>
								<Icon name={STATUS_ICON[o.status]} size={12} />
								{statusLabel(o.status, item?.kind)}
							</span>
							{#if o.rating !== null}
								· <Icon name="star" size={11} filled />
								<Score value={o.rating} />
							{/if}
							{#if o.favourite}
								· <Icon name="heart" size={11} filled />
							{/if}
						</span>
					</span>
				</a>
			</li>
		{/each}
	</ul>
{/snippet}

{#snippet dayEdit(label: string, edge: 'started' | 'finished', day: string)}
	<span class="day-edit">
		<span class="faint">{label}</span>
		<DatePicker
			inline
			value={day}
			max={today}
			label="{label}, change the day"
			onchange={(next) => moveDay(edge, next)}
		>
			<span class="day">{prettyDate(day)}</span>
		</DatePicker>
	</span>
{/snippet}

<svelte:head>
	<title>{item ? `${item.name} · ${NAME}` : error ? `${error.heading} · ${NAME}` : NAME}</title>
</svelte:head>

{#if loading && !detail}
	<div class="page waiting"><Spinner label="Loading" /></div>
{:else if error}
	<div class="page">
		<Empty art={error.missing ? 'lost' : 'failed'} title={error.title} hint={error.hint}>
			{#if !error.missing}
				<button class="btn primary" onclick={() => load(titleId)}>Try again</button>
			{/if}
			<a class="btn" class:primary={error.missing} href="/">Go home</a>
		</Empty>
	</div>
{:else if detail && item}
	<article
		class="title-page"
		class:tinted={!!accent}
		style:--poster-accent={accent?.accent}
		style:--poster-ink={accent ? inkFor(accent.accent) : undefined}
		style:--accent-soft={accent
			? `color-mix(in srgb, ${accent.accent} 18%, transparent)`
			: undefined}
		style:--page-shade={accent?.shade ?? 'var(--bg)'}
	>
		<header class="hero" class:pictured={!!item.backdrop_path} class:book={isBook}>
			{#if item.backdrop_path}
				<!-- A phone takes the smaller picture: the large one was 300 kB
				     for a screen 412 across. -->
				<img
					class="backdrop"
					class:under={ambientPlaying}
					class:held={backdropHeld}
					use:takeOver
					src={img(item.backdrop_path, 'w1280')}
					srcset="{img(item.backdrop_path, 'w780')} 780w, {img(item.backdrop_path, 'w1280')} 1280w"
					sizes="100vw"
					alt=""
					fetchpriority="high"
				/>
			{:else if isBook}
				<!-- A book is lit by its cover's colour, on paper: its cover is
				     drawn as the book itself, not stretched behind it. -->
				<div class="book-light" aria-hidden="true"></div>
			{:else if item.poster_path}
				<!-- No picture of its own: its poster, blurred, gives the page its colour. -->
				<img class="wash" src={img(item.poster_path, 'w92')} alt="" />
			{/if}
			{#if ambient && !trailerOpen && item.backdrop_path}
				<div class="ambient" aria-hidden="true">
					<!-- YouTube plays most trailers only for a page that says where it
					     is, as the trailer player below does. -->
					<iframe
						bind:this={ambientFrame}
						onload={() => listen(ambientFrame)}
						src="https://www.youtube-nocookie.com/embed/{ambient}?autoplay=1&mute=1&controls=0&playsinline=1&rel=0&disablekb=1&iv_load_policy=3&fs=0&start={AMBIENT_FROM}&enablejsapi=1"
						title="Trailer"
						tabindex="-1"
						referrerpolicy="strict-origin-when-cross-origin"
						allow="autoplay; encrypted-media"
					></iframe>
				</div>
			{/if}
			<div class="veil" aria-hidden="true"></div>

			<div class="hero-inner">
				<div class="poster-slot" style:view-transition-name="poster-t{item.id}">
					{#if isBook}
						<BookCover
							src={img(item.poster_path, 'w342')}
							srcset={item.poster_path
								? `${img(item.poster_path, 'w342')} 342w, ${img(item.poster_path, 'w500')} 500w`
								: undefined}
							sizes="(max-width: 600px) 120px, (max-width: 860px) 170px, 250px"
							name={item.name}
							author={detail.authors?.[0] ?? null}
							pages={item.pages}
						/>
					{:else if item.poster_path}
						<img src={img(item.poster_path, 'w342')} alt="Poster for {item.name}" />
					{/if}
				</div>

				<div class="hero-text">
					{#if item.logo_path}
						<!-- The logo is the name: the heading holds it, so the page still has one. -->
						<h1 class="logo-heading">
							<img
								class="logo"
								src={img(item.logo_path, 'w500')}
								alt={item.name}
								fetchpriority="high"
							/>
						</h1>
					{:else}
						{#if isBook && seriesLine}
							<!-- Its place in the series; with the series' books listed below,
							     a click goes to them. -->
							{#if seriesBooks.length}
								<a class="eyebrow series-line" href="#series">{seriesLine}</a>
							{:else}
								<span class="eyebrow series-line">{seriesLine}</span>
							{/if}
						{/if}
						<h1>{item.name}</h1>
					{/if}

					{#if detail.tagline}
						<p class="tagline">{detail.tagline}</p>
					{/if}

					{#if detail.authors?.length}
						<!-- A book's authors have no page here: a name opens their books. -->
						{@const writers = detail.authors.slice(0, 3)}
						<p class="byline">
							by
							{#each writers as name, i (name)}{#if i > 0}{i === writers.length - 1
										? ' and '
										: ', '}{/if}<a href="/search?q={encodeURIComponent(name)}&type=books">{name}</a
								>{/each}
						</p>
					{:else if authors.length}
						<p class="byline">
							by
							{#each authors as a, i (a.id)}{#if i > 0}{i === authors.length - 1
										? ' and '
										: ', '}{/if}<a href="/person/{a.id}">{a.name}</a>{/each}
						</p>
					{/if}

					<!-- Each fact carries its dot in its own left margin, which the
					     line's edge cuts off: no line starts or ends with one. -->
					<div class="meta">
						<div class="meta-flow">
							{#if chip || metaLine.length}
								<span class="lead">
									{#if chip}<span class="state-chip">{chip}</span>{/if}
									{metaLine[0] ?? ''}
								</span>
							{/if}
							{#each metaLine.slice(1) as bit (bit)}
								<span>{bit}</span>
							{/each}
						</div>
					</div>

					<Scores {scores} />
					<KeepersLine titleId={item.id} kind={item.kind} status={item.entry?.status ?? null} />

					<!-- Status, rating, favourite and shelves at hand; everything else,
					     Remove last, behind the "…". -->
					<div class="actions">
						<!-- The shelf and the note are icons beside the rest: named, each
						     was as wide as the status, and the row read as six buttons. -->
						<TrackControls
							{item}
							onchange={updateItem}
							onepisodes={async (updated) => {
								await refreshAfterEpisodes(updated);
								seasonsVersion++;
							}}
							more={moreItems}
						>
							<AddToShelf bind:this={shelfPicker} titleId={item.id} name={item.name} />
							{#if item.entry}{@render noteButton()}{/if}
						</TrackControls>
						{#if !item.entry}
							<AddToShelf titleId={item.id} name={item.name} />
							{@render noteButton()}
							{#if reachable.recommend}
								<button
									class="btn icon"
									title="Recommend"
									aria-label="Recommend"
									onclick={() => recommendTitle(item)}
								>
									<Icon name="share" size={17} />
								</button>
							{/if}
						{/if}
					</div>

					{#if companions.length || justWatched}
						<button
							class="with-line hit"
							title={item.kind === 'movie'
								? 'Who you watched it with'
								: 'Who you are watching it with'}
							onclick={sayWith}
						>
							<Icon name="users" size={14} />
							{companions.length ? withLine(companions) : 'Watched with…'}
						</button>
					{/if}

					{#if isReading(item.kind) && item.entry}
						<div class="reading"><ChapterCount {item} onchange={updateItem} /></div>
					{:else if item.total_episodes > 0 && item.entry}
						<a class="progress-line hit" href="#seasons">
							<span class="bar">
								<i style:width="{(item.watched_episodes / item.total_episodes) * 100}%"></i>
							</span>
							<span class="count">{item.watched_episodes} of {item.total_episodes}</span>
							{#if detail.next_up}
								<span class="next">
									Up next
									<strong>
										{episodeCode(detail.next_up.season_number, detail.next_up.episode_number)}
									</strong>
									{#if detail.next_up.air_date && detail.next_up.air_date > today}
										· {prettyDate(detail.next_up.air_date)}
										· {airTime(detail.next_up.air_at)}
									{/if}
								</span>
							{/if}
						</a>
					{/if}

					{#if history && (history.started || history.finished || history.rewatches > 0)}
						<p class="history">
							{#if history.started && history.started === history.finished}
								{@render dayEdit(
									isReading(item.kind) ? 'Read' : 'Watched',
									'finished',
									history.finished
								)}
							{:else}
								{#if history.started}
									{@render dayEdit('Started', 'started', history.started)}
								{/if}
								{#if history.finished}
									{@render dayEdit('Finished', 'finished', history.finished)}
								{/if}
							{/if}
							{#if history.rewatches > 0}
								<button type="button" class="rewatched" aria-haspopup="menu" onclick={rewatchMenu}>
									<Icon name="repeat" size={13} />
									Rewatched {times(history.rewatches)}
								</button>
							{/if}
						</p>
					{/if}

					{#if isBook && item.overview}
						<!-- What the book is about, with the book: under its name and
						     its buttons, as on the back of its cover. -->
						<div class="blurb">
							<p class:clamped={!overviewOpen} use:cut>{item.overview}</p>
							{#if blurbCut && !overviewOpen}
								<button class="more-text hit" onclick={() => (overviewOpen = true)}>More</button>
							{/if}
						</div>
					{/if}
				</div>

				{#if isBook && (facts.length || links.length)}
					<!-- A book's facts stand beside it: it has no crew or studios to
					     share a Details section with. -->
					<aside class="book-facts" aria-labelledby="book-facts-title">
						<h2 class="eyebrow" id="book-facts-title">Information</h2>
						{#if facts.length}
							<dl>
								{#each facts as [label, value] (label)}
									<div class="fact">
										<dt>{label}</dt>
										<dd>{value}</dd>
									</div>
								{/each}
							</dl>
						{/if}
						{#if links.length}
							<ul class="elsewhere" aria-label="{item.name} elsewhere">
								{#each links as link (link.site)}
									<li>
										<a class="chip" href={link.url} target="_blank" rel="noreferrer noopener">
											{link.site}
											<Icon name="external" size={12} />
										</a>
									</li>
								{/each}
							</ul>
						{/if}
					</aside>
				{/if}
			</div>
		</header>

		<div class="page body">
			<Later>
				{#if item.overview && !isBook}
					<section class="block">
						<p class="overview" class:clamped={!overviewOpen}>{item.overview}</p>
						{#if !overviewOpen && item.overview.length > 260}
							<button class="more-text hit" onclick={() => (overviewOpen = true)}>More</button>
						{/if}
					</section>
				{/if}

				{#if relatedScreens.length || basedOn.length || alsoMade.length}
					<!-- Linked, never ordered: a remake's original, the film a series
						     came from, the book a film was made from. -->
					<section class="block related-line" aria-label="Related">
						<span class="eyebrow">Related</span>
						<ul>
							{#each relatedScreens as r (r.kind + r.tmdb_id)}
								{@const href = titleHref({ id: r.id, kind: r.kind, tmdb_id: r.tmdb_id })}
								<li>
									<span class="faint">{RELATION_WORD[r.relation] ?? 'Related'}</span>
									{#if href}<a {href}>{r.name}</a>{:else}{r.name}{/if}
									{#if r.year}<span class="faint">({r.year})</span>{/if}
								</li>
							{/each}
							{#each basedOn as b (titleKey(b))}
								{@const href = titleHref(b)}
								<li>
									<span class="faint">Based on</span>
									{#if href}<a {href}>{b.name}</a>{:else}{b.name}{/if}
									{#if b.year}<span class="faint">({b.year})</span>{/if}
									<button
										class="btn icon ghost tiny"
										aria-label="More for {b.name}"
										onclick={(e) => showFrom(e.currentTarget, adaptationMenu(b), e)}
									>
										<Icon name="more" size={14} />
									</button>
								</li>
							{/each}
							{#each alsoMade as a (titleKey(a))}
								{@const href = titleHref(a)}
								<li>
									<span class="faint">Also adapted as</span>
									{#if href}<a {href}>{a.name}</a>{:else}{a.name}{/if}
									{#if a.year}<span class="faint">({a.year})</span>{/if}
								</li>
							{/each}
						</ul>
					</section>
				{/if}

				{#if franchise}
					<WatchOrderCard {franchise} onopen={openOrder} />
				{/if}

				{#if watchCard || others.length}
					<div class="duo">
						{#if watchCard && providers}
							<section class="duo-part" aria-labelledby="where-title">
								<div class="section-head">
									<h2 id="where-title">
										{isReading(item.kind) ? 'Where to read' : 'Where to watch'}
									</h2>
									{#if fromJustWatch}<span class="region">{detail.provider_region}</span>{/if}
								</div>
								<div class="card mini-card">
									{#if hasProviders}
										<div class="providers">
											{#each providerGroups as group (group.label)}
												{@render providerGroup(group.label, group.list)}
											{/each}
										</div>
									{:else}
										<p class="nowhere">
											<Icon
												name={nowhereLine(item, today) === 'In cinemas' ? 'ticket' : 'tv'}
												size={16}
											/>
											{nowhereLine(item, today)}
										</p>
									{/if}
									{#if fromJustWatch}
										<a
											class="attribution"
											href={providers.link ?? 'https://www.justwatch.com'}
											target="_blank"
											rel="noreferrer noopener">Availability by JustWatch</a
										>
									{/if}
								</div>
							</section>
						{/if}
						{#if others.length}
							<section class="duo-part" aria-labelledby="others-title">
								<div class="section-head"><h2 id="others-title">On {NAME}</h2></div>
								<div class="card mini-card others">{@render otherList()}</div>
							</section>
						{/if}
					</div>
				{/if}

				<!-- A note is nothing on the page until there is one: the hero's pencil
				     opens it. Saved, it reads as text and a click edits it. -->
				{#if noting || noteDraft !== null || savedNote}
					<section class="block notes" id="note" aria-labelledby="note-title">
						<div class="section-head"><h2 id="note-title">Your note</h2></div>
						{#if noting || noteDraft !== null}
							<div class="card note-card">
								<!-- svelte-ignore a11y_autofocus -->
								<textarea
									bind:this={noteBox}
									rows="3"
									maxlength="2000"
									autofocus={noting}
									aria-label="Your note on {item.name}"
									placeholder={isReading(item.kind)
										? 'What stayed with you, where you left off.'
										: 'What stayed with you, who you watched it with, where you left off.'}
									value={noteText}
									oninput={(e) => (noteDraft = e.currentTarget.value)}
									onkeydown={(e) => {
										if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) void saveNote();
										if (e.key === 'Escape') closeNote();
									}}></textarea>
								<div class="note-actions">
									{#if !item.entry}
										<p class="note-hint">
											Saving adds it to your library as {statusLabel('planned', item.kind)}.
										</p>
									{/if}
									<button class="btn ghost small" onclick={closeNote}>Cancel</button>
									<button
										class="btn primary small"
										disabled={savingNote || noteText.trim() === savedNote}
										onclick={saveNote}
									>
										{noteText.trim() || !savedNote ? 'Save' : 'Remove note'}
									</button>
								</div>
							</div>
						{:else}
							<button class="note-text" title="Edit your note" onclick={openNote}
								>{savedNote}</button
							>
						{/if}
					</section>
				{/if}
			</Later>

			<!-- Outside Later: the series line over the name scrolls here, so it
			     is on the page from the start. -->
			{#if seriesBooks.length && series}
				<section class="block" id="series">
					<Rail title={series.name}>
						{#each seriesBooks as book (book.hardcover_id)}
							<Poster
								kind="book"
								ref={{ hardcover_id: book.hardcover_id }}
								name={book.name}
								posterPath={book.poster_path}
								year={book.year}
								note={book.position === series.position
									? 'This book'
									: `Book ${place(book.position)}`}
							/>
						{/each}
					</Rail>
				</section>
			{/if}

			<Later room="300px">
				{#if item.kind === 'tv' && detail.seasons.length}
					<section class="block" id="seasons">
						<div class="section-head">
							<h2>Episodes</h2>
							<div class="episode-tools">
								{#if episodeOrders.length}
									<Select
										compact
										label="Episode order"
										value={episodeOrder}
										options={episodeOrderOptions}
										onchange={(v) => (episodeOrder = v)}
									/>
								{/if}
								<button class="btn ghost small" disabled={markingAll} onclick={markAllWatched}>
									<Icon name="check" size={14} />
									Mark all watched
								</button>
							</div>
						</div>
						{#if episodeOrder}
							<EpisodeOrderList
								titleId={item.id}
								group={episodeOrder}
								onprogress={refreshAfterEpisodes}
							/>
						{:else}
							<EpisodeBoard
								titleId={item.id}
								version={seasonsVersion * 100_000 + item.watched_episodes}
							/>
							{#key `${item.id}-${seasonsVersion}`}
								<SeasonList
									titleId={item.id}
									fallbackStill={item.backdrop_path}
									fallbackPoster={item.poster_path}
									seasons={detail.seasons}
									ratings={detail.ratings ?? []}
									initialSeason={detail.next_up?.season_number ?? null}
									onprogress={refreshAfterEpisodes}
								/>
							{/key}
						{/if}
					</section>
				{/if}
			</Later>

			<Later room="300px">
				{#if cast.length}
					<section class="block">
						<Rail title="Cast" width="108px">
							{#snippet action()}
								{#if cast.length > CAST_SHOWN}
									<button class="see-all hit" onclick={() => (castAll = !castAll)}>
										{castAll ? 'Show fewer' : `Show all ${cast.length}`}
									</button>
								{/if}
							{/snippet}
							{#each castShown as person (person.id)}
								<a class="person" href="/person/{person.id}">
									<div class="face">
										{#if person.profile_path}
											<img src={img(person.profile_path, 'w185')} alt="" loading="lazy" />
										{:else}
											<!-- No portrait: the title's backdrop, cropped by name, under
											     their initials, so a row of them never repeats one picture. -->
											<Monogram
												name={person.name}
												backdrop={img(item.backdrop_path, 'w300') ?? poster}
												badge="Actor"
											/>
										{/if}
										{#if person.episodes}
											<span class="eps"
												>{person.episodes} {person.episodes === 1 ? 'ep.' : 'eps.'}</span
											>
										{/if}
									</div>
									<span class="pname">{person.name}</span>
									{#if person.character}<span class="role faint">{person.character}</span>{/if}
								</a>
							{/each}
						</Rail>
					</section>
				{/if}
			</Later>

			<Later room="300px">
				{#if onScreen.length}
					<section class="block">
						<Rail title="On screen">
							{#each onScreen as other (titleKey(other))}
								<Poster
									kindBadge
									kind={other.kind}
									ref={other}
									name={other.name}
									posterPath={other.poster_path}
									year={other.year}
									status={other.in_library}
									menu={adaptationMenu(other)}
								/>
							{/each}
						</Rail>
					</section>
				{/if}

				{#if trailers.length}
					<section class="block">
						{#if playing}
							<div class="player">
								{#if blocked === playing.key}
									<div class="blocked">
										<p>This trailer only plays on YouTube.</p>
										<a
											class="btn primary"
											href="https://www.youtube.com/watch?v={playing.key}"
											target="_blank"
											rel="noreferrer noopener"
										>
											<Icon name="external" size={15} />
											Watch on YouTube
										</a>
									</div>
								{:else}
									<!-- YouTube refuses to play (error 153) without knowing which site
									     embeds it, and the site sends no referrer anywhere else, so this
									     one frame gets the address of Frog and nothing more. A new frame
									     for each trailer: changing one frame's address would add a step
									     to Back for every trailer played. -->
									{#key playing.key}
										<iframe
											bind:this={frame}
											onload={() => listen()}
											src="https://www.youtube-nocookie.com/embed/{playing.key}?autoplay=1&enablejsapi=1"
											title={playing.name}
											referrerpolicy="strict-origin-when-cross-origin"
											allow="accelerometer; autoplay; clipboard-write; encrypted-media; picture-in-picture"
											allowfullscreen
										></iframe>
									{/key}
								{/if}
							</div>
							<a
								class="on-youtube faint"
								href="https://www.youtube.com/watch?v={playing.key}"
								target="_blank"
								rel="noreferrer noopener"
							>
								<Icon name="external" size={12} />
								Open on YouTube
							</a>
						{/if}
						<Rail title={trailers.length === 1 ? 'Trailer' : 'Trailers'} wide>
							{#each trailers as t (t.key)}
								<button
									class="trailer"
									class:on={trailerOpen === t.key}
									aria-pressed={trailerOpen === t.key}
									onclick={() => play(t.key)}
								>
									{#if item.backdrop_path}
										<img
											class="still"
											src={img(item.backdrop_path, 'w780')}
											alt=""
											loading="lazy"
										/>
									{/if}
									<span class="sheen" aria-hidden="true"></span>
									<span class="play" aria-hidden="true">
										<svg viewBox="0 0 24 24" width="22" height="22" fill="currentColor">
											<path
												d="M8 5.14v13.72a1 1 0 0 0 1.5.86l11-6.86a1 1 0 0 0 0-1.72l-11-6.86A1 1 0 0 0 8 5.14z"
											/>
										</svg>
									</span>
									<span class="tname">{t.name}</span>
									<span class="tkind">{t.kind}</span>
								</button>
							{/each}
						</Rail>
					</section>
				{/if}
			</Later>

			<Later room="300px">
				<!-- Who made it and the facts of it: reference, so it comes last but one,
				     in groups with room between them. -->
				{#if !isBook && (crew.length || shownStudios.length || facts.length || links.length)}
					<section class="block details" aria-labelledby="details-title">
						<div class="section-head"><h2 id="details-title">Details</h2></div>
						<div class="details-grid">
							<div class="details-made">
								{#if crew.length}
									<div class="group">
										<h3 class="eyebrow">Crew</h3>
										<ul class="crew-list">
											{#each crewAll ? crew : crew.slice(0, CREW_SHOWN) as c (c.id)}
												<li>
													<a href="/person/{c.id}" class="crew-item">
														<strong>{c.name}</strong>
														<span>{c.jobs.join(', ')}</span>
													</a>
												</li>
											{/each}
										</ul>
										{#if crew.length > CREW_SHOWN}
											<button class="chip show-all" onclick={() => (crewAll = !crewAll)}>
												{crewAll ? 'Show fewer' : `Show all ${crew.length}`}
											</button>
										{/if}
									</div>
								{/if}
								{#if shownStudios.length}
									<!-- One shape for every studio: its logo when it has one, else its name. -->
									<div class="group">
										<h3 class="eyebrow">{shownStudios.length === 1 ? 'Studio' : 'Studios'}</h3>
										<ul class="studio-row">
											{#each allStudios ? shownStudios : shownStudios.slice(0, STUDIOS_SHOWN) as s (s.id)}
												{@const logo = img(s.logo_path, 'w185')}
												<li>
													<a
														href="/studio/{s.id}"
														class="studio-chip"
														title={s.country ? `${s.name} · ${s.country}` : s.name}
														aria-label={s.name}
													>
														{#if logo}
															<img src={logo} alt="" loading="lazy" decoding="async" />
														{:else}
															<span>{s.name}</span>
														{/if}
													</a>
												</li>
											{/each}
											{#if !allStudios && shownStudios.length > STUDIOS_SHOWN}
												<li>
													<button
														class="studio-chip more-studios"
														onclick={() => (allStudios = true)}
													>
														<span>{shownStudios.length - STUDIOS_SHOWN} more</span>
													</button>
												</li>
											{/if}
										</ul>
									</div>
								{/if}
							</div>
							{#if facts.length || links.length}
								<div class="group facts">
									<h3 class="eyebrow">Information</h3>
									{#if facts.length}
										<dl>
											{#each facts as [label, value] (label)}
												<div class="fact">
													<dt>{label}</dt>
													<dd>{value}</dd>
												</div>
											{/each}
										</dl>
									{/if}
									{#if links.length}
										<ul class="elsewhere" aria-label="{item.name} elsewhere">
											{#each links as link (link.site)}
												<li>
													<a class="chip" href={link.url} target="_blank" rel="noreferrer noopener">
														{link.site}
														<Icon name="external" size={12} />
													</a>
												</li>
											{/each}
										</ul>
									{/if}
								</div>
							{/if}
						</div>
					</section>
				{/if}

				{#if recommendations.length}
					<section class="block">
						{#snippet viewMore()}<a class="see-all hit" href="/t/{titleId}/more">View more</a
							>{/snippet}
						<Rail title="More like this" action={viewMore}>
							{#each recommendations as rec (titleKey(rec))}
								<Poster
									kind={rec.kind}
									ref={rec}
									name={rec.name}
									posterPath={rec.poster_path}
									year={rec.year}
									status={rec.in_library}
								/>
							{/each}
						</Rail>
					</section>
				{/if}
			</Later>
		</div>
	</article>
	{#if orderOpen && franchise}
		{#await orderView() then { default: WatchOrderView }}
			<WatchOrderView {franchise} onclose={closeOrder} />
		{/await}
	{/if}
{/if}

<style>
	/* The note is written on a card of its own: a quiet field, its buttons
	   under it, nothing outlined but the card. */
	.note-card {
		max-width: 76ch;
		padding: 14px 16px 12px;
	}

	.note-card textarea {
		display: block;
		width: 100%;
		min-height: 84px;
		padding: 0;
		border: none;
		background: none;
		color: var(--text);
		font: inherit;
		line-height: 1.6;
		resize: vertical;
		outline: none;
	}

	.note-card:focus-within {
		border-color: var(--line-strong);
	}

	.note-hint {
		margin-right: auto;
		font-size: 0.8rem;
		color: var(--text-dim);
	}

	/* The pencil fills with the accent once there is a note to read. */
	.note-button.has-note {
		color: var(--accent);
	}

	.note-actions {
		display: flex;
		justify-content: flex-end;
		gap: 10px;
		max-width: 76ch;
		margin-top: 10px;
	}

	.title-page.tinted {
		--accent: var(--poster-accent);
		--accent-ink: var(--poster-ink);
		/* The poster's colour comes with an ink that reads on it as it is. */
		--accent-deepen: 0%;
	}

	:global(:root[data-tone='light']) .veil {
		--veil: var(--bg);
	}

	/* On a light page a pale poster colour would vanish as text and icons:
	   darken it, and put white on it. */
	:global(:root[data-tone='light']) .title-page.tinted {
		--accent: color-mix(in oklab, var(--poster-accent) 58%, #000);
		--accent-ink: #fff;
	}

	/* The light behind the page shows below the picture, as on every page. */
	.title-page {
		min-height: 100dvh;
	}

	/* The poster's dark companion sits behind the artwork, which is what makes
	   two different films feel like two different pages. It fades into the
	   light below, so nothing shows a seam. */
	.hero {
		position: relative;
		isolation: isolate;
		background: linear-gradient(var(--page-shade) 40%, transparent);
		padding: calc(var(--header-h) + 56px) var(--page-pad) 32px;
	}

	/* With a picture, the picture is the page: it fills the screen, and the
	   words sit on it where the poster was. */
	.hero.pictured {
		/* The picture's height, from the screen alone: tall, with the start
		   of the page still in sight below it. */
		--picture-h: 78vh;
		display: flex;
		align-items: flex-end;
		min-height: var(--picture-h);
		padding: 140px var(--page-pad) 56px;
		background: transparent;
	}

	.hero.pictured .hero-inner {
		width: 100%;
		min-height: 0;
	}

	.hero.pictured .poster-slot {
		display: none;
	}

	/* A title with no picture: its poster's smallest copy, stretched and
	   softened past recognising, fills the hero with its colours and fades into
	   the page. Stretching does most of the blurring, so the filter stays
	   small; drawn once, nothing blurs again while the page scrolls. */
	.wash {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		z-index: -2;
		filter: blur(18px) saturate(1.6) brightness(0.9);
		opacity: 1;
		mask-image: linear-gradient(to top, transparent 0, #000 45%);
		pointer-events: none;
		animation: backdrop-in 1100ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
	}

	:global(:root[data-tone='light']) .wash {
		filter: blur(18px) saturate(1.2) brightness(1.1);
		opacity: 0.45;
	}

	/* As tall as the screen says, never as tall as the words over it: a hero
	   that grew or shrank by a line when a status or rating was saved zoomed
	   the picture with it. Past it, the page; its bottom fades anyway. */
	.backdrop {
		position: absolute;
		inset: 0 0 auto;
		width: 100%;
		height: var(--picture-h, 100%);
		object-fit: cover;
		object-position: center 18%;
		z-index: -2;
		/* The picture fades out itself, so its edge never shows as a line where
		   the page begins. */
		mask-image: linear-gradient(to top, transparent 0, #000 36%);
		animation: backdrop-in 1100ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
	}

	/* Already on screen when the page started (`lib/held.ts`). */
	.backdrop.held {
		animation: none;
	}

	/* What the page lays over it comes in instead, rather than at once. */
	.backdrop.held ~ .veil {
		animation: veil-in 600ms ease backwards;
	}

	@keyframes veil-in {
		from {
			opacity: 0;
		}
	}

	/* The trailer behind the hero: cut to cover like the picture, faded the
	   same way at the bottom, out of reach of the pointer. */
	.ambient {
		position: absolute;
		inset: 0 0 auto;
		height: var(--picture-h, 100%);
		overflow: hidden;
		pointer-events: none;
		mask-image: linear-gradient(to top, transparent 0, #000 36%);
		/* Under the picture, never hidden itself: a browser pauses a muted
		   video nobody can see, and YouTube flashes its button on resuming. */
		z-index: -3;
	}

	/* The picture lifts off once the trailer's time has moved past its start,
	   so the player's own buttons and its loading screen are never seen. It only
	   fades on the way out: when the player stops, it is back at once, before
	   YouTube can draw a button. */
	.backdrop.under {
		opacity: 0;
		transition: opacity 700ms ease;
	}

	/* Larger than the hero on every side: YouTube's title along the top and
	   its mark in the corner fall outside it. */
	.ambient iframe {
		position: absolute;
		top: 50%;
		left: 50%;
		width: max(100%, 177.78vh);
		height: max(100%, 56.25vw);
		border: 0;
		transform: translate(-50%, -50%) scale(1.3);
	}

	@keyframes backdrop-in {
		from {
			opacity: 0;
			transform: scale(1.05);
		}
	}

	/* The poster, then the words, rise in after the picture. */
	.poster-slot {
		animation: rise-in 520ms cubic-bezier(0.2, 0.8, 0.2, 1) 80ms backwards;
	}

	.hero-text > :global(*) {
		animation: rise-in 520ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
	}

	.hero-text > :global(*:nth-child(2)) {
		animation-delay: 60ms;
	}

	.hero-text > :global(*:nth-child(3)) {
		animation-delay: 110ms;
	}

	.hero-text > :global(*:nth-child(n + 4)) {
		animation-delay: 160ms;
	}

	@keyframes rise-in {
		from {
			opacity: 0;
			transform: translateY(12px);
		}
	}

	/* Shade behind the words, on the left where they sit, fading out with
	   the picture: the poster's own dark colour under light words, the page's
	   pale one under dark words. */
	.veil {
		--veil: var(--page-shade);
		position: absolute;
		inset: 0;
		z-index: -1;
		background:
			linear-gradient(to right, color-mix(in srgb, var(--veil) 86%, transparent), transparent 66%),
			linear-gradient(
				to top,
				color-mix(in srgb, var(--veil) 72%, transparent) 0,
				color-mix(in srgb, var(--veil) 40%, transparent) 32%,
				transparent 58%
			);
		mask-image: linear-gradient(to top, transparent 0, #000 28%);
	}

	/* On a phone the words run the picture's whole width, not its left
	   third: the shade comes up from under them instead of in from the side,
	   or the end of a line stood on the bright half of the picture. */
	@media (max-width: 760px) {
		.veil {
			background: linear-gradient(
				to top,
				color-mix(in srgb, var(--veil) 90%, transparent) 0,
				color-mix(in srgb, var(--veil) 70%, transparent) 40%,
				transparent 76%
			);
		}
	}

	.hero-inner {
		max-width: 1440px;
		margin: 0 auto;
		display: flex;
		gap: 36px;
		align-items: flex-end;
		min-height: 360px;
	}

	.poster-slot {
		flex: none;
		width: 210px;
		aspect-ratio: 2 / 3;
		border-radius: var(--radius);
		overflow: hidden;
		box-shadow: var(--shadow-3);
		background: var(--bg-elev-2);
	}

	.poster-slot img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		display: block;
	}

	.hero-text {
		display: flex;
		flex-direction: column;
		gap: 10px;
		min-width: 0;
		padding-bottom: 4px;
	}

	.logo {
		max-width: min(580px, 82vw);
		max-height: 180px;
		margin-bottom: 6px;
		object-fit: contain;
		object-position: left bottom;
		filter: drop-shadow(0 4px 18px rgba(0, 0, 0, 0.6));
	}

	/* On a dark theme a black logo would vanish into the page; a faint light
	   halo keeps its outline without changing a coloured one. */
	:global(:root[data-tone='dark']) .logo {
		filter: drop-shadow(0 0 1px rgb(255 255 255 / 0.45))
			drop-shadow(0 0 14px rgb(255 255 255 / 0.12)) drop-shadow(0 4px 18px rgb(0 0 0 / 0.5));
	}

	.hero h1 {
		font-size: clamp(2.8rem, 6vw, 5rem);
		letter-spacing: -0.045em;
	}

	/* Only the logo inside: no line box of its own to add space. */
	/* A title's page is always longer than the screen. Waiting for it at that
	   height keeps the footer off the screen, where it stood for a moment and
	   was then pushed away. */
	.waiting {
		min-height: 100dvh;
	}

	/* The logo's room is kept before it comes, as tall as a logo may be
	   (`max-height` and its margin), so the words under it never jump. The
	   hero's words sit at its foot, so a shorter logo leaves room over it and
	   nothing moves. */
	.hero h1.logo-heading {
		display: flex;
		align-items: flex-end;
		height: 186px;
		margin: 0;
		line-height: 0;
	}

	.logo-heading .logo {
		display: block;
	}

	/* Beside a poster rather than over a picture: a size down. */
	.hero:not(.pictured) h1 {
		font-size: clamp(2.2rem, 4.2vw, 3.6rem);
	}

	.tagline {
		font-style: italic;
		color: var(--text-dim);
		font-size: 0.95rem;
	}

	.meta {
		overflow: hidden;
		font-size: 0.88rem;
		color: var(--text-dim);
	}

	/* Over a picture the small words keep an edge of their own: the shade
	   under them cannot be dark everywhere a picture is bright. */
	.hero.pictured .meta,
	.hero.pictured .tagline,
	.hero.pictured :global(.keepers) {
		text-shadow:
			0 1px 2px rgb(0 0 0 / 0.55),
			0 0 14px rgb(0 0 0 / 0.45);
	}

	:global(:root[data-tone='light']) .hero.pictured .meta,
	:global(:root[data-tone='light']) .hero.pictured .tagline,
	:global(:root[data-tone='light']) .hero.pictured :global(.keepers) {
		text-shadow: none;
	}

	.hero.pictured .meta .state-chip {
		text-shadow: none;
	}

	.meta-flow {
		--gap: 18px;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		row-gap: 4px;
		margin-left: calc(-1 * var(--gap));
	}

	.meta-flow > span {
		position: relative;
		padding-left: var(--gap);
	}

	.meta-flow > span:not(.lead)::before {
		content: '·';
		/* Said by nothing that reads the page aloud, where that is known. */
		content: '·' / '';
		position: absolute;
		left: 0;
		width: var(--gap);
		text-align: center;
		color: var(--text-faint);
	}

	.byline {
		font-size: 0.98rem;
		color: var(--text-dim);
	}

	.byline a {
		color: var(--text);
		font-weight: 600;
		text-decoration: none;
	}

	.byline a:hover {
		text-decoration: underline;
	}

	/* Every control here is one family: the same height, the same pill, the
	   same surface over the artwork. Only "Add to library" stands out. */
	.actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
		margin-top: 8px;
	}

	.actions :global(.btn),
	.actions :global(.trigger),
	.actions :global(.rating > .chip) {
		height: 42px;
		min-height: 42px;
		padding: 0 16px;
		/* A ring, as every button; over the picture it keeps a frosted fill to read. */
		border: 1px solid color-mix(in srgb, var(--accent) 35%, var(--line-strong));
		border-radius: var(--radius-btn);
		background: color-mix(in srgb, var(--bg) 40%, transparent);
		backdrop-filter: var(--frost);
		color: var(--text);
		font-size: 0.88rem;
		font-weight: 600;
	}

	.actions :global(.btn:hover),
	.actions :global(.trigger:hover),
	.actions :global(.rating > .chip:hover) {
		border-color: color-mix(in srgb, var(--accent) 70%, var(--line-strong));
		background: color-mix(
			in srgb,
			var(--accent) 14%,
			color-mix(in srgb, var(--bg) 40%, transparent)
		);
	}

	.actions :global(.btn.primary) {
		background: color-mix(in srgb, var(--accent), #000 var(--accent-deepen, 0%));
		border-color: transparent;
		color: var(--accent-ink);
	}

	.actions :global(.btn.icon),
	.actions :global(.bell) {
		width: 42px;
		padding: 0;
	}

	.actions :global(.rating > .chip.rated) {
		color: var(--text);
	}

	.actions :global(.rating > .chip.rated svg) {
		color: var(--accent);
	}

	/* The status menu leads the row, a touch wider than the rest. */
	.actions :global(.select) {
		width: auto;
		min-width: 140px;
	}

	.reading {
		margin-top: 6px;
	}

	.progress-line {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px 12px;
		margin-top: 6px;
		font-size: 0.84rem;
		color: var(--text-dim);
	}

	.progress-line:hover .next strong {
		color: var(--accent);
	}

	.count {
		font-variant-numeric: tabular-nums;
	}

	.next strong {
		margin-left: 4px;
		color: var(--text);
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}

	.bar {
		display: block;
		width: min(220px, 40vw);
		height: 4px;
		border-radius: var(--radius-pill);
		background: var(--line-strong);
		overflow: hidden;
	}

	.bar i {
		display: block;
		height: 100%;
		background: var(--accent);
		transition: width var(--slow) var(--ease);
	}

	.body {
		padding-top: 32px;
	}

	/* One rhythm down the page: every section the same distance from the
	   next, its heading the same size, its content the page's width. */
	.body {
		--section-gap: 48px;
	}

	.block,
	.duo {
		margin-bottom: var(--section-gap);
	}

	@media (max-width: 600px) {
		.body {
			--section-gap: 36px;
		}
	}

	.overview {
		max-width: 72ch;
		font-size: 1.05rem;
		line-height: 1.65;
		color: var(--text-dim);
	}

	/* Where it stands, first on the quiet line under the name. */
	.state-chip {
		display: inline-flex;
		align-items: center;
		padding: 2px 10px;
		border-radius: var(--radius-pill);
		border: 1px solid var(--line-strong);
		background: var(--bg-elev);
		color: var(--text);
		font-size: 0.78rem;
		font-weight: 650;
		margin-right: 4px;
	}

	/* Related reads with the synopsis it follows, then the page's rhythm. */
	.block:has(+ .related-line) {
		margin-bottom: 14px;
	}

	.related-line {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 6px 14px;
	}

	.related-line .eyebrow {
		font-size: 0.82rem;
	}

	.related-line ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 6px 18px;
	}

	/* Flowing words: a long name wraps as a sentence does, and the words
	   around it ("Based on", the year) never break inside themselves. */
	.related-line li {
		font-size: 0.9rem;
		line-height: 1.5;
	}

	.related-line li > .faint {
		white-space: nowrap;
	}

	.related-line li > :global(.btn) {
		display: inline-flex;
		vertical-align: middle;
		margin-left: 2px;
	}

	.related-line a {
		color: var(--text);
		font-weight: 600;
	}

	/* The tools wrap under the heading before the word does: a phone broke
	   "Episodes" after its seventh letter beside the order picker. */
	#seasons > .section-head {
		flex-wrap: wrap;
	}

	#seasons > .section-head h2 {
		overflow-wrap: normal;
	}

	.episode-tools {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: 8px;
	}

	.btn.tiny {
		min-height: 26px;
		width: 26px;
		padding: 0;
	}

	/* Where to watch and who here has it, side by side under the watch order,
	   each a section with its heading over its card. One alone keeps half the
	   width, so the columns of the page stay where they are. */
	.duo {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 16px 24px;
		align-items: stretch;
	}

	.duo-part {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	.region {
		font-size: 0.84rem;
		font-weight: 650;
		color: var(--text-dim);
	}

	.mini-card {
		flex: 1;
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 16px 18px;
		min-width: 0;
	}

	.mini-card .providers {
		gap: 14px 22px;
	}

	.nowhere {
		display: flex;
		align-items: center;
		gap: 8px;
		color: var(--text-dim);
		font-size: 0.92rem;
	}

	.attribution {
		margin-top: auto;
		padding-top: 14px;
		font-size: 0.76rem;
		color: var(--text-dim);
		text-decoration: none;
	}

	.attribution:hover {
		text-decoration: underline;
	}

	@media (max-width: 760px) {
		.duo {
			grid-template-columns: minmax(0, 1fr);
		}
	}

	.providers {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		gap: 22px;
	}

	.pgroup {
		display: flex;
		flex-direction: column;
		gap: 8px;
	}

	.logos {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
	}

	.plogo {
		display: inline-flex;
		border-radius: 11px;
		transition:
			transform var(--fast) var(--ease),
			box-shadow var(--fast) var(--ease);
	}

	.plogo:hover {
		transform: translateY(-2px);
		box-shadow: var(--shadow-2);
	}

	.plogo img {
		width: 44px;
		height: 44px;
		border-radius: 11px;
		object-fit: cover;
		border: 1px solid var(--line);
	}

	/* A white mark (AniList's link icons) on the service's own colour. */
	.plogo.mark {
		background: var(--brand);
	}

	.plogo.mark img {
		padding: 9px;
		object-fit: contain;
		border-color: transparent;
	}

	/* No logo anywhere: the name, in a tile as tall as the logos. */
	.plogo.named {
		align-items: center;
		height: 44px;
		max-width: 160px;
		padding: 0 14px;
		border: 1px solid var(--line);
		background: var(--bg-elev);
		color: var(--text);
		font-size: 0.8rem;
		font-weight: 650;
		text-decoration: none;
	}

	.plogo.named span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.person {
		display: flex;
		flex-direction: column;
		gap: 6px;
		min-width: 0;
	}

	/* The whole photograph: portraits are 2:3, and a circle cut through faces. */
	.face {
		position: relative;
		aspect-ratio: 2 / 3;
		border-radius: var(--radius-sm);
		overflow: hidden;
		background: var(--bg-elev-2);
		display: grid;
		place-items: center;
		font-size: 1.3rem;
		color: var(--text-faint);
		transition: transform var(--slow) var(--ease);
	}

	/* How much of a show someone is in, on their picture's corner. */
	.eps {
		position: absolute;
		left: 6px;
		bottom: 6px;
		padding: 2px 7px;
		border-radius: var(--radius-pill);
		background: rgb(10 12 11 / 0.72);
		color: #fff;
		font-size: 0.66rem;
		font-weight: 700;
		font-variant-numeric: tabular-nums;
	}

	.person:hover .face {
		transform: scale(1.04);
	}

	.face img {
		width: 100%;
		height: 100%;
		object-fit: contain;
	}

	.pname {
		font-size: 0.82rem;
		font-weight: 550;
		line-height: 1.25;
	}

	.role {
		font-size: 0.73rem;
		line-height: 1.25;
	}

	/* Who made it, three across on a computer and two on a phone, with room
	   to read each name and its job. */
	.crew-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 14px 24px;
	}

	.crew-item {
		display: flex;
		flex-direction: column;
		gap: 2px;
		color: inherit;
		text-decoration: none;
		font-size: 0.9rem;
		overflow-wrap: normal;
	}

	.crew-item:hover strong {
		color: var(--accent);
	}

	.crew-item span {
		font-size: 0.8rem;
		color: var(--text-dim);
	}

	.show-all {
		margin-top: 16px;
	}

	.studio-row {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}

	/* Every studio the same chip, 40 high: its logo on the light tile logos
	   are drawn for (dark marks on transparent), else its name on the page's
	   own surface, as the chips beside it. */
	.studio-chip {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		height: 40px;
		min-width: 64px;
		max-width: 200px;
		padding: 6px 14px;
		border-radius: var(--radius-pill);
		border: 1px solid var(--line);
		background: var(--bg-elev);
		color: var(--text-dim);
		font: inherit;
		font-size: 0.8rem;
		font-weight: 600;
		text-decoration: none;
		cursor: pointer;
		transition:
			background var(--fast) var(--ease),
			color var(--fast) var(--ease);
	}

	.studio-chip:has(img) {
		background: #f6f4ec;
	}

	.studio-chip:hover {
		color: var(--text);
		background: var(--bg-hover);
	}

	.studio-chip:has(img):hover {
		background: #fff;
	}

	.studio-chip img {
		width: auto;
		max-width: 96px;
		height: 100%;
		object-fit: contain;
	}

	.studio-chip span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	/* Phones clamp a long overview (below); a computer shows it whole. */
	.more-text {
		display: none;
		margin-top: 6px;
		padding: 0;
		border: none;
		background: none;
		color: var(--text);
		font: inherit;
		font-size: 0.9rem;
		font-weight: 600;
		cursor: pointer;
	}

	.note-text {
		display: block;
		max-width: 76ch;
		padding: 0;
		border: none;
		background: none;
		color: var(--text-dim);
		font: inherit;
		line-height: 1.6;
		text-align: left;
		white-space: pre-wrap;
		cursor: text;
	}

	.note-text:hover {
		color: var(--text);
	}

	/* Details: who made it beside the facts on a computer, one after the
	   other on a phone; each group a small heading and room around it. */
	.details-grid {
		display: grid;
		grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
		gap: 32px 56px;
		align-items: start;
	}

	.details-made {
		display: grid;
		gap: 32px;
		min-width: 0;
	}

	.details .eyebrow {
		display: block;
		margin-bottom: 12px;
	}

	.facts dl {
		margin: 0;
	}

	/* A label and what it says, side by side: the label keeps its words
	   whole, the value wraps. */
	.fact {
		display: grid;
		grid-template-columns: 130px minmax(0, 1fr);
		gap: 16px;
		padding: 7px 0;
		border-bottom: 1px solid var(--line);
		font-size: 0.88rem;
	}

	.fact:first-child {
		padding-top: 0;
	}

	.fact dt {
		color: var(--text-dim);
		overflow-wrap: normal;
	}

	.fact dd {
		margin: 0;
		min-width: 0;
	}

	.elsewhere {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.facts dl + .elsewhere {
		margin-top: 20px;
	}

	@media (max-width: 860px) {
		.details-grid {
			grid-template-columns: minmax(0, 1fr);
		}

		.crew-list {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}

	.trailer {
		position: relative;
		display: block;
		width: 100%;
		padding: 0;
		border: 1px solid var(--line);
		border-radius: var(--radius-sm);
		overflow: hidden;
		background: var(--bg-elev-2);
		cursor: pointer;
		aspect-ratio: 16 / 9;
		transition: border-color var(--fast) var(--ease);
	}

	.trailer.on {
		border-color: var(--accent);
	}

	/* The title's own backdrop, never YouTube's thumbnail: nothing should
	   reach a third party before you press play, and a removed video used to
	   404 in the console. */
	.still {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		transition: transform var(--slow) var(--ease);
	}

	.trailer:hover .still {
		transform: scale(1.04);
	}

	.sheen {
		position: absolute;
		inset: 0;
		background:
			linear-gradient(
				180deg,
				color-mix(in srgb, var(--bg) 55%, transparent),
				transparent 35%,
				transparent 55%,
				color-mix(in srgb, var(--bg) 88%, transparent)
			),
			radial-gradient(
				120% 100% at 50% 0%,
				color-mix(in srgb, var(--accent) 14%, transparent),
				transparent 70%
			);
	}

	.play {
		position: absolute;
		top: 50%;
		left: 50%;
		display: grid;
		place-items: center;
		width: 46px;
		height: 46px;
		margin: -23px 0 0 -23px;
		/* No nudge: the triangle's path already sits right of its box's middle,
		   which is what centres it to the eye. */
		padding: 0;
		border-radius: 50%;
		color: #fff;
		background: rgba(0, 0, 0, 0.45);
		backdrop-filter: blur(6px);
		border: 1px solid rgba(255, 255, 255, 0.25);
		transition:
			transform var(--fast) var(--ease),
			background var(--fast) var(--ease);
	}

	.trailer:hover .play,
	.trailer.on .play {
		transform: scale(1.1);
		background: var(--accent);
		color: var(--accent-ink);
		border-color: transparent;
	}

	/* On a small dark pill, so it reads on a bright picture as well. */
	.tkind {
		position: absolute;
		top: 8px;
		left: 8px;
		padding: 2px 8px;
		border-radius: var(--radius-pill);
		background: rgba(10, 10, 14, 0.7);
		color: #fff;
		font-size: 0.74rem;
		font-weight: 650;
	}

	.tname {
		position: absolute;
		left: 0;
		right: 0;
		bottom: 0;
		padding: 0 12px 10px;
		font-size: 0.82rem;
		font-weight: 600;
		text-align: left;
		color: var(--text);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.blocked {
		display: grid;
		place-content: center;
		justify-items: center;
		gap: 14px;
		height: 100%;
		padding: 20px;
		text-align: center;
		color: #fff;
		background: radial-gradient(circle at 50% 40%, rgb(255 255 255 / 0.08), transparent 60%), #000;
	}

	.on-youtube {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		margin: -8px 0 18px;
		font-size: 0.78rem;
	}

	.on-youtube:hover {
		color: var(--text);
	}

	.history {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 16px;
		margin-top: 2px;
		font-size: 0.84rem;
		color: var(--text);
	}

	/* A day reads as text; the whole of it opens the date picker. */
	.day-edit {
		display: inline-flex;
		gap: 4px;
	}

	.day-edit .day {
		text-decoration: underline dotted color-mix(in srgb, var(--text) 40%, transparent);
		text-underline-offset: 3px;
	}

	.day-edit:hover .day,
	.day-edit:focus-within .day {
		color: var(--accent);
	}

	/* The count opens Watched it again and Take back a rewatch. */
	.rewatched {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		padding: 0;
		border: 0;
		background: none;
		font: inherit;
		color: var(--accent);
		font-weight: 600;
		cursor: pointer;
		border-radius: 6px;
	}

	.rewatched:hover {
		text-decoration: underline;
		text-underline-offset: 3px;
	}

	.others ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 4px;
	}

	.others a {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 8px;
		margin: 0 -8px;
		border-radius: var(--radius-sm);
		transition: background var(--fast) var(--ease);
	}

	.others a:hover {
		background: var(--bg-hover);
	}

	.who {
		display: grid;
		min-width: 0;
	}

	.who strong {
		font-size: 0.88rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.what {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 5px;
		margin-top: 2px;
		font-size: 0.76rem;
		color: var(--text-dim);
	}

	.player {
		aspect-ratio: 16 / 9;
		max-width: 960px;
		margin-bottom: 18px;
		border-radius: var(--radius-sm);
		overflow: hidden;
		border: 1px solid var(--line-strong);
		background: #000;
	}

	.player iframe {
		width: 100%;
		height: 100%;
		border: none;
	}

	@media (max-width: 860px) {
		.hero-inner {
			min-height: 0;
			gap: 24px;
		}

		.poster-slot {
			width: 150px;
		}

		.hero {
			padding-top: calc(var(--header-h) + 120px);
		}
	}

	/* A phone: the artwork and the logo already say what this is, so the
	   poster steps aside and the shelf button keeps only its icon. */
	@media (max-width: 600px) {
		.poster-slot,
		.tagline {
			display: none;
		}

		.hero {
			padding-top: calc(var(--header-h) + 150px);
		}

		/* The picture, the logo and every control on the first screen. */
		.hero.pictured {
			--picture-h: 58vh;
			min-height: var(--picture-h);
			padding: calc(var(--header-h) + 90px) var(--page-pad) 20px;
		}

		.logo {
			max-height: 72px;
			max-width: min(300px, 74vw);
		}

		.hero h1.logo-heading {
			height: 78px;
		}

		.hero h1 {
			font-size: clamp(2rem, 9vw, 2.6rem);
		}

		.actions :global(.btn .label) {
			display: none;
		}

		/* As wide as the screen, not as its longest line of words: the row
		   of buttons under them was as short as the facts happened to be,
		   and a status lost its last letters for it. */
		.hero-text {
			width: 100%;
		}

		/* One row: the status takes what is left, then rating, favourite and
		   the "…", which holds the shelves here as well. */
		.actions {
			flex-wrap: nowrap;
		}

		.actions :global(.track) {
			flex: 1;
			flex-wrap: nowrap;
			min-width: 0;
			gap: 8px;
			container: track / inline-size;
		}

		.actions :global(.track > .select) {
			flex: 1;
			min-width: 0;
		}

		.actions :global(.track .add),
		.actions :global(.track .note-button) {
			display: none;
		}

		/* Narrower than a status word: its icon says it (Select.svelte). */
		.actions :global(.track > .select) {
			container: select / inline-size;
		}

		/* Not in the library yet: two buttons of words. They take the row,
		   each as wide as the other and never narrower than its words, and
		   the shelf, note and share icons stand under them. On one row the
		   plus and the arrow were pushed out of their button. */
		.actions:has(:global(.track > .btn.primary)) {
			flex-wrap: wrap;
		}

		.actions :global(.track:has(> .btn.primary)) {
			flex: 1 0 100%;
		}

		.actions :global(.track > .btn) {
			flex: 1 1 0;
			min-width: max-content;
			white-space: nowrap;
		}

		.overview.clamped {
			display: -webkit-box;
			-webkit-line-clamp: 5;
			line-clamp: 5;
			-webkit-box-orient: vertical;
			overflow: hidden;
		}

		.more-text {
			display: inline;
		}
	}

	/* The shelf button is its icon at every size; its name is its label. */
	.actions :global(.add .btn .label) {
		display: none;
	}

	.actions :global(.btn:has(.label)) {
		width: 42px;
		padding: 0;
	}

	/* Who a show is being watched with: a line, not a control, until tapped. */
	.with-line {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		margin-top: 10px;
		padding: 0;
		border: none;
		background: none;
		color: var(--text-dim);
		font: inherit;
		font-size: 0.86rem;
		cursor: pointer;
	}

	.with-line:hover {
		color: var(--text);
	}

	.see-all {
		color: var(--accent);
		font: inherit;
		font-size: 0.86rem;
		font-weight: 600;
		text-decoration: none;
		background: none;
		border: 0;
		padding: 0;
		cursor: pointer;
	}

	/* --- A book's page ----------------------------------------------------
	   A book has no wide picture of its own, so its page is not built on one:
	   the cover stands as the book, in a light taken from its colour, on a
	   paper grain. The words are set in a book face. */
	.hero.book {
		--book-glow: var(--poster-accent, var(--accent));
		padding: calc(var(--header-h) + 48px) var(--page-pad) 24px;
		background: linear-gradient(
			var(--page-shade) 0,
			color-mix(in srgb, var(--page-shade) 70%, transparent) 55%,
			transparent
		);
		overflow: clip;
	}

	.book-light {
		position: absolute;
		inset: 0;
		z-index: -2;
		pointer-events: none;
		background:
			radial-gradient(
				38% 62% at 18% 52%,
				color-mix(in oklab, var(--book-glow) 46%, transparent),
				transparent 72%
			),
			radial-gradient(
				46% 54% at 88% 8%,
				color-mix(in oklab, var(--book-glow) 22%, transparent),
				transparent 70%
			);
		mask-image: linear-gradient(to top, transparent 0, #000 30%);
		animation:
			light-in 1400ms ease-out backwards,
			light-drift 22s ease-in-out 1400ms infinite alternate;
	}

	/* Paper: a fine grain over the light, so it reads as a surface, not a
	   gradient on a screen. */
	.book-light::after {
		content: '';
		position: absolute;
		inset: 0;
		opacity: 0.09;
		mix-blend-mode: overlay;
		background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='160' height='160'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='0.9' numOctaves='2' stitchTiles='stitch'/%3E%3C/filter%3E%3Crect width='100%25' height='100%25' filter='url(%23n)'/%3E%3C/svg%3E");
	}

	@keyframes light-in {
		from {
			opacity: 0;
		}
	}

	@keyframes light-drift {
		to {
			transform: translate3d(3%, -2%, 0) scale(1.06);
		}
	}

	/* Three across on a computer: the book, what it is and is about, and
	   its facts. Everything starts at the same height, so the page reads as
	   one spread rather than a picture with words under it. */
	.hero.book .hero-inner {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) minmax(260px, 330px);
		grid-template-areas: 'cover words facts';
		align-items: start;
		gap: 32px clamp(28px, 4vw, 64px);
		min-height: 0;
	}

	.hero.book .hero-inner:not(:has(.book-facts)) {
		grid-template-columns: auto minmax(0, 1fr);
		grid-template-areas: 'cover words';
	}

	.hero.book .poster-slot {
		grid-area: cover;
		width: clamp(190px, 19vw, 250px);
		aspect-ratio: auto;
		overflow: visible;
		border-radius: 0;
		box-shadow: none;
		background: none;
		animation: none;
		/* Room for its pages, which turn out to the right. */
		margin: 6px 18px 22px 8px;
	}

	.hero.book .hero-text {
		grid-area: words;
		gap: 14px;
		max-width: 70ch;
		padding-bottom: 0;
	}

	/* A name beside a book, not over a picture: sized to its column. */
	.hero.book h1 {
		font-size: clamp(2.1rem, 3.7vw, 3.5rem);
		line-height: 1.05;
	}

	/* The description belongs to the book: a hairline under the buttons,
	   then its words, in the same column as its name. */
	.blurb {
		margin-top: 10px;
		padding-top: 18px;
		border-top: 1px solid var(--line);
	}

	.blurb p {
		font-size: 1.02rem;
		line-height: 1.65;
		color: var(--text-dim);
		white-space: pre-line;
	}

	/* Cut short, its paragraphs run on: an empty line between two of them
	   could be the last line shown, with only the dots on it. */
	.blurb p.clamped {
		white-space: normal;
		display: -webkit-box;
		-webkit-line-clamp: 7;
		line-clamp: 7;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	.blurb .more-text {
		display: inline-block;
		margin-top: 8px;
	}

	.book-facts {
		grid-area: facts;
		min-width: 0;
		padding: 18px 20px 20px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--bg-elev) 58%, transparent);
		animation: rise-in 520ms cubic-bezier(0.2, 0.8, 0.2, 1) 160ms backwards;
	}

	.book-facts .eyebrow {
		display: block;
		margin: 0 0 12px;
	}

	.book-facts dl {
		margin: 0;
	}

	.book-facts .fact {
		grid-template-columns: 92px minmax(0, 1fr);
		gap: 12px;
	}

	.book-facts .fact:last-child {
		border-bottom: 0;
	}

	.book-facts dl + .elsewhere {
		margin-top: 14px;
	}

	/* Its place in the series, over the name: the app's own label, a link
	   when the series is listed below. */
	.series-line {
		align-self: flex-start;
		color: var(--text-dim);
		text-decoration: none;
	}

	/* Reached from the series line: its heading clears the top bar. */
	#series {
		scroll-margin-top: calc(var(--header-h) + 24px);
	}

	a.series-line:hover {
		color: var(--text);
		text-decoration: underline;
		text-underline-offset: 3px;
	}

	:global(:root[data-tone='light']) .book-light::after {
		opacity: 0.14;
		mix-blend-mode: multiply;
	}

	@media (prefers-reduced-motion: reduce) {
		.book-light {
			animation: none;
		}
	}

	/* A tablet, or a narrow window: the book beside its words, the facts
	   under both, two across. */
	@media (max-width: 1099px) {
		.hero.book .hero-inner {
			grid-template-columns: auto minmax(0, 1fr);
			grid-template-areas:
				'cover words'
				'facts facts';
		}

		.book-facts dl {
			display: grid;
			grid-template-columns: repeat(2, minmax(0, 1fr));
			gap: 0 40px;
		}

		.book-facts .fact:first-child {
			padding-top: 7px;
		}

		.book-facts .fact:last-child {
			border-bottom: 1px solid var(--line);
		}
	}

	@media (max-width: 860px) {
		.hero.book {
			padding-top: calc(var(--header-h) + 32px);
		}

		.hero.book .poster-slot {
			width: 170px;
		}
	}

	/* A phone keeps the computer's shape: the book on the left, its name,
	   author and score beside it, then everything else the screen's width.
	   The words step out of their column (`display: contents`) so each can
	   take its own place in the grid. */
	@media (max-width: 600px) {
		.hero.book {
			padding: calc(var(--header-h) + 22px) var(--page-pad) 8px;
		}

		.hero.book .hero-inner,
		.hero.book .hero-inner:not(:has(.book-facts)) {
			grid-template-columns: auto minmax(0, 1fr);
			/* The last row beside the book is elastic: it takes whatever the
			   book is taller than the words by, so the lines above stay
			   together instead of being spread down its height. */
			grid-template-rows: repeat(3, auto) 1fr;
			grid-template-areas: none;
			gap: 0 4px;
		}

		.hero.book .poster-slot {
			display: block;
			grid-area: auto;
			grid-column: 1;
			grid-row: 1 / span 4;
			width: 116px;
			margin: 4px 22px 18px 2px;
		}

		.hero.book .hero-text {
			display: contents;
		}

		.hero.book .hero-text > :global(*) {
			grid-column: 1 / -1;
			margin-top: 14px;
		}

		.hero.book .hero-text > .series-line,
		.hero.book .hero-text > h1,
		.hero.book .hero-text > .byline {
			grid-column: 2;
			margin-top: 0;
			margin-bottom: 8px;
		}

		.hero.book .hero-text > :global(.scores) {
			grid-column: 2;
			grid-row: 4;
			align-self: start;
			margin-top: 2px;
		}

		.hero.book .hero-text > .series-line {
			font-size: 0.8rem;
			margin-bottom: 6px;
		}

		.hero.book h1 {
			font-size: clamp(1.45rem, 6.4vw, 1.9rem);
			line-height: 1.1;
		}

		.hero.book .hero-text > .meta {
			margin-top: 0;
		}

		.blurb {
			padding-top: 16px;
		}

		.blurb p {
			font-size: 0.98rem;
			line-height: 1.6;
		}

		.blurb p.clamped {
			-webkit-line-clamp: 6;
			line-clamp: 6;
		}

		.book-facts {
			grid-area: auto;
			grid-column: 1 / -1;
			margin-top: 22px;
			padding: 16px 16px 18px;
		}

		.book-facts dl {
			display: block;
		}

		.book-facts .fact:first-child {
			padding-top: 0;
		}

		.book-facts .fact:last-child {
			border-bottom: 0;
		}

		/* One light, behind the book where it stands. */
		.book-light {
			background: radial-gradient(
				90% 46% at 14% 20%,
				color-mix(in oklab, var(--book-glow) 44%, transparent),
				transparent 72%
			);
		}
	}
</style>
