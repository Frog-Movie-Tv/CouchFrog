<script lang="ts">
	import { NAME } from '#lib/brand';
	import { goto } from '$app/navigation';
	import Score from '#lib/components/Score.svelte';
	import { page } from '$app/state';
	import { ApiError, api, img } from '#lib/api';
	import Empty from '#lib/components/Empty.svelte';
	import AddToShelf from '#lib/components/AddToShelf.svelte';
	import { SHEET_QUERY } from '#lib/onscreen';
	import Icon from '#lib/components/Icon.svelte';
	import DatePicker from '#lib/components/DatePicker.svelte';
	import Poster from '#lib/components/Poster.svelte';
	import Rail from '#lib/components/Rail.svelte';
	import Later from '#lib/components/Later.svelte';
	import Scores from '#lib/components/Scores.svelte';
	import SeasonList from '#lib/components/SeasonList.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import Monogram from '#lib/components/Monogram.svelte';
	import TrackControls from '#lib/components/TrackControls.svelte';
	import ChapterCount from '#lib/components/ChapterCount.svelte';
	import { failure, idParam, type Failure } from '#lib/failure';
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
	import { factRows } from '#lib/title-facts';
	import { providerLink } from '#lib/providers';
	import { settings } from '#lib/settings.svelte';
	import { toasts } from '#lib/toast.svelte';
	import { titleHref, titleKey } from '#lib/titles';
	import { showFrom, type MenuEntry, type MenuSource } from '#lib/menu.svelte';
	import { uniqueBy } from '#lib/unique';
	import { whenWatched } from '#lib/when.svelte';
	import { reachable } from '#lib/people.svelte';
	import { recommendTitle } from '#lib/recommend';
	import { watchShowWith, withLine } from '#lib/together';
	import type {
		Companion,
		LibraryItem,
		SearchItem,
		TitleDetail,
		TitleScore,
		TitleScores
	} from '#lib/types';
	import { isReading, STATUS_ICON, statusLabel } from '#lib/types';
	import type { Adaptations, RelatedItem } from '#lib/types';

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

	$effect(() => {
		const it = detail?.item;
		companions = [];
		if (!it || it.kind !== 'tv' || !it.entry || !reachable.together) return;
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
			detail = res;
			outside = null;
			noteDraft = null;
			noting = false;
			overviewOpen = false;
			allStudios = false;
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
		const source =
			detail?.external?.primary === 'openlibrary'
				? 'openlibrary'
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
		if (item.kind === 'tv' && item.episode_count) bits.push(`${item.episode_count} episodes`);
		if (item.tmdb_status && item.kind === 'tv') bits.push(item.tmdb_status);
		if (item.kind === 'book') {
			if (item.pages) bits.push(`${item.pages} pages`);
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
	const links = $derived(uniqueBy(detail?.links ?? [], (l) => l.site));
	const trailers = $derived(uniqueBy(detail?.trailers ?? [], (t) => t.key));
	const parts = $derived(uniqueBy(detail?.collection?.parts ?? [], titleKey));
	const recommendations = $derived(uniqueBy(detail?.recommendations ?? [], titleKey));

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
	 * The rest of an anime's franchise from AniList, for any title AniList
	 * knows. When there is any, it takes the TMDB collection's place.
	 */
	let related = $state<RelatedItem[]>([]);
	$effect(() => {
		const id = pageId;
		related = [];
		if (!id) return;
		let gone = false;
		void api
			.related(id)
			.then((r) => {
				if (!gone) related = uniqueBy(r.results, titleKey);
			})
			.catch(() => {
				// A nicety: the collection shows instead.
			});
		return () => {
			gone = true;
		};
	});
	const RELATIONS: Record<string, string> = {
		SEQUEL: 'Sequel',
		PREQUEL: 'Prequel',
		PARENT: 'Main story',
		SIDE_STORY: 'Side story',
		SPIN_OFF: 'Spin-off',
		ALTERNATIVE: 'Alternative',
		SUMMARY: 'Recap',
		COMPILATION: 'Compilation'
	};
	const adaptationRails = $derived.by(() => {
		const a = adaptations;
		if (!a) return [];
		const rails: { title: string; items: SearchItem[] }[] = [];
		const based = uniqueBy(a.based_on, titleKey);
		const made = uniqueBy(a.adapted_as, titleKey);
		if (based.length) rails.push({ title: 'Based on', items: based });
		if (made.length) rails.push({ title: 'On screen', items: made });
		return rails;
	});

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
				run: async () => {
					const now = await watchShowWith(t, companions);
					if (now) companions = now;
				}
			});
		}
		if (reachable.recommend) {
			out.push({ label: 'Recommend', icon: 'share', run: () => recommendTitle(t) });
		}
		// A phone has no room for the shelf button beside the rest.
		if (window.matchMedia(SHEET_QUERY).matches) {
			out.push({
				label: 'Add to shelf',
				icon: 'layers',
				// After the menu's own click has finished closing things.
				run: () => void setTimeout(() => shelfPicker?.show(), 0)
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

	/** When it was started and finished, and how often watched again. */
	const history = $derived(detail?.history ?? null);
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
	let seasonsVersion = $state(0);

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
		<header class="hero" class:pictured={!!item.backdrop_path}>
			{#if item.backdrop_path}
				<!-- A phone takes the smaller picture: the large one was 300 kB
				     for a screen 412 across. -->
				<img
					class="backdrop"
					class:under={ambientPlaying}
					src={img(item.backdrop_path, 'w1280')}
					srcset="{img(item.backdrop_path, 'w780')} 780w, {img(item.backdrop_path, 'w1280')} 1280w"
					sizes="100vw"
					alt=""
					fetchpriority="high"
				/>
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
					{#if item.poster_path}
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

					<div class="meta">
						{#each metaLine as bit, i (bit)}
							{#if i > 0}<span class="dot" aria-hidden="true">·</span>{/if}
							<span>{bit}</span>
						{/each}
					</div>

					<Scores {scores} />

					<!-- Status, rating, favourite and shelves at hand; everything else,
					     Remove last, behind the "…". -->
					<div class="actions">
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
						</TrackControls>
						{#if !item.entry}
							<AddToShelf titleId={item.id} name={item.name} />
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

					{#if companions.length}
						<button
							class="with-line hit"
							title="Who you are watching it with"
							onclick={async () => {
								const now = await watchShowWith(item, companions);
								if (now) companions = now;
							}}
						>
							<Icon name="users" size={14} />
							{withLine(companions)}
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
				</div>
			</div>
		</header>

		<div class="page body">
			<Later>
				<div class="layout">
					<div class="main">
						{#if item.overview}
							<section class="block">
								<p class="overview" class:clamped={!overviewOpen}>{item.overview}</p>
								{#if !overviewOpen && item.overview.length > 260}
									<button class="more-text hit" onclick={() => (overviewOpen = true)}>More</button>
								{/if}
							</section>
						{/if}

						<!-- A note is a line until there is one: an empty box on every page
					     said nothing. Saved, it reads as text and a click edits it. -->
						{#if item.entry}
							<section class="block notes">
								{#if noting || noteDraft !== null}
									<div class="section-head"><h2>Your notes</h2></div>
									<!-- svelte-ignore a11y_autofocus -->
									<textarea
										class="input"
										rows="3"
										maxlength="2000"
										autofocus={noting}
										aria-label="Your notes on {item.name}"
										placeholder="What stayed with you, who you watched it with, where you left off."
										value={noteText}
										oninput={(e) => (noteDraft = e.currentTarget.value)}></textarea>
									<div class="note-actions">
										<button
											class="btn ghost"
											onclick={() => {
												noteDraft = null;
												noting = false;
											}}>Cancel</button
										>
										{#if noteText.trim() !== savedNote}
											<button class="btn primary" disabled={savingNote} onclick={saveNote}>
												{noteText.trim() ? 'Save note' : 'Remove note'}
											</button>
										{/if}
									</div>
								{:else if savedNote}
									<div class="section-head"><h2>Your notes</h2></div>
									<button class="note-text" title="Edit your note" onclick={() => (noting = true)}
										>{savedNote}</button
									>
								{:else}
									<button class="btn ghost small add-note" onclick={() => (noting = true)}>
										<Icon name="plus" size={14} />
										Add a note
									</button>
								{/if}
							</section>
						{/if}
					</div>

					<aside class="side">
						<h2 class="details-head">Details</h2>
						{#if others.length}
							<section class="block others">
								<div class="section-head"><h2>On {NAME}</h2></div>
								<ul>
									{#each others as o (o.username)}
										<li>
											<a href="/people/{encodeURIComponent(o.username)}">
												<Avatar src={o.avatar} name={o.display_name ?? o.username} size={36} />
												<span class="who">
													<strong>{o.display_name ?? o.username}</strong>
													<span class="what" data-status={o.status}>
														<Icon name={STATUS_ICON[o.status]} size={12} />
														{statusLabel(o.status)}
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
							</section>
						{/if}

						{#if hasProviders && providers}
							<section class="block">
								<div class="section-head">
									<h2>{isReading(item.kind) ? 'Where to read' : 'Where to watch'}</h2>
									{#if !detail.anilist_only}<span class="faint">{detail.provider_region}</span>{/if}
								</div>
								<div class="providers">
									{#each providerGroups as group (group.label)}
										{@const label = group.label}
										{@const list = group.list}
										{#if list.length}
											<div class="pgroup">
												<span class="eyebrow">{label}</span>
												<div class="logos">
													{#each list as p (p.id)}
														{@const href = p.url ?? providerLink(p.name, item.name)}
														<a
															class="plogo"
															class:mark={!!p.color && !!p.logo_path}
															class:named={!p.logo_path}
															style:--brand={p.color}
															{href}
															target="_blank"
															rel="noreferrer noopener"
															title="Find {item.name} on {p.name}"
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
									{/each}
								</div>
							</section>
						{/if}

						{#if crew.length}
							<section class="block crew">
								<div class="section-head"><h2>Crew</h2></div>
								<div class="crew-list">
									{#each crew as c (c.id)}
										<a href="/person/{c.id}" class="crew-item">
											<strong>{c.name}</strong>
											<span class="faint">{c.jobs.join(', ')}</span>
										</a>
									{/each}
								</div>
							</section>
						{/if}

						{#if studios.length}
							<!-- Their marks in a row, named on hover; four, then how many more. -->
							<section class="block studios">
								<div class="section-head"><h2>Studios</h2></div>
								<div class="studio-row">
									{#each allStudios ? studios : studios.slice(0, 4) as s (s.id)}
										{@const logo = img(s.logo_path, 'w185')}
										<a
											href="/studio/{s.id}"
											class="studio-tile"
											class:named={!logo}
											title={s.country ? `${s.name} · ${s.country}` : s.name}
											aria-label={s.name}
										>
											{#if logo}
												<img src={logo} alt="" loading="lazy" />
											{:else}
												<span>{s.name}</span>
											{/if}
										</a>
									{/each}
									{#if !allStudios && studios.length > 4}
										<button class="studio-tile more-tiles" onclick={() => (allStudios = true)}>
											+{studios.length - 4}
										</button>
									{/if}
								</div>
							</section>
						{/if}

						{#if facts.length || links.length}
							<section class="block facts">
								<div class="section-head"><h2>Information</h2></div>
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
							</section>
						{/if}
					</aside>
				</div>
			</Later>

			<Later room="300px">
				{#if item.kind === 'tv' && detail.seasons.length}
					<section class="block" id="seasons">
						<div class="section-head">
							<h2>Episodes</h2>
							<button class="btn ghost small" disabled={markingAll} onclick={markAllWatched}>
								<Icon name="check" size={14} />
								Mark all watched
							</button>
						</div>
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
				{#if related.length}
					<section class="block">
						<Rail title="Related">
							{#each related as other (titleKey(other))}
								<Poster
									kind={other.kind}
									ref={other}
									name={other.name}
									posterPath={other.poster_path}
									year={other.year}
									note={RELATIONS[other.relation] ?? null}
									status={other.in_library}
								/>
							{/each}
						</Rail>
					</section>
				{:else if parts.length}
					<section class="block">
						<Rail title={detail.collection?.name ?? 'Franchise'}>
							{#each parts as part (titleKey(part))}
								<Poster
									kind={part.kind}
									ref={part}
									name={part.name}
									posterPath={part.poster_path}
									year={part.year}
									status={part.in_library}
								/>
							{/each}
						</Rail>
					</section>
				{/if}

				{#each adaptationRails as rail (rail.title)}
					<section class="block">
						<Rail title={rail.title}>
							{#each rail.items as other (titleKey(other))}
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
				{/each}
			</Later>

			<Later room="300px">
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
{/if}

<style>
	.notes textarea {
		display: block;
		max-width: 76ch;
		resize: vertical;
		line-height: 1.55;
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
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 8px;
		font-size: 0.88rem;
		color: var(--text-dim);
	}

	.dot {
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
		border: 1px solid var(--line);
		border-radius: var(--radius-pill);
		background: color-mix(in srgb, var(--bg-elev) 86%, transparent);
		color: var(--text);
		font-size: 0.88rem;
		font-weight: 600;
	}

	.actions :global(.btn:hover),
	.actions :global(.trigger:hover),
	.actions :global(.rating > .chip:hover) {
		border-color: var(--line-strong);
		background: var(--bg-hover);
	}

	.actions :global(.btn.primary) {
		background: var(--accent);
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

	/* What you came for on the left; where to watch and who made it beside
	   it, at hand without pushing the episodes down. */
	.layout {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 300px;
		gap: 48px;
		align-items: start;
	}

	.main {
		min-width: 0;
	}

	.side .block {
		margin-bottom: 32px;
	}

	.side .section-head h2 {
		font-size: 1rem;
	}

	/* Two to a row, without rules between: a list, not a table. */
	.side .crew-list {
		grid-template-columns: 1fr 1fr;
		gap: 0 14px;
	}

	.side .crew-item {
		padding: 6px 0;
		border-bottom: none;
		min-width: 0;
	}

	/* Under the overview, the side's blocks sit together as one Details
	   section, each a small heading rather than a section of its own. */
	@media (max-width: 1100px) {
		.layout {
			grid-template-columns: minmax(0, 1fr);
			gap: 0;
		}

		.side:has(.block) .details-head {
			display: block;
			margin-bottom: 16px;
			font-size: 1.35rem;
		}

		.side .block {
			margin-bottom: 22px;
		}

		.side .section-head {
			min-height: 0;
			margin-bottom: 8px;
		}

		.side .section-head h2 {
			font-size: 0.78rem;
			font-weight: 600;
			letter-spacing: 0.04em;
			text-transform: uppercase;
			color: var(--text-faint);
		}

		.side .crew-list {
			grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
		}
	}

	.block {
		margin-bottom: 44px;
	}

	.btn.small {
		padding: 7px 13px;
		font-size: 0.8rem;
	}

	.overview {
		max-width: 72ch;
		font-size: 1.05rem;
		line-height: 1.65;
		color: var(--text-dim);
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

	.crew-list {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
		gap: 0 16px;
	}

	.crew-item {
		display: flex;
		flex-direction: column;
		padding: 9px 0;
		border-bottom: 1px solid var(--line);
		font-size: 0.88rem;
	}

	.crew-item:hover strong {
		color: var(--accent);
	}

	.crew-item span {
		font-size: 0.75rem;
	}

	/* Four marks and the count of the rest fit the side's width. */
	.studio-row {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}

	/* Logos are drawn for white paper, often dark on transparent, so they sit
	   on a light tile in every theme, as in Search. */
	.studio-tile {
		display: grid;
		place-items: center;
		width: 54px;
		height: 38px;
		padding: 5px;
		overflow: hidden;
		border-radius: var(--radius-sm);
		background: #f6f4ec;
		border: 1px solid var(--line);
		transition: transform var(--fast) var(--ease);
	}

	.studio-tile:hover {
		transform: translateY(-1px);
	}

	/* Sized to the tile, so a tall logo shrinks instead of spilling out. */
	.studio-tile img {
		width: 100%;
		height: 100%;
		min-height: 0;
		object-fit: contain;
	}

	/* No logo: the name, small, on the page's own surface. */
	.studio-tile.named,
	.studio-tile.more-tiles {
		width: auto;
		max-width: 100%;
		min-width: 38px;
		padding: 0 10px;
		background: var(--bg-elev-2);
		color: var(--text);
		font: inherit;
		font-size: 0.78rem;
		font-weight: 600;
		cursor: pointer;
	}

	.studio-tile.named span {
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

	.details-head {
		display: none;
	}

	.facts dl {
		margin: 0;
	}

	/* A label and what it says, side by side: the label keeps its words
	   whole, the value wraps. */
	.fact {
		display: grid;
		grid-template-columns: 130px 1fr;
		gap: 12px;
		padding: 6px 0;
		font-size: 0.88rem;
	}

	.fact dt {
		color: var(--text-faint);
		overflow-wrap: normal;
	}

	.fact dd {
		margin: 0;
		min-width: 0;
	}

	.elsewhere {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.facts dl + .elsewhere {
		margin-top: 14px;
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
		align-items: center;
		gap: 5px;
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

		.actions :global(.btn:has(.label)) {
			width: 42px;
			padding: 0;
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
		}

		.actions :global(.track > .select) {
			flex: 1;
			min-width: 0;
		}

		.actions :global(.track .add) {
			display: none;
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
</style>
