<script lang="ts">
	import { untrack } from 'svelte';
	import { NAME } from '#lib/brand';
	import { goto, pushState } from '$app/navigation';
	import { tick } from 'svelte';
	import { MediaQuery } from 'svelte/reactivity';
	import Score from '#lib/components/Score.svelte';
	import { page } from '$app/state';
	import { ApiError, api, img } from '#lib/api';
	import Empty from '#lib/components/Empty.svelte';
	import AddToShelf from '#lib/components/AddToShelf.svelte';
	import BookCover from '#lib/components/BookCover.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import DatePicker from '#lib/components/DatePicker.svelte';
	import WatchHistory from '#lib/components/WatchHistory.svelte';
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
	import PartsStrip from '#lib/components/PartsStrip.svelte';
	import VolumeShelves from '#lib/components/VolumeShelves.svelte';
	import type { PrintingPlace } from '#lib/volumes';
	import ComicIssues from '#lib/components/ComicIssues.svelte';
	import ComicUniverse from '#lib/components/ComicUniverse.svelte';
	import EpisodeOrderList from '#lib/components/EpisodeOrderList.svelte';
	import Select from '#lib/components/Select.svelte';
	import { inFranchise, inOrder, partsAround, sourceRef } from '#lib/watch-order';
	import { forgetWatchOrder, keepWatchOrder, watchOrderOf } from '#lib/watch-order-load';
	import { failure, idParam, type Failure } from '#lib/failure';
	import { held, letGo, takeOver } from '#lib/held';
	import { localDay } from '#lib/day';
	import Avatar from '#lib/components/Avatar.svelte';
	import Awards from '#lib/components/Awards.svelte';
	import {
		airTime,
		clockTime,
		episodeCode,
		prettyDate,
		relativeDate,
		runtime,
		year
	} from '#lib/format';
	import { codeName, factRows, nowhereLine, releaseChip, studiosBesides } from '#lib/title-facts';
	import { providerLink } from '#lib/providers';
	import { settings } from '#lib/settings.svelte';
	import { toasts } from '#lib/toast.svelte';
	import { sameTitle, titleHref, titleKey, type TitleRef, titleRel } from '#lib/titles';
	import { contextMenu, showFrom, type MenuEntry, type MenuSource } from '#lib/menu.svelte';
	import { nextEntry, nextVolume } from '#lib/menus';
	import { seenIt } from '#lib/add';
	import { cameFromInside } from '#lib/came.svelte';
	import { uniqueBy } from '#lib/unique';
	import { whenWatched } from '#lib/when.svelte';
	import { reachable } from '#lib/people.svelte';
	import { recommendTitle } from '#lib/recommend';
	import { session } from '#lib/session.svelte';
	import { watchedFilmWith, watchShowWith, withLine } from '#lib/together';
	import type {
		Companion,
		Kind,
		LibraryItem,
		Provider,
		SearchItem,
		TitleDetail,
		TitleScore,
		TitleScores
	} from '#lib/types';
	import {
		byPage,
		isLightNovel,
		isReading,
		kindLabel,
		STATUS_ICON,
		statusLabel,
		stepWord
	} from '#lib/types';
	import type { Accolade, Adaptations, EpisodeOrderSummary, WatchOrder } from '#lib/types';

	let detail = $state<TitleDetail | null>(null);
	/** AniList's names for the parts of a split season, from the watch order the page carries. */
	const partNames = $derived(
		Object.fromEntries(
			(detail?.watch_order?.franchise?.entries ?? [])
				.filter((e) => e.anilist_id !== null && e.anilist_id !== undefined)
				.map((e) => [e.anilist_id as number, e.name])
		) as Record<number, string>
	);
	/** Who this show is being watched with now: a quiet line once anyone is. */
	let companions = $state<Companion[]>([]);
	let loading = $state(true);
	let error = $state<Failure | null>(null);
	let trailerOpen = $state<string | null>(null);
	const today = localDay();
	/** Whether an episode is out: by its moment when there is one, else by its
	 *  day. One with no day is not offered as the next to tick. */
	const isOut = (e: { air_date: string | null; air_at?: string | null }) =>
		e.air_at ? new Date(e.air_at) <= new Date() : !!e.air_date && e.air_date <= today;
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

	const NOT_HERE = {
		title: "This title isn't here",
		hint: 'The link may be wrong, or the title has been removed.'
	};

	async function load(id: number | null) {
		const mine = ++token;
		if (id === null) {
			error = { missing: true, heading: 'Not found', ...NOT_HERE };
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
			error = failure(e, NOT_HERE, null);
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
	/** Every other screen of the story, not only the first five. */
	/** The strips of covers opened to all of theirs, by heading. */
	let alsoOpen = $state<Record<string, boolean>>({});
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

	/** What a site's score is said out of on the line under the name. */
	const SCORE_SITES: Record<string, { name: string | null; out_of: number }> = {
		tmdb: { name: null, out_of: 10 },
		anilist: { name: 'AniList', out_of: 10 },
		hardcover: { name: 'Hardcover', out_of: 5 },
		openlibrary: { name: 'Open Library', out_of: 5 },
		imdb: { name: 'IMDb', out_of: 10 },
		tomatoes: { name: 'Rotten Tomatoes', out_of: 10 },
		metacritic: { name: 'Metacritic', out_of: 10 },
		letterboxd: { name: 'Letterboxd', out_of: 5 },
		myanimelist: { name: 'MyAnimeList', out_of: 10 }
	};

	/**
	 * One score beside the star: the title's own provider's, which is on the
	 * page from the start, so the line never changes its number as the other
	 * sites answer. Theirs stand in Information, each under its mark.
	 */
	const heroScore = $derived.by(() => {
		const primary = detail?.external?.primary;
		const own =
			primary === 'openlibrary' || primary === 'hardcover'
				? primary
				: detail?.anilist_only
					? 'anilist'
					: 'tmdb';
		const s =
			scores.find((x) => x.source === own && x.score > 0) ?? scores.find((x) => x.score > 0);
		const site = s ? SCORE_SITES[s.source] : null;
		if (!s || !site) return null;
		const value = ((s.score / 100) * site.out_of).toFixed(1);
		return {
			text: site.name ? `${value} on ${site.name}` : value,
			title: `${value} out of ${site.out_of}${site.name ? ` on ${site.name}` : ''}`
		};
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
			// A season only announced has no episodes, and none is listed below.
			const listed = (detail?.seasons ?? []).filter(
				(s) => s.season_number > 0 && s.episode_count > 0
			).length;
			const n = listed || item.season_count;
			bits.push(`${n} season${n === 1 ? '' : 's'}`);
		}
		if (item.kind === 'tv' && item.episode_count) {
			bits.push(`${item.episode_count} episode${item.episode_count === 1 ? '' : 's'}`);
		}
		if (item.tmdb_status && item.kind === 'tv' && !chip) bits.push(item.tmdb_status);
		if (item.kind === 'book') {
			if (item.pages) bits.push(`${item.pages.toLocaleString()} pages`);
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
		} else if (item.kind === 'comic') {
			if (detail?.publisher) bits.push(detail.publisher);
			if (oneBook) bits.push(detail?.series_type ?? 'One issue');
			else if (item.episode_count)
				bits.push(`${item.episode_count} ${volumeSeries ? 'volumes' : 'issues'}`);
			if (item.tmdb_status && !oneBook)
				bits.push(item.tmdb_status === 'Ended' ? 'Finished' : 'Ongoing');
		} else if (detail?.anilist_only) bits.push('From AniList');
		// The genres close the same quiet line rather than taking one of their
		// own. A book's line is short, on the line of its score: its genres
		// and how long it takes stand in its Information.
		if (item.kind !== 'book') bits.push(...item.genres.slice(0, 3));
		return [...new Set(bits)];
	});

	/** A comic that is a series of books (Tintin), not of issues. */
	const volumeSeries = $derived(!!detail?.external?.hardcover_series?.length);
	/** A graphic novel, or a comic of one issue: read or not, nothing to count. */
	const oneBook = $derived(item?.kind === 'comic' && item.episode_count === 1);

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

	/** A line of the Information panel: words, or names that lead somewhere. */
	interface InfoRow {
		label: string;
		value?: string;
		links?: { name: string; href: string }[];
	}

	/**
	 * The panel beside the name: who made it first, then the facts, with a
	 * film's length and a book's pages after the day it came out, and the
	 * studios last. The whole crew and every studio stay under Details.
	 */
	const infoRows = $derived.by((): InfoRow[] => {
		if (!item) return [];
		const rows: InfoRow[] = facts.map(([label, value]) => ({ label, value }));
		// With the series' books listed, its row says how many there are.
		const inSeries = rows.find((r) => r.label === 'Series');
		if (inSeries && series?.position && seriesBooks.length) {
			inSeries.value = `${series.name} · book ${place(series.position)} of ${seriesBooks.length}`;
		}
		const after = rows.findIndex((r) => r.label === 'Released' || r.label === 'Published') + 1;
		const extra: InfoRow[] = [];
		if (item.kind === 'movie' && item.runtime) {
			extra.push({ label: 'Runtime', value: runtime(item.runtime) });
		}
		if (item.kind === 'comic') {
			if (item.pages) extra.push({ label: 'Pages', value: item.pages.toLocaleString() });
			if (item.episode_count && !oneBook) {
				extra.push({
					label: volumeSeries ? 'Volumes' : 'Issues',
					value: String(item.episode_count)
				});
			}
			if (detail?.imprint) extra.push({ label: 'Imprint', value: detail.imprint });
			if (detail?.series_type && !volumeSeries)
				extra.push({ label: 'Format', value: detail.series_type });
			if (item.genres.length) {
				extra.push({ label: 'Genres', value: item.genres.slice(0, 3).join(', ') });
			}
		}
		if (item.kind === 'book') {
			if (item.pages) {
				extra.push({ label: 'Pages', value: item.pages.toLocaleString() });
				extra.push({ label: 'Reading time', value: readingTime(item.pages) });
			}
			if (item.genres.length) {
				extra.push({ label: 'Genres', value: item.genres.slice(0, 3).join(', ') });
			}
		}
		rows.splice(after, 0, ...extra);

		const lead = item.kind === 'movie' ? 'Director' : item.kind === 'tv' ? 'Creator' : null;
		const makers = lead ? crew.filter((c) => c.jobs.includes(lead)).slice(0, 3) : [];
		if (lead && makers.length) {
			rows.unshift({
				label: makers.length === 1 ? lead : `${lead}s`,
				links: makers.map((c) => ({ name: c.name, href: `/person/${c.id}` }))
			});
		}
		const writers =
			item.kind === 'book' || item.kind === 'comic' ? (detail?.authors ?? []).slice(0, 3) : [];
		if (writers.length) {
			const comic = item.kind === 'comic';
			rows.unshift({
				label: comic ? 'Made by' : writers.length === 1 ? 'Author' : 'Authors',
				links: writers.map((name) => ({
					name,
					href: `/search?q=${encodeURIComponent(name)}&type=${comic ? 'comics' : 'books'}`
				}))
			});
		}
		if (shownStudios.length) {
			rows.push({
				label: shownStudios.length === 1 ? 'Studio' : 'Studios',
				links: shownStudios.slice(0, 2).map((s) => ({ name: s.name, href: `/studio/${s.id}` }))
			});
		}
		return rows;
	});

	/** A book's page: its cover drawn as the book, its series named over
	 *  its name and listed in reading order under the description. */
	const isBook = $derived(item?.kind === 'book');
	const series = $derived(detail?.facts?.series ?? null);
	/** Its place as written: 1.5 is a novella between the first two. */
	const place = (at: number) => (Number.isInteger(at) ? String(at) : at.toFixed(1));
	/** Its other books, when Hardcover lists more than this one. */
	const seriesBooks = $derived((series?.books ?? []).length > 1 ? (series?.books ?? []) : []);

	/** About how long a book takes: some 300 words a page, read at 250 a minute. */
	function readingTime(pages: number): string {
		const hours = Math.round((pages * 1.2) / 60);
		return hours < 1 ? 'Under an hour' : `About ${hours} hour${hours === 1 ? '' : 's'}`;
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
	/**
	 * What a trailer's frame may use. Firefox supports none of these names in
	 * `allow` and warns about each one on every title, while Chromium needs
	 * autoplay to start a trailer with sound: Firefox gets no list, which
	 * changes nothing there.
	 */
	const firefox = /firefox/i.test(navigator.userAgent);
	const frameAllow = (list: string) => (firefox ? undefined : list);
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
	 * What a film or a show won and was nominated for. Asked apart from the
	 * page, which stands without it. Nothing that is read is asked about.
	 */
	let awards = $state<Accolade[]>([]);
	$effect(() => {
		const id = pageId;
		const kind = untrack(() => detail?.item.kind);
		awards = [];
		if (!id || !kind || isReading(kind)) return;
		let gone = false;
		void api
			.awards(id)
			.then((a) => {
				if (!gone) awards = a.awards;
			})
			.catch(() => {
				// A nicety: the page stands without it.
			});
		return () => {
			gone = true;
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

	// --- a phone's page ----------------------------------------------------
	// A phone has no top bar and, on this page, no tab bar (the layout hides
	// it and marks `<html data-bare>`): Back, Share and "…" stand on the
	// picture, and the two things to do with a title are a bar at the foot,
	// always there. Which of the two layouts is drawn is decided here, not by
	// hiding one in CSS: the controls keep state, and there is one of each.
	const phone = new MediaQuery('max-width: 760px');
	/** The foot's bar: the "…" on the picture opens its menu. */
	let dock = $state<TrackControls | undefined>();

	/* Back is the browser's own step back when the page before this one was
	   the app's, so a list comes back scrolled where it was left. */
	function goBack(e: MouseEvent) {
		if (!cameFromInside()) return;
		e.preventDefault();
		window.history.back();
	}

	async function copyLink() {
		try {
			await navigator.clipboard.writeText(`${location.origin}/t/${titleId}`);
			toasts.push('Link copied');
		} catch {
			toasts.push('Could not copy the link', 'error');
		}
	}

	/**
	 * Share is telling someone here about it: the people picker. A visitor,
	 * who has nobody to tell, gets the system's share sheet or the link.
	 */
	function shareIt() {
		if (!item) return;
		if (session.authenticated) return void recommendTitle(item);
		void share();
	}

	/** The system's own share sheet where there is one, else the link is copied. */
	async function share() {
		if (!item) return;
		const url = `${location.origin}/t/${titleId}`;
		if (typeof navigator.share !== 'function') return copyLink();
		try {
			await navigator.share({ title: item.name, url });
		} catch (e) {
			// Closed without choosing is not a failure; anything else falls back.
			if (!(e instanceof DOMException && e.name === 'AbortError')) await copyLink();
		}
	}

	/** An anime's seasons as AniList splits them are known only with its watch
	 *  order: a title opened for the first time gets both a moment later. */
	async function readParts(id: number) {
		try {
			const fresh = await api.title(id);
			if (detail?.item.id !== id) return;
			detail = { ...detail, season_parts: fresh.season_parts, ratings: fresh.ratings };
		} catch {
			// They are there on the next open.
		}
	}

	/** The page read again after a tick from the filled button. */
	async function reloadAfterTick() {
		const mine = token;
		const id = titleId;
		if (id === null) return;
		try {
			const fresh = await api.title(id);
			if (mine !== token || fresh.item.id !== detail?.item.id) return;
			cheerIfFinished(detail.item, fresh.item);
			detail = fresh;
			seasonsVersion++;
		} catch {
			// It is right on the next open.
		}
	}

	/**
	 * What to tick next, as the row's filled button: a film seen, a show's
	 * next aired episode, the next chapter. The same actions the cards' menus
	 * run (`seenIt`, `nextEntry`), so each has the same Undo.
	 */
	const nextStep = $derived.by((): { label: string; run: () => unknown } | null => {
		const t = item;
		if (!t?.entry) return null;
		if (t.kind === 'movie') {
			if (t.entry.status === 'completed' || comingFilm) return null;
			return {
				label: 'Seen it',
				run: () => seenIt({ id: t.id, name: t.name, kind: t.kind }, true, reloadAfterTick)
			};
		}
		if (t.entry.status === 'completed' || t.entry.status === 'dropped') return null;
		if (isReading(t.kind) && t.total_episodes > 0 && t.watched_episodes >= t.total_episodes) {
			return null;
		}
		// A printing is read by the volume, whatever chapters are in it.
		if (printing?.press && printing.next !== null) {
			return { label: `Mark volume ${printing.next} read`, run: printing.press };
		}
		const up = detail?.next_up;
		const entry = nextEntry(
			{
				id: t.id,
				name: t.name,
				kind: t.kind,
				status: t.entry.status,
				episode_count: t.episode_count,
				pages: t.pages,
				volume: t.volume
			},
			{ next: up ? { ...up, aired: isOut(up) } : null, watched: t.watched_episodes },
			reloadAfterTick
		);
		const run = entry?.run;
		if (!run) return null;
		const label = oneBook
			? 'Read it'
			: byPage(t)
				? 'Update page'
				: isReading(t.kind)
					? nextVolume(t)
						? `Mark volume ${nextVolume(t)} read`
						: `Mark ${volumeSeries ? 'volume' : stepWord(t.kind)} ${t.watched_episodes + 1} read`
					: up
						? `Mark ${episodeCode(up.season_number, up.episode_number)} watched`
						: 'Watched';
		return { label, run };
	});

	/** Where they are in a printing they follow; the volume rows say it. */
	let printing = $state.raw<PrintingPlace | null>(null);

	/** The episode a show airs within three weeks: whoever does not track it
	 *  opens on the season that is on, which is what brought most of them. */
	const onAir = $derived.by(() => {
		const next = detail?.coming;
		if (!next || item?.entry) return null;
		const at = Date.parse(next.air_at ?? `${next.air_date}T12:00:00Z`);
		return at - Date.now() < 21 * 86_400_000 ? next : null;
	});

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
		let waited = false;
		return watchOrderOf(id, (order) => {
			if (pageId !== id) return;
			watchOrder = order;
			if (order.pending) waited = true;
			else if (waited && untrack(() => detail?.item.kind) === 'tv') void readParts(id);
		});
	});
	const franchise = $derived(watchOrder?.franchise ?? null);
	const orderOpen = $derived(!!page.state.watchOrder && !!franchise);
	/**
	 * A title with a part before or after it says so under its buttons
	 * (`PartsStrip`), and that strip is the page's one watch order: its
	 * Whole order opens the rest. The card under the synopsis is only for a
	 * title the strip has nothing to say about (an extra, a title alone).
	 */
	const hasParts = $derived(!!franchise && !!partsAround(franchise));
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

	/** Covers of a story's other screens drawn before "All N". */
	const ALSO_SHOWN = 5;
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
		if (!item) return [];
		// What is read names only the light novel a manga was drawn from.
		if (isReading(item.kind)) return adaptations?.based_on ?? [];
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

	/** One line of covers to a tie, each headed by what ties them: the title a
	 *  remake is of, the manga a show is from, what a book was made into. */
	const tiedCovers = $derived.by(() => {
		const groups: { heading: string; list: Tied[]; menu?: (other: Tied) => MenuSource }[] = [];
		const put = (heading: string, one: Tied, menu?: (other: Tied) => MenuSource) => {
			const group = groups.find((g) => g.heading === heading);
			if (group) group.list.push(one);
			else groups.push({ heading, list: [one], menu });
		};
		// "Not an adaptation", for a pair that is wrong.
		const fix = (other: Tied) => adaptationMenu(other as SearchItem);
		for (const r of relatedScreens) {
			put(RELATION_WORD[r.relation] ?? 'Related', r);
		}
		// A manga's own source is AniList's word, not a pair to take back.
		const paired = !item || !isReading(item.kind);
		for (const b of basedOn) put(`Based on the ${stem(b)}`, b, paired ? fix : undefined);
		for (const o of onScreen) put(`Made from this ${stem(item)}`, o, fix);
		for (const m of adaptations?.manga ?? []) put('Manga', m);
		for (const n of adaptations?.light_novels ?? []) put('Light novels', n);
		return groups;
	});
	/** A title as a strip of covers draws it. */
	type Tied = TitleRef &
		Pick<SearchItem, 'kind' | 'name' | 'poster_path' | 'year' | 'format'> & {
			in_library?: SearchItem['in_library'];
		};
	const stem = (
		t:
			Pick<SearchItem, 'kind' | 'format'> | { kind: Kind; light_novel?: boolean } | null | undefined
	) =>
		!t
			? 'book'
			: isLightNovel(t)
				? 'light novel'
				: t.kind === 'manga' || t.kind === 'comic'
					? t.kind
					: 'book';

	let shelfPicker = $state<AddToShelf | undefined>();

	/**
	 * The title's buttons stay on one line. The shelf, Share and the note are
	 * drawn while there is room, in that order, and are in the "…" menu
	 * otherwise; what else the row holds ("Mark S18E802 watched", a score) decides.
	 */
	const SPARE_ICON = 60; // An icon and the gap beside it.
	let actionsBox = $state<HTMLElement>();
	let actionsWidth = $state(0);
	let taken = $state(Infinity);
	const spare = $derived(
		item && isReading(item.kind)
			? (['shelf', 'note'] as const)
			: (['shelf', 'share', 'note'] as const)
	);
	function roomFor(button: 'shelf' | 'share' | 'note'): boolean {
		const place = (spare as readonly string[]).indexOf(button);
		return place >= 0 && taken + (place + 1) * SPARE_ICON <= actionsWidth;
	}
	$effect(() => {
		const row = actionsBox?.querySelector('.track');
		if (!row) return;
		const measure = () => {
			const kept = [...row.children].filter(
				(el) => !el.matches('.add, .note-button, .share-button')
			);
			taken = kept.reduce((sum, el) => sum + (el as HTMLElement).offsetWidth + 10, -10);
		};
		// A button that changes its words or its width, or comes and goes.
		const sizes = new ResizeObserver(measure);
		const watch = () => {
			sizes.disconnect();
			for (const el of row.children) sizes.observe(el);
			measure();
		};
		const kids = new MutationObserver(watch);
		kids.observe(row, { childList: true });
		watch();
		return () => {
			sizes.disconnect();
			kids.disconnect();
		};
	});

	/** What the "…" offers besides the library's own lines, read as it opens. */
	function moreItems(): MenuEntry[] {
		if (!item) return [];
		const t = item;
		const entry = t.entry;
		const out: MenuEntry[] = [];
		// The filled button marks a film seen; without one, the menu does.
		if (entry && t.kind === 'movie' && entry.status !== 'completed' && !nextStep) {
			out.push({ label: 'Mark watched', icon: 'check', run: markFilmWatched });
		}
		if (entry?.status === 'completed' && !isReading(t.kind)) {
			out.push({ label: 'Watched it again', icon: 'repeat', run: watchedAgain });
		}
		if (entry && (history?.rewatches ?? 0) > 0) {
			out.push({ label: 'Take back a rewatch', icon: 'undo', run: takeBackRewatch });
		}
		if (
			entry &&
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
		if (entry && t.kind === 'tv' && entry.status !== 'completed' && reachable.together) {
			out.push({
				label: companions.length ? 'Who you watch it with…' : 'Watching with…',
				icon: 'users',
				run: () => void sayWith()
			});
		}
		if (filmDay && reachable.together) {
			out.push({
				label: companions.length ? 'Who you watched it with…' : 'Watched with…',
				icon: 'users',
				run: () => void sayWith()
			});
		}
		if (session.authenticated) {
			out.push({ label: 'Recommend to…', icon: 'share', run: () => void recommendTitle(t) });
		}
		// The buttons there was no room for are lines here: on a phone both.
		if (phone.current || !roomFor('shelf')) {
			out.push({
				label: 'Add to collection',
				icon: 'bookmark',
				// After the menu's own click has finished closing things.
				run: () => void setTimeout(() => shelfPicker?.show(), 0)
			});
		}
		if (phone.current || !roomFor('note')) {
			out.push({
				label: savedNote ? 'Edit your note' : 'Add a note',
				icon: 'pencil',
				run: () => void setTimeout(openNote, 0)
			});
		}
		if (typeof navigator.share === 'function') {
			out.push({ label: 'Share elsewhere…', icon: 'external', run: share });
		}
		out.push({ label: 'Copy link', icon: 'link', run: copyLink });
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

	/** The dates behind "Watched 3 times", in a dialog. */
	let historyOpen = $state(false);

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

<!-- A note on any title, from the row of buttons: tinted when there is one. -->
{#snippet noteButton()}
	<button
		class="btn icon note-button"
		class:on={!!savedNote}
		title={savedNote ? 'Your note' : 'Add a note'}
		aria-label={savedNote ? 'Your note' : 'Add a note'}
		aria-expanded={noting}
		onclick={openNote}
	>
		<Icon name="pencil" size={20} />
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

{#snippet whereToWatch(item: LibraryItem, detail: TitleDetail)}
	{#if watchCard && providers}
		<section class="duo-part" aria-labelledby="where-title">
			<div class="section-head">
				<h2 id="where-title">
					{isReading(item.kind) ? 'Where to read' : 'Where to watch'}
				</h2>
				{#if fromJustWatch && session.status?.authenticated}
					<a
						class="region"
						href="/settings#watching"
						title="Change your region"
						aria-label="Region {codeName('region', detail.provider_region)}: change it in Settings"
						>{detail.provider_region}</a
					>
				{:else if fromJustWatch}
					<span class="region">{detail.provider_region}</span>
				{/if}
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
						<Icon name={nowhereLine(item, today) === 'In cinemas' ? 'ticket' : 'tv'} size={16} />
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

<!-- Linked, never ordered: a remake's original, the film a series came
     from, the book a film was made from. -->
{#snippet relatedRows()}
	{#each tiedCovers as group (group.heading)}
		{@render screenCovers(group.list, group.heading, group.menu)}
	{/each}
	{#if alsoMade.length}{@render screenCovers(alsoMade, 'Also made from it')}{/if}
{/snippet}

<!-- The titles one tie joins (the manga it is from, what was made from it) as
     small covers, five across, each named on hover, on every title alike. -->
{#snippet screenCovers(list: Tied[], heading: string, menu?: (other: Tied) => MenuSource)}
	{#if list.length}
		<div class="also">
			<div class="also-head">
				<span class="tie" id={`tie-${heading.replace(/\W+/g, '-')}`}>{heading}</span>
				{#if list.length > ALSO_SHOWN}
					<button class="see-all hit" onclick={() => (alsoOpen[heading] = !alsoOpen[heading])}>
						{alsoOpen[heading] ? 'Fewer' : `All ${list.length}`}
					</button>
				{/if}
			</div>
			<ul class="also-covers" aria-labelledby={`tie-${heading.replace(/\W+/g, '-')}`}>
				{#each alsoOpen[heading] ? list : list.slice(0, ALSO_SHOWN) as a (titleKey(a))}
					{@const what = [
						a.name,
						kindLabel(a),
						a.year,
						a.in_library ? statusLabel(a.in_library, a.kind) : null
					]
						.filter(Boolean)
						.join(' · ')}
					<li>
						<svelte:element
							this={titleHref(a) ? 'a' : 'span'}
							class="also-one"
							href={titleHref(a) ?? undefined}
							rel={titleRel(titleHref(a))}
							title={what}
							aria-label={what}
							use:contextMenu={menu?.(a)}
						>
							<span class="also-cover">
								{#if a.poster_path}
									<img src={img(a.poster_path, 'w92')} alt="" loading="lazy" />
								{:else}
									<span class="also-name">{a.name}</span>
								{/if}
							</span>
							<span class="also-year">{a.year ?? kindLabel(a)}</span>
						</svelte:element>
					</li>
				{/each}
			</ul>
		</div>
	{/if}
{/snippet}

<!-- The panel of facts: beside the name on a computer, down the page on a
     phone. `rows` is false where the tied titles stand as cards of their own. -->
{#snippet information(rows: boolean)}
	<aside class="card info" aria-labelledby="info-title">
		<h2 id="info-title">Information</h2>
		{#if infoRows.length}
			<dl>
				{#each infoRows as row (row.label)}
					<div class="fact">
						<dt>{row.label}</dt>
						<dd>
							{#if row.links}
								{#each row.links as link, i (link.href)}{i > 0 ? ', ' : ''}<a href={link.href}
										>{link.name}</a
									>{/each}
							{:else}{row.value}{/if}
						</dd>
					</div>
				{/each}
			</dl>
		{/if}
		{#if rows}{@render relatedRows()}{/if}
		<Scores {scores} />
		{#if links.length}
			<ul class="elsewhere" aria-label="{item?.name ?? ''} elsewhere">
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
{/snippet}

<!-- A book's series in reading order: covers and their place, this one marked. -->
{#snippet seriesRow()}
	{#if seriesBooks.length && series}
		<section class="block series" id="series">
			<div class="section-head">
				<h2>
					{series.name}{series.position
						? ` · book ${place(series.position)} of ${seriesBooks.length}`
						: ''}
				</h2>
				<a class="see-all hit" href="/search?q={encodeURIComponent(series.name)}&type=books"
					>See all</a
				>
			</div>
			<ul class="series-books">
				{#each seriesBooks as book (book.hardcover_id)}
					{@const here = book.position === series.position}
					<li>
						<svelte:element
							this={here ? 'span' : 'a'}
							class="series-book"
							class:here
							href={here ? undefined : `/title/hardcover/${book.hardcover_id}`}
							title={book.name}
							aria-current={here ? 'page' : undefined}
						>
							<span class="series-cover">
								<BookCover card src={img(book.poster_path, 'w342')} name={book.name} />
							</span>
							<span class="series-place">{place(book.position)}</span>
						</svelte:element>
					</li>
				{/each}
			</ul>
		</section>
	{/if}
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
	{@const tied = tiedCovers.length + alsoMade.length > 0}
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
				<!-- A book is lit by its cover's colour: its cover is drawn as the
				     book itself, not stretched behind it. -->
				<div class="book-light" aria-hidden="true"></div>
			{:else if item.poster_path}
				<!-- No picture of its own: its poster, blurred, gives the page its colour. -->
				<img class="wash" src={img(item.poster_path, 'w92')} alt="" />
			{/if}
			{#if ambient && !trailerOpen && item.backdrop_path}
				<div class="ambient" class:lifted={ambientPlaying} aria-hidden="true">
					<!-- YouTube plays most trailers only for a page that says where it
					     is, as the trailer player below does. -->
					<iframe
						bind:this={ambientFrame}
						onload={() => listen(ambientFrame)}
						src="https://www.youtube-nocookie.com/embed/{ambient}?autoplay=1&mute=1&controls=0&playsinline=1&rel=0&disablekb=1&iv_load_policy=3&fs=0&start={AMBIENT_FROM}&enablejsapi=1"
						title="Trailer"
						tabindex="-1"
						referrerpolicy="strict-origin-when-cross-origin"
						allow={frameAllow('autoplay; encrypted-media')}
					></iframe>
				</div>
			{/if}
			<div class="veil" aria-hidden="true"></div>

			{#if phone.current}
				<!-- A phone's way back and its two icons, on the picture. -->
				<div class="hero-top">
					<a class="btn icon over" href="/" aria-label="Back" onclick={goBack}>
						<Icon name="chevron-left" size={20} />
					</a>
					<span class="hero-top-end">
						{#if !isReading(item.kind)}
							<button class="btn icon over" title="Share" aria-label="Share" onclick={shareIt}>
								<Icon name="share" size={20} />
							</button>
						{/if}
						<button
							class="btn icon over"
							title="More"
							aria-label="More actions"
							aria-haspopup="menu"
							onclick={(e) => dock?.openMore(e)}
						>
							<Icon name="more" size={20} />
						</button>
					</span>
				</div>
			{/if}

			<div class="hero-inner">
				<div
					class="poster-slot"
					class:bound={isReading(item.kind)}
					class:blank={!isReading(item.kind) && !item.poster_path}
					style:view-transition-name="poster-t{item.id}"
				>
					{#if isReading(item.kind)}
						<BookCover
							src={img(item.poster_path, 'w342')}
							srcset={item.poster_path
								? `${img(item.poster_path, 'w342')} 342w, ${img(item.poster_path, 'w500')} 500w`
								: undefined}
							sizes="(max-width: 760px) 150px, 250px"
							name={item.name}
							author={detail.authors?.[0] ?? null}
							pages={item.pages}
						/>
					{:else if item.poster_path}
						<img src={img(item.poster_path, 'w342')} alt="Poster for {item.name}" />
					{:else}
						<span class="poster-name" aria-hidden="true">{item.name}</span>
					{/if}
				</div>

				<div class="hero-text">
					<!-- The name and the two quiet lines under it: beside the poster on
					     a phone, at the head of the column on a computer. -->
					<div class="name-block">
						<h1>{item.name}</h1>

						{#if detail.authors?.length}
							<!-- A writer has no page here: a name opens their books, or their comics. -->
							{@const writers = detail.authors.slice(0, 3)}
							<p class="byline">
								{#each writers as name, i (name)}{#if i > 0}{i === writers.length - 1
											? ' and '
											: ', '}{/if}<a
										href="/search?q={encodeURIComponent(name)}&type={item.kind === 'comic'
											? 'comics'
											: 'books'}">{name}</a
									>{/each}
							</p>
						{:else if authors.length}
							<p class="byline">
								{#each authors as a, i (a.id)}{#if i > 0}{i === authors.length - 1
											? ' and '
											: ', '}{/if}<a href="/person/{a.id}">{a.name}</a>{/each}
							</p>
						{/if}

						{#if !isBook && (chip || metaLine.length)}
							<!-- Each fact carries its dot in its own left margin, which the
							     line's edge cuts off: no line starts or ends with one. -->
							<div class="meta">
								<div class="meta-flow">
									<span class="lead">
										{#if chip}<span class="state-chip">{chip}</span>{/if}
										{metaLine[0] ?? ''}
									</span>
									{#each metaLine.slice(1) as bit (bit)}
										<span>{bit}</span>
									{/each}
								</div>
							</div>
						{/if}

						<!-- One score, then who keeps it here; a book's year and pages
						     ride the same line, and a phone keeps your own rating on it. -->
						<div class="meta score-line">
							<div class="meta-flow">
								{#if heroScore}
									<span class="lead score" title={heroScore.title}>
										<Icon name="star" size={16} filled />
										<strong>{heroScore.text}</strong>
									</span>
								{/if}
								{#if isBook}
									{#each metaLine as bit (bit)}
										<span>{bit}</span>
									{/each}
								{/if}
								<KeepersLine
									titleId={item.id}
									kind={item.kind}
									status={item.entry?.status ?? null}
								/>
								{#if phone.current && item.entry}
									<span class="your-rating">
										<TrackControls part="rating" {item} onchange={updateItem} />
									</span>
								{/if}
							</div>
						</div>
					</div>

					{#if isReading(item.kind) && item.entry}
						<div class="reading" class:none={oneBook}>
							<ChapterCount {item} onchange={updateItem} />
							{#if printing && !item.volume?.edition}
								<p class="printing">{printing.name} · {printing.read} of {printing.of} read</p>
							{/if}
						</div>
					{:else if item.total_episodes > 0 && item.entry}
						<a class="card progress-card" href="#seasons">
							<span class="progress-words">
								<strong>{item.watched_episodes} of {item.total_episodes} episodes</strong>
								{#if detail.next_up}
									<span class="next">
										Up next
										{episodeCode(detail.next_up.season_number, detail.next_up.episode_number)}
										{#if detail.next_up.air_date && detail.next_up.air_date > today}
											· {prettyDate(detail.next_up.air_date)}
											· {airTime(detail.next_up.air_at)}
										{/if}
									</span>
								{/if}
								<span class="percent">
									{Math.round((item.watched_episodes / item.total_episodes) * 100)}%
								</span>
							</span>
							<span class="bar">
								<i style:width="{(item.watched_episodes / item.total_episodes) * 100}%"></i>
							</span>
						</a>
					{/if}

					{#if !phone.current}
						<!-- What to do with it: the filled button, the status, then icons;
						     everything else, Remove last, behind the "…". -->
						<div
							class="actions"
							class:tight={actionsWidth < 560}
							class:tighter={actionsWidth < 540}
							bind:this={actionsBox}
							bind:clientWidth={actionsWidth}
						>
							<TrackControls
								{item}
								onchange={updateItem}
								onepisodes={async (updated) => {
									await refreshAfterEpisodes(updated);
									seasonsVersion++;
								}}
								more={moreItems}
								next={nextStep}
							>
								{#if roomFor('shelf')}
									<AddToShelf bind:this={shelfPicker} titleId={item.id} name={item.name} />
								{/if}
								{#if roomFor('note')}{@render noteButton()}{/if}
								{#if roomFor('share')}
									<button
										class="btn icon share-button"
										title="Share"
										aria-label="Share"
										onclick={shareIt}
									>
										<Icon name="share" size={20} />
									</button>
								{/if}
							</TrackControls>
						</div>
						{#if !roomFor('shelf')}
							<div class="shelf-holder">
								<AddToShelf bind:this={shelfPicker} titleId={item.id} name={item.name} />
							</div>
						{/if}
					{:else}
						<!-- Not drawn on a phone, but there: the "…" opens its list. -->
						<div class="shelf-holder">
							<AddToShelf bind:this={shelfPicker} titleId={item.id} name={item.name} />
						</div>
					{/if}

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

					{#if history && (history.started || history.finished || history.rewatches > 0)}
						<p class="history">
							{#if item.kind === 'movie' && history.rewatches > 0}
								<!-- A date alone reads as the first time; this one is the last. -->
								<span>Watched {times(history.rewatches + 1)}</span>
								{#if history.finished}
									{@render dayEdit('Last on', 'finished', history.finished)}
								{/if}
								<button
									type="button"
									class="rewatched"
									aria-haspopup="dialog"
									onclick={() => (historyOpen = true)}
								>
									<Icon name="clock" size={13} />
									Watch history
								</button>
							{:else if history.started && history.started === history.finished}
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
							{#if history.rewatches > 0 && item.kind !== 'movie'}
								<button type="button" class="rewatched" aria-haspopup="menu" onclick={rewatchMenu}>
									<Icon name="repeat" size={13} />
									Rewatched {times(history.rewatches)}
								</button>
							{/if}
						</p>
						{#if item.kind === 'movie'}
							<WatchHistory
								titleId={item.id}
								name={item.name}
								times={history.rewatches + 1}
								bind:open={historyOpen}
							/>
						{/if}
					{/if}

					{#if franchise && hasParts}
						<PartsStrip {franchise} onopen={openOrder} />
					{/if}

					<!-- A phone lists a book's series before what it is about. -->
					{#if phone.current && isBook}{@render seriesRow()}{/if}

					{#if item.overview || detail.tagline}
						<!-- What it is about, with the title: under its name and its
						     buttons, as on the back of a cover. -->
						<div class="blurb">
							{#if detail.tagline}<p class="tagline">{detail.tagline}</p>{/if}
							{#if item.overview}
								<p class="overview" class:clamped={!overviewOpen} use:cut>{item.overview}</p>
								{#if blurbCut && !overviewOpen}
									<button class="more-text hit" onclick={() => (overviewOpen = true)}>More</button>
								{/if}
							{/if}
						</div>
					{/if}

					{#if phone.current && tied}
						<!-- A phone has no panel beside the name: each tie is a card. -->
						<section class="ties" aria-label="Related">{@render relatedRows()}</section>
					{/if}
				</div>

				{#if !phone.current && (infoRows.length || links.length || tied)}
					<div class="side">
						{@render information(true)}
					</div>
				{/if}
			</div>
		</header>

		<div class="page body">
			<!-- Outside Later: the series link scrolls here, so it is on the page
			     from the start. -->
			{#if !(phone.current && isBook)}{@render seriesRow()}{/if}

			{#if item.kind === 'manga'}
				<VolumeShelves {item} onchange={updateItem} onplace={(at) => (printing = at)} />
			{:else if item.kind === 'comic'}
				<VolumeShelves {item} onchange={updateItem} onplace={(at) => (printing = at)} />
				<ComicIssues {item} onchange={updateItem} />
				<ComicUniverse titleId={item.id} />
			{/if}

			<Later>
				{#if franchise && !hasParts}
					<WatchOrderCard {franchise} onopen={openOrder} />
				{/if}

				<!-- A note is nothing on the page until there is one: the pencil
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

			<!-- On a phone the page is one column: where to watch it comes before
			     the episodes and the cast, not after them. -->
			{#if phone.current && watchCard}<div class="duo">
					{@render whereToWatch(item, detail)}
				</div>{/if}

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
								parts={detail.season_parts ?? []}
							/>
							{#key `${item.id}-${seasonsVersion}`}
								<SeasonList
									titleId={item.id}
									fallbackStill={item.backdrop_path}
									fallbackPoster={item.poster_path}
									seasons={detail.seasons}
									ratings={detail.ratings ?? []}
									initialSeason={detail.next_up?.season_number ?? onAir?.season ?? null}
									initialEpisode={detail.next_up?.episode_number ?? onAir?.episode ?? null}
									parts={detail.season_parts ?? []}
									{partNames}
									showName={item.name}
									onprogress={refreshAfterEpisodes}
								/>
							{/key}
						{/if}
					</section>
				{/if}
			</Later>

			<Later room="300px">
				{#if cast.length}
					<section class="block cast">
						<Rail title="Cast" width={phone.current ? '80px' : '150px'}>
							{#snippet action()}
								{#if cast.length > CAST_SHOWN}
									<button class="see-all hit" onclick={() => (castAll = !castAll)}>
										{castAll ? 'Show fewer' : phone.current ? `All ${cast.length}` : 'All cast'}
									</button>
								{/if}
							{/snippet}
							{#each castShown as person (person.id)}
								<a class="person" href="/person/{person.id}">
									<span class="face">
										{#if person.profile_path}
											<img src={img(person.profile_path, 'w185')} alt="" loading="lazy" />
										{:else}
											<!-- No portrait: the title's backdrop, cropped by name, under
											     their initials, so a row of them never repeats one picture. -->
											<Monogram
												name={person.name}
												backdrop={img(item.backdrop_path, 'w300') ?? poster}
											/>
										{/if}
									</span>
									<span class="pname">{person.name}</span>
									{#if person.character}<span class="role">{person.character}</span>{/if}
									{#if person.episodes}
										<span class="role eps"
											>{person.episodes} {person.episodes === 1 ? 'ep.' : 'eps.'}</span
										>
									{/if}
								</a>
							{/each}
						</Rail>
					</section>
				{/if}
			</Later>

			<Later room="300px">
				{#if (watchCard && !phone.current) || others.length}
					<div class="duo">
						{#if !phone.current}{@render whereToWatch(item, detail)}{/if}
						{#if others.length}
							<section class="duo-part" aria-labelledby="others-title">
								<div class="section-head"><h2 id="others-title">On {NAME}</h2></div>
								<div class="card mini-card others">{@render otherList()}</div>
							</section>
						{/if}
					</div>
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
											allow={frameAllow(
												'accelerometer; autoplay; clipboard-write; encrypted-media; picture-in-picture'
											)}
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
				<!-- Everyone who made it, and on a phone the facts of it: reference,
				     so it comes last but one, in groups with room between them. -->
				{#if awards.length}
					<section class="block" aria-labelledby="awards-title"><Awards list={awards} /></section>
				{/if}

				{#if !isBook && (crew.length || shownStudios.length)}
					<section class="block details" aria-labelledby="details-title">
						<div class="section-head"><h2 id="details-title">Details</h2></div>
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
					</section>
				{/if}

				{#if phone.current && (infoRows.length || links.length)}
					<section class="block">{@render information(false)}</section>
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

		{#if phone.current}
			<!-- A phone's two buttons, at the foot of the screen for as long as
			     the page is open: the tab bar steps aside here. -->
			<div class="act-bar">
				<TrackControls
					bind:this={dock}
					part="bar"
					{item}
					onchange={updateItem}
					onepisodes={async (updated) => {
						await refreshAfterEpisodes(updated);
						seasonsVersion++;
					}}
					more={moreItems}
					next={nextStep}
				/>
			</div>
		{/if}
	</article>
	{#if orderOpen && franchise}
		{#await orderView() then { default: WatchOrderView }}
			<WatchOrderView
				{franchise}
				related={relatedScreens}
				onclose={closeOrder}
				onchange={() => {
					// Marked from the order: the page and its order are both read again.
					seasonsVersion++;
					void reloadAfterTick();
				}}
			/>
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
		/* The poster's colour comes with an ink that reads on it as it is, so
		   a filled button takes it undeepened. */
		--accent-deepen: 0%;
		--fill: var(--poster-accent);
	}

	/* On a light page a pale poster colour would vanish as text and icons:
	   darken it, and put white on it. */
	:global(:root[data-tone='light']) .title-page.tinted {
		--accent: color-mix(in oklab, var(--poster-accent) 58%, #000);
		--accent-ink: #fff;
		--fill: color-mix(in oklab, var(--poster-accent) 58%, #000);
	}

	/* The light behind the page shows below the picture, as on every page. */
	.title-page {
		min-height: 100dvh;
	}

	/* A title's page is always longer than the screen. Waiting for it at that
	   height keeps the footer off the screen, where it stood for a moment and
	   was then pushed away. */
	.waiting {
		min-height: 100dvh;
	}

	/* --- The head of the page ---------------------------------------------
	   The picture runs across the top at a height of its own; over it stand
	   the cover, the name with what to do, and the facts as a panel. The
	   rows under it begin where the picture ends. */
	.hero {
		/* The picture's height, never the words': a hero that grew by a line
		   when a status or rating was saved must not zoom the picture. */
		--picture-h: 600px;
		position: relative;
		isolation: isolate;
		min-height: 608px;
		padding-top: calc(var(--header-h) + 60px);
	}

	/* A title with no picture: its poster's smallest copy, stretched and
	   softened past recognising, fills the head with its colours and fades
	   into the page. Stretching does most of the blurring, so the filter
	   stays small; drawn once, nothing blurs again while the page scrolls. */
	.wash {
		position: absolute;
		inset: 0 0 auto;
		width: 100%;
		height: var(--picture-h);
		object-fit: cover;
		z-index: -2;
		filter: blur(18px) saturate(1.6) brightness(0.6);
		mask-image: linear-gradient(to top, transparent 0, #000 60%);
		pointer-events: none;
		animation: backdrop-in 1100ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
	}

	:global(:root[data-tone='light']) .wash {
		filter: blur(18px) saturate(1.2) brightness(1.1);
		opacity: 0.45;
	}

	.backdrop {
		position: absolute;
		inset: 0 0 auto;
		width: 100%;
		height: var(--picture-h);
		object-fit: cover;
		object-position: center 18%;
		z-index: -2;
		/* The picture fades out itself, so its edge never shows as a line where
		   the page begins. */
		mask-image: linear-gradient(to top, transparent 0, #000 40%);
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

	/* The trailer behind the head: cut to cover like the picture, faded the
	   same way at the bottom, out of reach of the pointer. */
	.ambient {
		position: absolute;
		inset: 0 0 auto;
		height: var(--picture-h);
		overflow: hidden;
		pointer-events: none;
		mask-image: linear-gradient(to top, transparent 0, #000 40%);
		/* Under the picture, never hidden itself: a browser pauses a muted
		   video nobody can see, and YouTube flashes its button on resuming. */
		z-index: -3;
	}

	/* The picture thins out towards its foot, and the trailer under it showed
	   through there, playing, while the picture was still up. So the trailer
	   has a cover of its own in the page's colour, which lifts with the
	   picture and is back with it at once. */
	.ambient::after {
		content: '';
		position: absolute;
		inset: 0;
		background: var(--bg);
	}

	.ambient.lifted::after {
		opacity: 0;
		transition: opacity 700ms ease;
	}

	/* The picture lifts off once the trailer's time has moved past its start,
	   so the player's own buttons and its loading screen are never seen. It only
	   fades on the way out: when the player stops, it is back at once, before
	   YouTube can draw a button. */
	.backdrop.under {
		opacity: 0;
		transition: opacity 700ms ease;
	}

	/* Larger than the picture on every side: YouTube's title along the top
	   and its mark in the corner fall outside it. */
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

	/* The page's own colour over the picture, a little at the top and whole
	   where the picture ends, so the words on it read and the rows under it
	   start on the page. */
	.veil {
		position: absolute;
		inset: 0 0 auto;
		height: var(--picture-h);
		z-index: -1;
		background: linear-gradient(
			to bottom,
			color-mix(in srgb, var(--bg) 10%, transparent),
			color-mix(in srgb, var(--bg) 72%, transparent) 62%,
			var(--bg)
		);
		mask-image: linear-gradient(to top, transparent 0, #000 22%);
		pointer-events: none;
	}

	.hero:not(.pictured) .veil {
		display: none;
	}

	/* The page's colour gathers behind the words and thins out round them:
	   the veil alone leaves line art and bright pictures showing between the
	   letters. Heavier on a light theme, whose words have no shadow. */
	.hero.pictured .hero-text {
		--behind: 66%;
		position: relative;
		isolation: isolate;
	}

	:global(:root[data-tone='light']) .hero.pictured .hero-text {
		--behind: 86%;
	}

	.hero.pictured .hero-text::before {
		content: '';
		position: absolute;
		inset: -56px -72px;
		z-index: -1;
		background: color-mix(in srgb, var(--bg) var(--behind), transparent);
		mask-image:
			linear-gradient(to right, transparent, #000 72px, #000 calc(100% - 72px), transparent),
			linear-gradient(to bottom, transparent, #000 56px, #000 calc(100% - 56px), transparent);
		mask-composite: intersect;
		pointer-events: none;
	}

	/* The cover, then the words, rise in after the picture. */
	/* Which printing they read, and how far they are in it. */
	.printing {
		margin: 8px 0 0;
		color: var(--text-dim);
		font-size: 0.875rem;
		font-variant-numeric: tabular-nums;
	}

	.poster-slot {
		animation: rise-in 520ms cubic-bezier(0.2, 0.8, 0.2, 1) 80ms backwards;
	}

	.hero-text > :global(*),
	.side {
		animation: rise-in 520ms cubic-bezier(0.2, 0.8, 0.2, 1) 60ms backwards;
	}

	.hero-text > :global(*:nth-child(n + 2)) {
		animation-delay: 120ms;
	}

	@keyframes rise-in {
		from {
			opacity: 0;
			transform: translateY(12px);
		}
	}

	/* Three across: the cover, a column of words 600 wide at most, and the
	   panel of facts at the page's right edge. */
	.hero-inner {
		max-width: 1440px;
		margin: 0 auto;
		padding: 0 var(--page-pad);
		display: grid;
		grid-template-columns: 230px minmax(0, 1fr) 370px;
		gap: 32px 40px;
		align-items: start;
	}

	.poster-slot {
		width: 230px;
		aspect-ratio: 2 / 3;
		border-radius: 16px;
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

	/* No poster: its name stands where the artwork would. */
	/* A book has a shape and a shadow of its own. */
	.poster-slot.bound {
		aspect-ratio: auto;
		overflow: visible;
		border-radius: 0;
		box-shadow: none;
		background: none;
		animation: none;
	}

	.poster-slot.blank {
		display: grid;
		place-items: center;
		padding: 16px;
		border: 1px solid var(--line);
		box-shadow: none;
		text-align: center;
	}

	.poster-name {
		font-weight: 600;
		line-height: 1.25;
		color: var(--text-dim);
	}

	/* The words and the panel start a little under the cover's top edge. */
	.hero-text {
		display: flex;
		flex-direction: column;
		gap: 14px;
		min-width: 0;
		max-width: 600px;
		padding-top: 6px;
	}

	.name-block {
		display: flex;
		flex-direction: column;
		gap: 14px;
		min-width: 0;
	}

	.hero h1 {
		font-size: 3.25rem;
		font-weight: 700;
		line-height: 1.08;
		letter-spacing: -0.025em;
	}

	.byline {
		font-size: 0.9375rem;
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

	.meta {
		overflow: hidden;
		font-size: 0.9375rem;
		color: var(--text-dim);
	}

	.score-line {
		font-size: 0.875rem;
		color: var(--text-faint);
	}

	/* Nothing to say yet: no empty line between the name and the buttons. */
	.score-line:not(:has(:global(span))) {
		display: none;
	}

	/* Over a picture the small words keep an edge of their own: the shade
	   under them cannot be dark everywhere a picture is bright. */
	.hero.pictured .meta {
		text-shadow:
			0 1px 2px rgb(0 0 0 / 0.55),
			0 0 14px rgb(0 0 0 / 0.45);
	}

	.hero.pictured h1 {
		text-shadow: 0 2px 20px rgb(0 0 0 / 0.4);
	}

	.hero.pictured .score-line {
		color: var(--text-dim);
	}

	:global(:root[data-tone='light']) .hero.pictured .meta,
	:global(:root[data-tone='light']) .hero.pictured h1 {
		text-shadow: none;
	}

	.hero.pictured .meta .state-chip {
		text-shadow: none;
	}

	/* Each fact carries its dot in its own left margin, which the line's edge
	   cuts off. The counts of who keeps it come from a component of their
	   own, hence the open selector. */
	.meta-flow {
		--gap: 18px;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		row-gap: 4px;
		margin-left: calc(-1 * var(--gap));
	}

	.meta-flow > :global(span) {
		position: relative;
		padding-left: var(--gap);
	}

	.meta-flow > :global(span:not(.lead):not(.your-rating))::before {
		content: '·';
		/* Said by nothing that reads the page aloud, where that is known. */
		content: '·' / '';
		position: absolute;
		left: 0;
		width: var(--gap);
		text-align: center;
		color: var(--text-faint);
	}

	.score {
		display: inline-flex;
		align-items: center;
		gap: 6px;
	}

	.score :global(svg) {
		color: var(--warn);
	}

	.score strong {
		font-size: 0.9375rem;
		font-weight: 700;
		color: var(--text);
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

	/* What to do with it, in one row: every control 50 high, the filled one
	   first, the tinted one (a status, or the second thing to do) after it,
	   then icons. */
	.actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
	}

	.actions :global(.track) {
		flex: 1;
		min-width: 0;
	}

	.actions :global(.btn),
	.actions :global(.trigger),
	.actions :global(.rating > .chip) {
		min-height: 50px;
	}

	.actions :global(.btn.icon),
	.actions :global(.add .btn) {
		width: 50px;
		padding: 0;
	}

	.actions :global(.btn.large) {
		padding: 0 24px;
		font-weight: 600;
	}

	.actions :global(.add-first),
	.actions :global(.next) {
		min-width: 190px;
	}

	.actions :global(.start) {
		min-width: 130px;
	}

	/* The status reads as the tinted button it stands in for. */
	.actions :global(.select .trigger),
	.act-bar :global(.select .trigger) {
		padding: 0 18px;
		border-radius: var(--radius-btn);
		border-color: color-mix(in srgb, var(--accent) 75%, transparent);
		background: color-mix(in srgb, var(--accent) 10%, transparent);
		color: var(--accent-tint);
		font-size: 0.9375rem;
		font-weight: 600;
	}

	.actions :global(.rating > .chip) {
		padding: 0 16px;
		border-radius: var(--radius-btn);
		font-size: 0.9375rem;
	}

	/* A narrower column (a laptop's) draws the same row a little tighter, so
	   it stays on one line. */
	.actions.tight :global(.track) {
		gap: 8px;
	}

	.actions.tight :global(.btn.large:not(.icon)),
	.actions.tight :global(.select .trigger) {
		min-width: 0;
		padding: 0 14px;
	}

	.actions.tighter :global(.track) {
		gap: 6px;
	}

	.actions.tighter :global(.btn.large:not(.icon)),
	.actions.tighter :global(.select .trigger) {
		padding: 0 11px;
	}

	.actions.tighter :global(.btn.icon) {
		width: 42px;
	}

	/* The shelf button is its icon at every size; its name is its label. */
	.actions :global(.add .btn .label) {
		display: none;
	}

	/* A phone keeps the shelf list behind its "…": the button is not drawn. */
	.shelf-holder {
		display: none;
	}

	/* How far along, as a panel of its own: the count, what is next, the
	   share of it, and a bar under them. */
	.progress-card {
		display: flex;
		flex-direction: column;
		gap: 10px;
		padding: 16px;
		color: inherit;
		text-decoration: none;
	}

	.progress-words {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 4px 12px;
	}

	.progress-words strong {
		font-size: 1rem;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}

	.progress-words .next {
		font-size: 0.8125rem;
		color: var(--text-faint);
		font-variant-numeric: tabular-nums;
	}

	.progress-words .percent {
		margin-left: auto;
		font-size: 0.875rem;
		color: var(--text-dim);
		font-variant-numeric: tabular-nums;
	}

	.progress-card:hover .next {
		color: var(--accent-tint);
	}

	.bar {
		display: block;
		height: 6px;
		border-radius: 3px;
		background: var(--line-strong);
		overflow: hidden;
	}

	.bar i {
		display: block;
		height: 100%;
		border-radius: 3px;
		background: var(--accent);
		transition: width var(--slow) var(--ease);
	}

	/* Who a show is being watched with: a line, not a control, until tapped. */
	.with-line {
		display: inline-flex;
		align-self: flex-start;
		align-items: center;
		gap: 6px;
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

	/* What it is about, under the buttons, in the same column as its name. */
	.blurb {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 8px;
	}

	.tagline {
		font-style: italic;
		font-size: 0.9375rem;
		color: var(--text-dim);
	}

	.overview {
		font-size: 0.9375rem;
		line-height: 1.55;
		color: var(--text-dim);
		white-space: pre-line;
	}

	/* Cut short, its paragraphs run on: an empty line between two of them
	   could be the last line shown, with only the dots on it. */
	.overview.clamped {
		white-space: normal;
		display: -webkit-box;
		-webkit-line-clamp: 6;
		line-clamp: 6;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	/* --- Information --------------------------------------------------------
	   A panel of labels and what they say, then the titles this one is tied
	   to, each a row that opens it. */
	.side {
		display: flex;
		flex-direction: column;
		gap: 40px;
		min-width: 0;
		padding-top: 6px;
	}

	.info {
		display: flex;
		flex-direction: column;
		gap: 4px;
		min-width: 0;
		padding: 16px;
	}

	/* On a picture the panel brings its own shade: the picture may be bright
	   where it stands, and its labels are quiet. */
	.hero.pictured .info,
	.hero.pictured .progress-card,
	.hero.pictured .reading :global(.card) {
		background: color-mix(in srgb, var(--bg) 58%, transparent);
		backdrop-filter: var(--frost);
	}

	.info h2 {
		margin-bottom: 4px;
		font-size: 1rem;
		font-weight: 700;
	}

	.info dl {
		margin: 0;
	}

	/* A label and what it says, side by side: the label keeps its words
	   whole, the value wraps. */
	.fact {
		display: grid;
		grid-template-columns: 100px minmax(0, 1fr);
		gap: 12px;
		padding: 5px 0;
		font-size: 0.8125rem;
		line-height: 16px;
	}

	.fact dt {
		color: var(--text-faint);
		overflow-wrap: normal;
	}

	.fact dd {
		margin: 0;
		min-width: 0;
		font-weight: 500;
	}

	.fact dd a {
		color: inherit;
		text-decoration: none;
	}

	.fact dd a:hover {
		color: var(--accent-tint);
		text-decoration: underline;
		text-underline-offset: 3px;
	}

	/* Each title this one is tied to is a card of its own: under the words,
	   as many across as the column holds. */
	/* A book on its own has no way through to show. */
	.reading.none {
		display: none;
	}

	.ties {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 250px), 1fr));
		gap: 10px;
	}

	.also {
		display: grid;
		gap: 8px;
		padding: 10px 0 4px;
	}

	.also-head {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 12px;
	}

	.also-head .see-all {
		font-size: 0.75rem;
		font-weight: 600;
	}

	/* Five across at most 84 px each: where the panel runs the page's
	   width, covers the width of a fifth of it were posters. */
	.also-covers {
		display: grid;
		grid-template-columns: repeat(5, minmax(0, 84px));
		gap: 8px;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.also-one {
		display: grid;
		gap: 5px;
		color: inherit;
		text-decoration: none;
	}

	.also-cover {
		position: relative;
		display: grid;
		place-items: center;
		aspect-ratio: 2 / 3;
		border-radius: 6px;
		overflow: hidden;
		background: var(--bg-elev-2);
		box-shadow: 0 0 0 1px var(--line);
		transition:
			transform var(--fast) var(--ease),
			box-shadow var(--fast) var(--ease);
	}

	a.also-one:hover .also-cover,
	a.also-one:focus-visible .also-cover {
		transform: translateY(-2px);
		box-shadow: 0 0 0 2px var(--accent);
	}

	.also-cover img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.also-name {
		padding: 4px;
		font-size: 0.625rem;
		line-height: 1.2;
		text-align: center;
		color: var(--text-dim);
		overflow-wrap: anywhere;
	}

	.also-year {
		font-size: 0.75rem;
		text-align: center;
		color: var(--text-dim);
		font-variant-numeric: tabular-nums;
	}

	/* A phone draws each tie as a card; the strip is one card, the screen's width. */
	.ties .also {
		grid-column: 1 / -1;
		padding: 12px 14px;
		border: 1px solid var(--line);
		border-radius: 18px;
		background: var(--bg-elev);
		box-shadow: var(--lift);
	}

	.tie {
		font-size: 0.6875rem;
		font-weight: 600;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--text-faint);
	}

	.info :global(.scores) {
		margin-top: 8px;
	}

	.elsewhere {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		margin: 8px 0 0;
		padding: 0;
		list-style: none;
	}

	/* --- The rows under the head ------------------------------------------ */
	.body {
		/* One rhythm down the page: every section the same distance from the
		   next, its heading the same size, its content the page's width. */
		--section-gap: 48px;
		padding-top: 32px;
	}

	.block,
	.duo {
		margin-bottom: var(--section-gap);
	}

	.see-all {
		color: var(--accent);
		font: inherit;
		font-size: 0.8125rem;
		font-weight: 600;
		text-decoration: none;
		background: none;
		border: 0;
		padding: 0;
		cursor: pointer;
	}

	/* A book's series: covers in reading order with their place under them,
	   this book's in the accent. */
	.series {
		max-width: 860px;
		/* Reached from a link: its heading clears the top bar. */
		scroll-margin-top: calc(var(--header-h) + 24px);
	}

	.series-books {
		display: flex;
		gap: 18px;
		margin: 0;
		/* A turned book stands a little out of its room, and a row that
		   scrolls cuts what leaves it. */
		padding: 6px 0 4px;
		list-style: none;
		overflow-x: auto;
		scrollbar-width: none;
	}

	.series-book {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 8px;
		color: var(--text-faint);
		font-size: 0.8125rem;
		font-weight: 500;
		text-decoration: none;
		font-variant-numeric: tabular-nums;
	}

	.series-cover {
		display: block;
		width: 120px;
		margin-bottom: 6px;
		transition: transform var(--fast) var(--ease);
	}

	a.series-book:hover .series-cover {
		transform: translateY(-3px);
	}

	.series-book.here {
		color: var(--accent-tint);
		font-weight: 700;
	}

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
		text-decoration: none;
	}

	.region:hover {
		color: var(--accent);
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

	/* Who is in it: a round portrait, the name, and who they play. */
	.person {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 6px;
		min-width: 0;
		color: inherit;
		text-align: center;
		text-decoration: none;
	}

	.face {
		position: relative;
		display: grid;
		place-items: center;
		width: 84px;
		height: 84px;
		border-radius: 50%;
		overflow: hidden;
		background: var(--bg-elev-2);
		font-size: 1.3rem;
		color: var(--text-faint);
		transition: transform var(--slow) var(--ease);
	}

	.person:hover .face {
		transform: scale(1.05);
	}

	/* Laid over the circle. As a grid item its height never met the circle's:
	   the portrait stood whole from its top, and a chin low in it was cut. */
	.face img {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: center 36%;
	}

	.pname {
		font-size: 0.8125rem;
		font-weight: 600;
		line-height: 1.25;
	}

	.role {
		font-size: 0.75rem;
		line-height: 1.25;
		color: var(--text-faint);
	}

	.eps {
		font-variant-numeric: tabular-nums;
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

	/* A description cut short (six lines, three on a phone) opens in full. */
	.more-text {
		display: inline-block;
		margin-top: 6px;
		padding: 0;
		border: none;
		background: none;
		color: var(--accent-tint);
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

	/* Details: who made it and where, each group a small heading and room
	   around it. */
	.details-made {
		display: grid;
		gap: 32px;
		min-width: 0;
	}

	.details .eyebrow {
		display: block;
		margin-bottom: 12px;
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

	/* A film's opens its dates; any other's, Watched it again and Take back a rewatch. */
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

	/* --- A book's page ----------------------------------------------------
	   A book has no wide picture of its own, so its page is not built on one:
	   the cover stands as the book, in a light taken from its colour. */
	.hero.book {
		--book-glow: var(--poster-accent, var(--accent));
		min-height: 568px;
		overflow: clip;
	}

	.book-light {
		position: absolute;
		inset: 0 0 auto;
		height: var(--picture-h);
		z-index: -2;
		pointer-events: none;
		background:
			radial-gradient(
				38% 62% at 14% 40%,
				color-mix(in oklab, var(--book-glow) 30%, transparent),
				transparent 72%
			),
			radial-gradient(
				46% 54% at 88% 8%,
				color-mix(in oklab, var(--book-glow) 14%, transparent),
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

	:global(:root[data-tone='light']) .book-light::after {
		opacity: 0.14;
		mix-blend-mode: multiply;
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

	@media (prefers-reduced-motion: reduce) {
		.book-light {
			animation: none;
		}
	}

	/* The book stands a little in from the page's edge, with room for its
	   pages, which turn out to the right. */
	.hero.book .hero-inner {
		grid-template-columns: 270px minmax(0, 1fr) 370px;
	}

	.hero.book .poster-slot {
		width: 250px;
		margin: 0 10px 22px;
	}

	.hero.book .hero-text {
		max-width: 560px;
	}

	.hero.book h1 {
		font-size: 3rem;
	}

	.hero.book .byline {
		font-size: 1.0625rem;
	}

	.hero.book .byline a {
		color: var(--accent-tint);
	}

	.hero.book + .body .series {
		margin-left: 10px;
	}

	/* --- A narrower window --------------------------------------------------
	   The panel of facts leaves the side and stands under the cover and the
	   words, its panels side by side. */
	@media (max-width: 1180px) {
		.hero-inner {
			grid-template-columns: 230px minmax(0, 1fr);
		}

		.hero.book .hero-inner {
			grid-template-columns: 270px minmax(0, 1fr);
		}

		.side {
			grid-column: 1 / -1;
			flex-direction: row;
			flex-wrap: wrap;
			align-items: flex-start;
			gap: 16px;
			padding-top: 0;
		}

		.side > :global(*) {
			flex: 1 1 320px;
		}
	}

	@media (max-width: 900px) {
		.hero-inner {
			grid-template-columns: 180px minmax(0, 1fr);
			column-gap: 28px;
		}

		.poster-slot {
			width: 180px;
		}

		.hero.book .hero-inner {
			grid-template-columns: 200px minmax(0, 1fr);
		}

		.hero.book .poster-slot {
			width: 180px;
		}

		.hero h1,
		.hero.book h1 {
			font-size: 2.5rem;
		}

		.duo {
			grid-template-columns: minmax(0, 1fr);
		}

		.crew-list {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}

	/* --- A phone -----------------------------------------------------------
	   The picture runs to the top of the screen with Back, Share and "…" on
	   it; the poster and the name stand on its lower edge, everything else
	   runs the screen's width, and the two things to do are a bar at the
	   foot. The words step out of their column (`display: contents`) so the
	   name can stand beside the poster. */
	@media (max-width: 760px) {
		.hero {
			--picture-h: calc(356px + env(safe-area-inset-top));
			min-height: 0;
			padding-top: calc(192px + env(safe-area-inset-top));
		}

		/* No picture to stand on: the poster starts under the buttons. */
		.hero:not(.pictured) {
			padding-top: calc(72px + env(safe-area-inset-top));
		}

		.veil {
			background: linear-gradient(
				to bottom,
				transparent 26%,
				color-mix(in srgb, var(--bg) 80%, transparent) 70%,
				var(--bg)
			);
		}

		/* The words begin beside the poster here, straight on the picture. */
		:global(:root[data-tone='light']) .veil {
			background: linear-gradient(
				to bottom,
				transparent 20%,
				color-mix(in srgb, var(--bg) 88%, transparent) 54%,
				var(--bg)
			);
		}

		.hero.pictured .hero-text::before {
			content: none;
		}

		.hero-top {
			position: absolute;
			top: calc(10px + env(safe-area-inset-top));
			left: 16px;
			right: 16px;
			z-index: 2;
			display: flex;
			justify-content: space-between;
		}

		.hero-top-end {
			display: flex;
			gap: 6px;
		}

		.hero-top :global(.btn) {
			border-radius: 14px;
		}

		.hero-inner,
		.hero.book .hero-inner {
			grid-template-columns: 104px minmax(0, 1fr);
			gap: 18px 14px;
			padding: 0 20px;
		}

		.poster-slot {
			grid-column: 1;
			grid-row: 1;
			align-self: end;
			width: 104px;
			border-radius: 14px;
		}

		.hero-text,
		.hero.book .hero-text {
			display: contents;
		}

		.hero-text > :global(*) {
			grid-column: 1 / -1;
			min-width: 0;
		}

		.hero-text > .name-block {
			grid-column: 2;
			grid-row: 1;
			align-self: end;
			gap: 6px;
		}

		.hero h1,
		.hero.book h1 {
			font-size: 1.625rem;
			line-height: 1.15;
			letter-spacing: -0.02em;
		}

		.byline,
		.meta {
			font-size: 0.8125rem;
		}

		.score-line {
			font-size: 0.8125rem;
		}

		.score strong {
			font-size: 0.875rem;
			font-weight: 600;
		}

		.meta-flow {
			--gap: 14px;
		}

		/* Your own score, on the line of everyone's: small, so the line keeps
		   its height. */
		.your-rating :global(.rating > .chip) {
			min-height: 28px;
			padding: 0 10px;
			font-size: 0.75rem;
		}

		.overview.clamped {
			-webkit-line-clamp: 3;
			line-clamp: 3;
		}

		.progress-card {
			padding: 14px 16px;
		}

		/* A book: the cover in the middle of the screen, its name under it. */
		.hero.book {
			padding-top: calc(48px + env(safe-area-inset-top));
		}

		.hero.book .hero-inner {
			grid-template-columns: minmax(0, 1fr);
		}

		.hero.book .poster-slot {
			grid-column: 1;
			grid-row: 1;
			justify-self: center;
			width: 150px;
			margin: 0 0 6px;
		}

		.hero.book .hero-text > .name-block {
			grid-column: 1;
			grid-row: 2;
			align-items: center;
			gap: 5px;
			text-align: center;
		}

		.hero.book h1 {
			font-size: 1.5625rem;
		}

		.hero.book .byline {
			font-size: 0.9375rem;
		}

		.hero.book .meta-flow {
			justify-content: center;
		}

		/* Who keeps it starts the second line, which in the middle of the
		   screen has no edge to cut its dot off. */
		.hero.book .meta-flow > :global(.count:not(.count ~ .count))::before {
			content: none;
		}

		.book-light {
			background: radial-gradient(
				80% 50% at 50% 30%,
				color-mix(in oklab, var(--book-glow) 34%, transparent),
				transparent 72%
			);
		}

		.series {
			max-width: none;
			margin: 0;
		}

		.series .section-head {
			margin-bottom: 10px;
		}

		.series .section-head h2 {
			font-size: 1.125rem;
		}

		.series-books {
			gap: 10px;
		}

		.series-book {
			gap: 6px;
			font-size: 0.75rem;
		}

		.series-cover {
			width: 62px;
		}

		.series-book.here .series-cover {
			outline: 2px solid var(--accent);
			outline-offset: -2px;
		}

		.body {
			--section-gap: 28px;
			padding-top: 24px;
		}

		.body :global(.section-head h2) {
			font-size: 1.125rem;
		}

		.face {
			width: 72px;
			height: 72px;
		}

		.pname {
			display: -webkit-box;
			-webkit-line-clamp: 2;
			line-clamp: 2;
			-webkit-box-orient: vertical;
			overflow: hidden;
			font-size: 0.75rem;
		}

		.role {
			font-size: 0.6875rem;
		}

		/* The two things to do, at the foot for as long as the page is open.
		   Under the You menu and the dialogs, over the page. */
		.act-bar {
			position: fixed;
			inset: auto 0 0;
			z-index: 37;
			padding: 14px 20px max(14px, calc(6px + env(safe-area-inset-bottom)));
			border-top: 1px solid var(--line-strong);
			background: color-mix(in srgb, var(--bg) 96%, var(--text));
		}

		.act-bar :global(.btn),
		.act-bar :global(.trigger) {
			min-height: 54px;
			font-size: 1rem;
			font-weight: 600;
		}

		/* A note from the app stands over the bar, never on it. */
		:global(html:has(.act-bar)) {
			--dock-lift: 16px;
		}
	}
</style>
