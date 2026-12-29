<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { sameTitle, titleHref, titleKey } from '#lib/titles';
	import { untrack } from 'svelte';
	import { address, keepInAddress } from '#lib/address';
	import { partOrder, settle } from '#lib/search-merge';
	import Icon from '#lib/components/Icon.svelte';
	import { api, frogId, img, SEARCH_PAUSE, MORE_PAUSE, isAbort } from '#lib/api';
	import { titleMenu } from '#lib/menus';
	import { showFrom } from '#lib/menu.svelte';
	import { addAs, addFrom } from '#lib/add';
	import Empty from '#lib/components/Empty.svelte';
	import FilterMenu from '#lib/components/FilterMenu.svelte';
	import Select from '#lib/components/Select.svelte';
	import Grid from '#lib/components/Grid.svelte';
	import LoadMore from '#lib/components/LoadMore.svelte';
	import Poster from '#lib/components/Poster.svelte';
	import Rail from '#lib/components/Rail.svelte';
	import Later from '#lib/components/Later.svelte';
	import RailSkeleton from '#lib/components/RailSkeleton.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import Monogram from '#lib/components/Monogram.svelte';
	import StandIn from '#lib/components/StandIn.svelte';
	import TitleRow from '#lib/components/TitleRow.svelte';
	import { jobWord } from '#lib/format';
	import { session } from '#lib/session.svelte';
	import { settings } from '#lib/settings.svelte';
	import { toasts } from '#lib/toast.svelte';
	import { uniqueBy } from '#lib/unique';
	import { rememberSearch, rememberTitle } from '#lib/recent';
	import type {
		CharacterResult,
		MoreResults,
		PersonResult,
		SearchFilters,
		SearchItem,
		Status,
		StudioResult
	} from '#lib/types';
	import {
		isLightNovel,
		isReading,
		kindLabel,
		STATUS_ICON,
		STATUSES,
		statusLabel
	} from '#lib/types';

	type Tab =
		| 'all'
		| 'movies'
		| 'shows'
		| 'anime'
		| 'manga'
		| 'books'
		| 'comics'
		| 'people'
		| 'characters'
		| 'studios';
	const TABS: { id: Tab; label: string }[] = [
		{ id: 'all', label: 'All' },
		{ id: 'movies', label: 'Films' },
		{ id: 'shows', label: 'Shows' },
		{ id: 'anime', label: 'Anime' },
		{ id: 'manga', label: 'Manga' },
		{ id: 'books', label: 'Books' },
		{ id: 'comics', label: 'Comics' },
		{ id: 'people', label: 'People' },
		{ id: 'characters', label: 'Characters' },
		{ id: 'studios', label: 'Studios' }
	];
	const NONE: MoreResults = { people: [], studios: [], characters: [], manga: [], anime: [] };
	/** Where titles most often come from, by the name a person would look for. */
	const REGIONS = new Intl.DisplayNames(['en'], { type: 'region' });
	const COUNTRIES = [
		'AR',
		'AU',
		'BE',
		'BR',
		'CA',
		'CN',
		'CO',
		'DE',
		'DK',
		'ES',
		'FI',
		'FR',
		'GB',
		'HK',
		'ID',
		'IE',
		'IN',
		'IT',
		'JP',
		'KR',
		'MX',
		'NG',
		'NL',
		'NO',
		'NZ',
		'PH',
		'PL',
		'RU',
		'SE',
		'TH',
		'TR',
		'TW',
		'UA',
		'US',
		'ZA'
	]
		.map((code) => ({ code, label: REGIONS.of(code) ?? code }))
		.sort((a, b) => a.label.localeCompare(b.label));
	/** AniList's formats, each on the tab it can be found on. */
	const FORMATS: { value: string; label: string; tab: 'anime' | 'manga' }[] = [
		{ value: 'TV', label: 'TV series', tab: 'anime' },
		{ value: 'TV_SHORT', label: 'TV short', tab: 'anime' },
		{ value: 'MOVIE', label: 'Film', tab: 'anime' },
		{ value: 'OVA', label: 'OVA', tab: 'anime' },
		{ value: 'ONA', label: 'ONA', tab: 'anime' },
		{ value: 'SPECIAL', label: 'Special', tab: 'anime' },
		{ value: 'MANGA', label: 'Manga', tab: 'manga' },
		{ value: 'ONE_SHOT', label: 'One-shot', tab: 'manga' }
	];
	/** A title's format; TMDB's titles are a film or a series. */
	const formatOf = (item: SearchItem) =>
		item.format ?? (item.kind === 'movie' ? 'MOVIE' : item.kind === 'tv' ? 'TV' : 'MANGA');
	const SORTS = [
		{ value: 'best', label: 'Best match' },
		{ value: 'popular', label: 'Popular' },
		{ value: 'rating', label: 'Top rated' },
		{ value: 'newest', label: 'Newest' },
		{ value: 'oldest', label: 'Oldest' }
	];
	const SCORES = [
		{ value: '0', label: 'Any' },
		{ value: '50', label: '5+' },
		{ value: '60', label: '6+' },
		{ value: '70', label: '7+' },
		{ value: '80', label: '8+' },
		{ value: '90', label: '9+' }
	];

	// The query, the tab and the filters live in the address, so Back from a
	// title lands on the same results and a search can be shared as a link.
	const start = address().searchParams;
	const year = (v: string | null) => (v && /^\d{4}$/.test(v) ? Number(v) : null);
	const parts = (v: string | null) => (v ? v.split(',').filter(Boolean) : []);
	let term = $state(start.get('q') ?? '');
	let tab = $state<Tab>(TABS.find((t) => t.id === start.get('type'))?.id ?? 'all');
	/** "In my library", each status in the words of the tab: a reader's on Manga and Books. */
	const WHERE = $derived<{ id: Status | 'none'; label: string }[]>([
		{ id: 'none', label: 'Not in my library' },
		...STATUSES.map((s) => ({
			id: s,
			label: statusLabel(s, tab === 'manga' ? 'manga' : tab === 'books' ? 'book' : null)
		}))
	]);
	let genres = $state<string[]>(parts(start.get('genres')));
	let fromYear = $state<number | null>(year(start.get('from')));
	let toYear = $state<number | null>(year(start.get('to')));
	let minScore = $state(start.get('score') ?? '0');
	let statuses = $state<(Status | 'none')[]>(parts(start.get('status')) as (Status | 'none')[]);
	let sort = $state(start.get('sort') ?? 'best');
	let country = $state(
		COUNTRIES.some((c) => c.code === start.get('country')) ? start.get('country')! : ''
	);
	let format = $state(
		FORMATS.some((f) => f.value === start.get('format')) ? start.get('format')! : ''
	);
	let panelOpen = $state(false);
	let allGenres = $state<string[]>([]);

	let results = $state<SearchItem[]>([]);
	let nextPage = $state<number | null>(null);
	let personFirst = $state(false);
	let more = $state<MoreResults>(NONE);
	let moreReady = $state(false);
	/** Manga, asked apart from `more`: AniList answers in about 0.4 s, and
	 *  in `more` its manga waited a second or more for people and studios.
	 *  `more` still fills it when the manga's own request fails. */
	let mangaFound = $state<SearchItem[]>([]);
	let mangaFor = $state<string | null>(null);
	/** English books, asked apart: Open Library is slower than TMDB. The books
	 *  the server keeps come at once; Open Library's are placed when they do. */
	let books = $state<SearchItem[]>([]);
	let booksReady = $state(false);
	/** Open Library is taking its time; asked again shortly. */
	let booksPending = $state(false);
	/** When to ask again while a source is still looking. The first two are
	 *  soon: the server holds each question a moment and hears the answer the
	 *  source is already giving, so waiting here only adds to it. */
	const BOOKS_AGAIN = [150, 300, 1200, 2500, 5000, 8000];
	/** How many cards of a list ask for their picture at once: a phone's first two rows. */
	const FIRST = 6;
	/** The cards after those, eight at a time: on a first load each eight is drawn in its turn. */
	function eights(items: SearchItem[]): SearchItem[][] {
		const groups: SearchItem[][] = [];
		for (let at = FIRST; at < items.length; at += 8) groups.push(items.slice(at, at + 8));
		return groups;
	}
	/** What shows before anything is typed: this week, or the best of all time. */
	let list = $state<'trending' | 'top'>(start.get('list') === 'top' ? 'top' : 'trending');
	let trending = $state<SearchItem[]>([]);
	let trendingNext = $state<number | null>(null);
	let trendingLoading = $state(false);
	let loading = $state(false);
	let loadingMore = $state(false);
	let searched = $state(false);
	/** The words each source's answer on screen is for. */
	let resultsFor = $state<string | null>(null);
	let moreFor = $state<string | null>(null);
	let booksFor = $state<string | null>(null);
	/** Comics and graphic novels, Hardcover's, asked apart like books. */
	let comics = $state<SearchItem[]>([]);
	let comicsFor = $state<string | null>(null);
	let comicsPending = $state(false);
	/** The words the books answer when they are not the words typed: a
	 *  name misspelt, put right on the server. */
	let booksSpelled = $state<string | null>(null);
	/** The name searched for instead, when nothing answered the words typed. */
	let titlesSpelled = $state<string | null>(null);
	let mangaSpelled = $state<string | null>(null);
	let adding = $state<string | null>(null);
	let input: HTMLInputElement | undefined = $state();

	// --- A phone's page -----------------------------------------------------
	// Under the tab bar's breakpoint the field is docked at the foot of the
	// screen and films and shows are rows. Nearly all of it is CSS; the
	// script only needs to know for what CSS cannot swap: rows for a grid,
	// and a few words.
	const PHONE = '(max-width: 760px)';
	let phone = $state(window.matchMedia(PHONE).matches);
	$effect(() => {
		const query = window.matchMedia(PHONE);
		const changed = () => (phone = query.matches);
		changed();
		query.addEventListener('change', changed);
		return () => query.removeEventListener('change', changed);
	});

	/** How much of the screen's foot the on-screen keyboard covers. A fixed
	 *  element stands on the layout viewport, which a keyboard does not
	 *  shrink, so the docked field would sit under the keys: the visual
	 *  viewport says where the screen really ends (as `dropFrom` reads it). */
	let keys = $state(0);
	/** How tall the docked field and its filters stand on a phone (0 elsewhere):
	 *  a filter's panel opens above them, never over the chips it came from. */
	let dockTall = $state(0);
	$effect(() => {
		const root = document.documentElement;
		root.style.setProperty('--dock-tall', `${dockTall}px`);
		return () => root.style.removeProperty('--dock-tall');
	});
	$effect(() => {
		const view = window.visualViewport;
		if (!phone || !view) {
			keys = 0;
			return;
		}
		const measure = () => {
			// Pinched in, the visual viewport is small for another reason.
			const covered = view.scale > 1.01 ? 0 : window.innerHeight - view.height - view.offsetTop;
			// A browser's own bars come and go by a few pixels; a keyboard never does.
			keys = covered > 60 ? Math.round(covered) : 0;
		};
		measure();
		view.addEventListener('resize', measure);
		view.addEventListener('scroll', measure);
		return () => {
			view.removeEventListener('resize', measure);
			view.removeEventListener('scroll', measure);
		};
	});

	/** The kinds' row scrolls sideways on a phone: the chosen one is brought
	 *  into it, or See all would open a tab whose chip is off the screen. */
	let kinds: HTMLDivElement | undefined = $state();
	$effect(() => {
		void tab;
		if (!phone || !kinds) return;
		const chosen = kinds.querySelector<HTMLElement>('.tab.on');
		if (!chosen) return;
		// The row alone moves, at once: the page stays where it is.
		kinds.scrollLeft = chosen.offsetLeft - (kinds.clientWidth - chosen.offsetWidth) / 2;
	});

	const filterCount = $derived(
		(genres.length ? 1 : 0) +
			(fromYear || toYear ? 1 : 0) +
			(minScore !== '0' ? 1 : 0) +
			(statuses.length ? 1 : 0) +
			(sort !== 'best' ? 1 : 0) +
			(country ? 1 : 0)
	);
	/** Format narrows only what is already found, so it searches nothing by itself. */
	const formatTab = $derived(FORMATS.find((f) => f.value === format)?.tab ?? null);

	$effect(() => {
		input?.focus();
		void api
			.searchGenres()
			.then((r) => (allGenres = r.genres))
			.catch(() => {
				// Without the list, genres are simply not offered.
			});
		if (untrack(() => filterCount || format)) panelOpen = true;
	});

	function currentFilters(): SearchFilters {
		return {
			genres: genres.length ? genres : undefined,
			from_year: fromYear,
			to_year: toYear,
			min_score: minScore === '0' ? null : Number(minScore),
			statuses: statuses.length ? statuses : undefined,
			sort: sort === 'best' ? null : (sort as SearchFilters['sort']),
			country: country || null
		};
	}

	// Titles as you type; TMDB answers quickly, and each key cancels the one
	// before it.
	$effect(() => {
		const q = term.trim();
		const filtered = filterCount > 0;
		// Read here, so a change to any of them searches again.
		void [genres.length, fromYear, toYear, minScore, statuses.length, sort, country];
		if (!q && !filtered) {
			token++;
			askingTitles?.abort();
			results = [];
			nextPage = null;
			personFirst = false;
			searched = false;
			loading = false;
			resultsFor = null;
			remember();
			return;
		}
		// Results follow each key: a moment's grace only so a burst of keys
		// asks once. Late answers are dropped by `run`'s token.
		const timer = setTimeout(() => {
			remember();
			void run(q);
		}, SEARCH_PAUSE);
		return () => clearTimeout(timer);
	});

	// People, studios, characters and manga once typing pauses: they reach
	// AniList, which answers one call at a time, so a call per key would
	// queue up and arrive long after the words they were for. Each answer is
	// shown only for the words it was for (`moreNow` below): the last words'
	// people never stand under the new ones while they are asked.
	let moreToken = 0;
	let askingMore: AbortController | null = null;
	$effect(() => {
		const q = term.trim();
		const mine = ++moreToken;
		askingMore?.abort();
		if (!q) {
			more = NONE;
			moreReady = true;
			mangaFound = [];
			mangaFor = null;
			return;
		}
		const timer = setTimeout(() => {
			const ask = new AbortController();
			askingMore = ask;
			// The same moment as the rest, so the server asks AniList once
			// for both; the manga are shown the moment AniList has answered.
			// AniList busy: the server says `pending` and finishes behind, so
			// the manga are asked again rather than read as none.
			const askManga = (tries: number) =>
				api
					.searchManga(q, ask.signal)
					.then((res) => {
						if (mine !== moreToken) return;
						if (res.pending && !res.manga?.length && tries < BOOKS_AGAIN.length) {
							setTimeout(() => {
								if (mine === moreToken) void askManga(tries + 1);
							}, BOOKS_AGAIN[tries]);
							return;
						}
						mangaFound = uniqueBy(res.manga ?? [], titleKey);
						mangaSpelled = res.spelled ?? null;
						mangaFor = q;
					})
					.catch(() => {
						// `more` carries the manga too, and fills them in below.
					});
			void askManga(0);
			const askMore = (tries: number): void => {
				api
					.searchMore(q, ask.signal)
					.then((res) => {
						if (mine !== moreToken) return;
						more = {
							...res,
							people: uniqueBy(res.people, (p) => p.id),
							studios: uniqueBy(res.studios, (s) => s.id),
							manga: uniqueBy(res.manga ?? [], titleKey),
							anime: uniqueBy(res.anime ?? [], titleKey)
						};
						moreReady = true;
						moreFor = q;
						if (mangaFor !== q && !res.pending) {
							mangaFound = more.manga;
							mangaFor = q;
						}
						// AniList was slow: what is here shows, and it is asked again
						// for the characters and anime it still owes.
						more.pending = !!res.pending && tries < BOOKS_AGAIN.length;
						if (more.pending) {
							setTimeout(() => {
								if (mine === moreToken) askMore(tries + 1);
							}, BOOKS_AGAIN[tries]);
						}
					})
					.catch((e) => {
						if (mine !== moreToken || isAbort(e)) return;
						// Asked again: what the first answer brought stands.
						if (tries) more = { ...more, pending: false };
						else more = NONE;
						moreReady = true;
						moreFor = q;
						if (mangaFor !== q) {
							mangaFound = [];
							mangaFor = q;
						}
					});
			};
			askMore(0);
		}, MORE_PAUSE);
		return () => clearTimeout(timer);
	});

	// Books in two steps. The ones the server keeps are asked for with every
	// key, like films and shows: that reaches no provider and answers at
	// once. Open Library is asked once typing pauses, like the rest found by
	// name, and what it adds is placed when it comes.
	let booksToken = 0;
	let askingBooks: AbortController | null = null;
	let askingKept: AbortController | null = null;
	$effect(() => {
		const q = term.trim();
		const mine = ++booksToken;
		askingBooks?.abort();
		askingKept?.abort();
		if (!q) {
			books = [];
			booksReady = true;
			return;
		}
		booksReady = false;
		booksPending = false;
		let again: ReturnType<typeof setTimeout> | undefined;
		const show = (found: SearchItem[], spelled?: string) => {
			books = uniqueBy(found, titleKey);
			booksSpelled = spelled ?? null;
			booksFor = q;
		};
		const done = () => {
			booksPending = false;
			booksReady = true;
		};
		const ask = (tries: number) => {
			const asking = new AbortController();
			askingBooks = asking;
			api
				.searchBooks(q, asking.signal)
				.then((res) => {
					if (mine !== booksToken) return;
					if (res.pending && tries < BOOKS_AGAIN.length) {
						booksPending = true;
						// Never an empty list over the kept books already shown.
						if (res.books.length) show(res.books, res.spelled);
						again = setTimeout(() => ask(tries + 1), BOOKS_AGAIN[tries]);
						return;
					}
					show(res.books, res.spelled);
					done();
				})
				.catch((e) => {
					if (mine !== booksToken || isAbort(e)) return;
					// What is on screen for these words stays.
					if (booksFor !== q) show([]);
					done();
				});
		};
		const timer = setTimeout(() => ask(0), MORE_PAUSE);
		const quick = setTimeout(() => {
			const asking = new AbortController();
			askingKept = asking;
			api
				.searchBooks(q, asking.signal, true)
				.then((res) => {
					// The whole answer may have come first: it stands.
					if (mine !== booksToken || booksReady) return;
					if (res.books.length || !res.pending) show(res.books, res.spelled);
					if (!res.pending) {
						clearTimeout(timer);
						done();
					}
				})
				.catch(() => {
					// The whole answer is asked for anyway.
				});
		}, SEARCH_PAUSE);
		return () => {
			clearTimeout(quick);
			clearTimeout(timer);
			clearTimeout(again);
		};
	});

	// Comics are asked once typing pauses. Hardcover is given a moment on the
	// server; while it is still looking the answer says `pending` and the page
	// asks again, as it does for books.
	let comicsToken = 0;
	let askingComics: AbortController | null = null;
	$effect(() => {
		const q = term.trim();
		const mine = ++comicsToken;
		askingComics?.abort();
		comicsPending = false;
		if (!q) {
			comics = [];
			comicsFor = null;
			return;
		}
		let again: ReturnType<typeof setTimeout> | undefined;
		const ask = (tries: number) => {
			const asking = new AbortController();
			askingComics = asking;
			api
				.searchComics(q, asking.signal)
				.then((res) => {
					if (mine !== comicsToken) return;
					const more = !!res.pending && tries < BOOKS_AGAIN.length;
					if (res.comics.length || !more) {
						comics = uniqueBy(res.comics, titleKey);
						comicsFor = q;
					}
					comicsPending = more;
					if (more) again = setTimeout(() => ask(tries + 1), BOOKS_AGAIN[tries]);
				})
				.catch((e) => {
					if (mine !== comicsToken || isAbort(e)) return;
					// Comics are an extra: without them the page is whole.
					if (comicsFor !== q) comics = [];
					comicsFor = q;
					comicsPending = false;
				});
		};
		const timer = setTimeout(() => ask(0), MORE_PAUSE);
		return () => {
			clearTimeout(timer);
			clearTimeout(again);
		};
	});

	// The list before anything is typed, again whenever it is switched. The
	// list on screen stays until the other one replaces it, so switching never
	// passes through an empty page.
	$effect(() => {
		const which = list;
		const kind = listKind;
		untrack(() => void loadTrending(which, 1, kind));
	});

	let trendingToken = 0;
	/** The other list is on its way; the one on screen is dimmed meanwhile. */
	let switching = $state(false);

	async function loadTrending(
		which: 'trending' | 'top',
		pageNo: number,
		kind?: 'anime' | 'manga' | 'books' | 'comics'
	) {
		const mine = ++trendingToken;
		trendingLoading = true;
		switching = pageNo === 1 && trending.length > 0;
		try {
			const r = await api.trending(which, pageNo, kind);
			if (mine !== trendingToken) return;
			const kept = pageNo === 1 ? [] : trending;
			const seen = new Set(kept.map(titleKey));
			trending = [...kept, ...r.results.filter((t) => !seen.has(titleKey(t)))];
			trendingNext = r.next_page ?? null;
		} catch {
			// A nicety: a missing key or no network just means the empty state
			// stays plain.
		} finally {
			if (mine === trendingToken) trendingLoading = switching = false;
		}
	}

	function chooseList(which: 'trending' | 'top') {
		list = which;
		remember();
	}

	function remember() {
		const url = untrack(() => new URL(address().href));
		const set = (key: string, value: string | number | null | undefined) => {
			if (value) url.searchParams.set(key, String(value));
			else url.searchParams.delete(key);
		};
		untrack(() => {
			set('q', term.trim());
			set('type', tab === 'all' ? null : tab);
			set('genres', genres.join(','));
			set('from', fromYear);
			set('to', toYear);
			set('score', minScore === '0' ? null : minScore);
			set('status', statuses.join(','));
			set('sort', sort === 'best' ? null : sort);
			set('country', country);
			set('format', format);
			set('list', list === 'top' ? 'top' : null);
		});
		if (url.search !== untrack(() => address().search)) {
			keepInAddress(url);
		}
	}

	/** A tab that needs a name, pressed before one is typed: the box asks for it. */
	// A link to a tab found by name, with no name yet (an empty Bookshelf's
	// "Find a book"), asks for one the way pressing that tab does.
	const linkedTab = start.get('q') ? null : TABS.find((t) => t.id === start.get('type'));
	const linkedByName =
		linkedTab && !['all', 'movies', 'shows', 'anime'].includes(linkedTab.id) ? linkedTab : null;
	let askingFor = $state<string | null>(linkedByName?.label.toLowerCase() ?? null);
	let waitingTab = $state<Tab | null>(linkedByName?.id ?? null);

	function choose(t: Tab) {
		if (!q && byName(t) && !LISTED.includes(t)) {
			askingFor = TABS.find((x) => x.id === t)?.label.toLowerCase() ?? null;
			waitingTab = t;
			input?.focus();
			return;
		}
		tab = t;
		remember();
		window.scrollTo({ top: 0 });
	}

	function toggleGenre(g: string) {
		genres = genres.includes(g) ? genres.filter((x) => x !== g) : [...genres, g];
	}

	function toggleStatus(s: Status | 'none') {
		statuses = statuses.includes(s) ? statuses.filter((x) => x !== s) : [...statuses, s];
	}

	function clearFilters() {
		genres = [];
		fromYear = null;
		toYear = null;
		minScore = '0';
		statuses = [];
		sort = 'best';
		country = '';
		format = '';
		remember();
	}

	/** A year applies as soon as all four digits are in; clearing it clears it. */
	/** A year's quick choices: this year and the last four decades, then older. */
	const thisYear = new Date().getFullYear();
	const YEAR_SPANS = [
		{ label: 'This year', from: thisYear, to: thisYear },
		...[0, 1, 2, 3].map((back) => {
			const from = Math.floor(thisYear / 10) * 10 - back * 10;
			return { label: `${from}s`, from, to: from + 9 };
		}),
		{ label: 'Older', from: null, to: Math.floor(thisYear / 10) * 10 - 31 }
	];

	function yearInput(value: string, was: number | null): number | null {
		const v = value.trim();
		if (!v) return null;
		const n = Number(v);
		if (/^\d{4}$/.test(v) && n > 1800 && n < 2200) return n;
		return was;
	}

	let token = 0;
	let askingTitles: AbortController | null = null;

	/** Titles for what is typed; the rest arrives on its own (see above). */
	async function run(q: string) {
		const mine = ++token;
		askingTitles?.abort();
		const ask = new AbortController();
		askingTitles = ask;
		loading = true;
		try {
			const res = await api.search(q, 1, currentFilters(), ask.signal);
			if (mine !== token) return;
			results = res.results;
			nextPage = res.next_page;
			titlesSpelled = res.spelled ?? null;
			personFirst = !!res.person_first;
		} catch (e) {
			if (mine !== token || isAbort(e)) return;
			toasts.error(e);
		}
		if (mine === token) {
			searched = true;
			loading = false;
			// Also after a failure: the other sources' answers still show.
			resultsFor = q;
		}
	}

	async function loadMore() {
		if (!nextPage) return;
		const mine = token;
		loadingMore = true;
		try {
			const res = await api.search(titlesSpelled ?? term.trim(), nextPage, currentFilters());
			if (mine !== token) return;
			const seen = new Set(results.map(titleKey));
			results = [...results, ...res.results.filter((r) => !seen.has(titleKey(r)))];
			nextPage = res.next_page;
		} catch (e) {
			toasts.error(e);
		} finally {
			loadingMore = false;
		}
	}

	/**
	 * The + asks for a status (or uses the one Settings names), the play
	 * button means Watching. Either way the result shows where it went.
	 */
	async function add(item: SearchItem, from: HTMLElement, e: MouseEvent, status?: Status) {
		const key = titleKey(item);
		adding = key;
		try {
			const done = status
				? await addAs(item, status, () => refresh(item))
				: await addFrom(item, from, e, () => refresh(item));
			if (!done) return;
			const mark = (list: SearchItem[]) =>
				list.map((r) => (sameTitle(r, item) ? { ...r, id: done.id, in_library: done.status } : r));
			results = mark(results);
			trending = mark(trending);
			more = { ...more, manga: mark(more.manga), anime: mark(more.anime ?? []) };
			mangaFound = mark(mangaFound);
			books = mark(books);
			comics = mark(comics);
		} finally {
			adding = null;
		}
	}

	/** After the menu changed a result: where that title stands now, in every list. */
	async function refresh(item: SearchItem) {
		try {
			const { item: now } = await api.title(await frogId(item));
			const mark = (list: SearchItem[]) =>
				list.map((r) =>
					sameTitle(r, item) ? { ...r, id: now.id, in_library: now.entry?.status ?? null } : r
				);
			results = mark(results);
			trending = mark(trending);
			more = { ...more, manga: mark(more.manga), anime: mark(more.anime ?? []) };
			mangaFound = mark(mangaFound);
			books = mark(books);
			comics = mark(comics);
		} catch {
			// The result keeps its old word for it; the title's page has the truth.
		}
	}

	/**
	 * A result opened from here: its words become a recent search, and a
	 * title a recent title, for the palette to offer next time.
	 */
	function opened(event: MouseEvent) {
		const link = (event.target as HTMLElement | null)?.closest('a');
		if (!link || !q) return;
		const account = session.status?.username;
		rememberSearch(account, q);
		const href = link.getAttribute('href');
		if (link.classList.contains('poster') && href?.startsWith('/t')) {
			rememberTitle(account, { href, name: link.title });
		}
	}

	const menuOf = (item: SearchItem) =>
		titleMenu({ ...item, status: item.in_library }, { onchanged: () => refresh(item) });

	/** A book's place in its series. The server sends it with a search's
	 *  books (`SearchItem.series` in `tmdb/models.rs`); `lib/types.ts` does
	 *  not name the field yet. */
	type InSeries = SearchItem & { series?: { name: string; place?: number | null }[] };
	function seriesPlace(item: SearchItem): number | null {
		const place = (item as InSeries).series?.find((s) => typeof s.place === 'number')?.place;
		return typeof place === 'number' && place > 0 ? place : null;
	}
	/** The quiet line under a phone's book: its place in a series when that
	 *  is known, and otherwise the card's own author and year. */
	const bookPlace = (item: SearchItem) => {
		const place = phone && item.kind === 'book' ? seriesPlace(item) : null;
		return place ? `Book ${place}` : null;
	};

	const q = $derived(term.trim());
	/* Each source's answer, only while it is for the words typed now: a
	   changed search shows Searching, never the last one's titles. */
	const titlesNow = $derived(resultsFor === q ? results : []);
	const moreNow = $derived(!q || moreFor === q ? more : NONE);
	const moreReadyNow = $derived(moreReady && (!q || moreFor === q));
	const booksNow = $derived(!q || booksFor === q ? books : []);
	const comicsNow = $derived(q && comicsFor === q ? comics : []);
	/** Whether the source a tab lists has answered these words. */
	const answered = (t: Tab) =>
		t === 'movies' || t === 'shows'
			? resultsFor === q && !loading
			: t === 'anime'
				? resultsFor === q && moreFor === q && !more.pending
				: t === 'books'
					? booksFor === q || !q
					: t === 'comics'
						? comicsFor === q || !q
						: t === 'manga'
							? mangaFor === q || !q
							: !q || (moreFor === q && !(t === 'characters' && more.pending));
	// Two providers' answers can turn out to be one title of Frog's. Anime
	// is AniList's answer by any of its names first, then what TMDB marked
	// as anime, each once; films and shows are the rest.
	/** The filters each tab can honour; the rest are not offered there. People,
	 *  characters and studios have none, books no score or country. */
	type FilterId = 'genre' | 'year' | 'rated' | 'country' | 'format' | 'library' | 'sort';
	const TITLES: FilterId[] = ['genre', 'year', 'rated', 'country', 'library', 'sort'];
	const FILTERS_FOR: Record<Tab, FilterId[]> = {
		all: TITLES,
		movies: TITLES,
		shows: TITLES,
		anime: ['year', 'rated', 'country', 'format', 'library'],
		manga: ['year', 'rated', 'country', 'format', 'library'],
		books: ['year', 'library'],
		comics: [],
		people: [],
		characters: [],
		studios: []
	};
	const offered = $derived(new Set(FILTERS_FOR[tab]));
	/** A computer has room for the sort beside the field; a phone keeps it with the filters. */
	const sortBeside = $derived(!phone && offered.has('sort'));
	/** How many of the filters this tab offers are set. */
	const shownCount = $derived(
		(offered.has('genre') && genres.length ? 1 : 0) +
			(offered.has('year') && (fromYear || toYear) ? 1 : 0) +
			(offered.has('rated') && minScore !== '0' ? 1 : 0) +
			(offered.has('country') && country ? 1 : 0) +
			(offered.has('format') && formatTab === tab ? 1 : 0) +
			(offered.has('library') && statuses.length ? 1 : 0) +
			(offered.has('sort') && !sortBeside && sort !== 'best' ? 1 : 0)
	);
	/** What AniList and Open Library found is narrowed here, by the filters
	 *  their own tab offers: their answers come without filters. */
	const fits = (item: SearchItem, on: 'anime' | 'manga' | 'books') => {
		const has = new Set(FILTERS_FOR[on]);
		const min = Number(minScore);
		return (
			(!has.has('year') ||
				((!fromYear || (item.year ?? 0) >= fromYear) &&
					(!toYear || (!!item.year && item.year <= toYear)))) &&
			(!has.has('rated') || !min || (item.vote ?? 0) * 10 >= min) &&
			(!has.has('country') || !country || (item.countries ?? []).includes(country)) &&
			(!has.has('format') || formatTab !== on || formatOf(item) === format) &&
			(!has.has('library') ||
				!statuses.length ||
				(item.in_library ? statuses.includes(item.in_library) : statuses.includes('none')))
		);
	};
	const anime = $derived(
		uniqueBy([...(moreNow.anime ?? []), ...titlesNow.filter((r) => r.anime)], titleKey).filter(
			(i) => fits(i, 'anime')
		)
	);
	const manga = $derived((!q || mangaFor === q ? mangaFound : []).filter((i) => fits(i, 'manga')));
	const booksShown = $derived(booksNow.filter((i) => fits(i, 'books')));
	const animeKeys = $derived(new Set(anime.map(titleKey)));
	const notAnime = $derived(
		uniqueBy(titlesNow, titleKey).filter((r) => !animeKeys.has(titleKey(r)))
	);
	const films = $derived(notAnime.filter((r) => r.kind === 'movie'));
	const shows = $derived(notAnime.filter((r) => r.kind === 'tv'));
	/** The quiet line of a phone's row: "Film · 2012", "Anime · 2023". The
	 *  year follows Settings, as it does under a card. */
	const rowLine = (item: SearchItem) =>
		[
			item.anime || animeKeys.has(titleKey(item)) ? 'Anime' : kindLabel(item),
			settings.current.showYear ? item.year : null
		]
			.filter(Boolean)
			.join(' · ');
	const counts = $derived<Record<Tab, number>>({
		all: 0,
		movies: films.length,
		shows: shows.length,
		anime: anime.length,
		manga: manga.length,
		books: booksShown.length,
		comics: comicsNow.length,
		people: moreNow.people.length,
		characters: moreNow.characters.length,
		studios: moreNow.studios.length
	});
	const asking = $derived(!!q || filterCount > 0);

	// --- All: what is watched, and what is read, each in its part ----------
	// The server marks every title on one scale (`rank`), and the sources
	// answer apart. Films, shows and anime are one list, best first: drawn
	// the moment TMDB answers, with AniList's anime placed by `settle`,
	// which keeps the first rows still and ranks the rest. Books and manga
	// each stand in a row of their own, drawn as books, and `partOrder`
	// puts the part that holds the named title first.
	/** How long after typing pauses a late answer may still rearrange what
	 *  is under the first rows. After it, someone may be scrolling. */
	const TOP_SETTLES = 2500;
	/** The cards that never move once shown: two rows on a wide screen. */
	const TOP_STILL = 12;
	/** Cards the list opens with; Show more brings the rest. */
	const TOP_FIRST = 30;
	/** And with a row of books or manga standing under it: the grid is long
	 *  and a row is short, so two rows on a wide screen and then the row. */
	const TOP_BRIEF = 12;
	/** How many covers a phone's row shows at once: past it, See all. */
	const ROW_SHOWS = 3;
	let calm = $state(false);
	let topOpen = $state(false);
	$effect(() => {
		void q;
		calm = false;
		topOpen = false;
		if (!q) return;
		const timer = setTimeout(() => (calm = true), MORE_PAUSE + TOP_SETTLES);
		return () => clearTimeout(timer);
	});
	/** Every film, show and anime found for these words, by any source
	 *  that has answered. */
	const everyTitle = $derived.by(() => {
		const out: SearchItem[] = [];
		if (resultsFor === q) {
			// Films and shows only: a manga or book Frog already keeps comes
			// back here too, and its own source lists it below.
			for (const r of uniqueBy(results, titleKey)) {
				if (r.kind !== 'movie' && r.kind !== 'tv') continue;
				if (!r.anime || fits(r, 'anime')) out.push(r);
			}
		}
		if (q && moreFor === q) {
			out.push(...(more.anime ?? []).filter((i) => fits(i, 'anime')));
		}
		return out;
	});
	/** Books and manga found for these words, for their rows in All. */
	const allBooks = $derived(q && booksFor === q ? booksShown : []);
	const allManga = $derived(q && mangaFor === q ? manga : []);
	const allIn = $derived(
		resultsFor === q && (!q || (moreFor === q && !more.pending && (booksFor === q || booksPending)))
	);
	let top = $state<SearchItem[]>([]);
	let topFor = $state<string | null>(null);
	$effect(() => {
		const found = everyTitle;
		const words = q;
		// A sort other than Best match is the order to keep, as it came.
		const byRank = sort === 'best';
		if (resultsFor !== words) return;
		untrack(() => {
			const placed = found.map((item) => ({
				key: titleKey(item),
				rank: byRank ? (item.rank ?? 0) : 0
			}));
			const byKey: Record<string, SearchItem> = {};
			for (const item of found) byKey[titleKey(item)] ??= item;
			const before = topFor === words ? top.map(titleKey) : [];
			top = settle(before, placed, calm ? Infinity : TOP_STILL).map((key) => byKey[key]);
			topFor = words;
		});
	});
	let topBrief = $state(false);
	const topOpens = $derived(topBrief ? TOP_BRIEF : TOP_FIRST);
	const topShown = $derived(topFor !== q ? [] : topOpen ? top : top.slice(0, topOpens));

	type PartId = 'watch' | 'books' | 'manga' | 'comics';
	const inPart = (id: PartId) =>
		id === 'watch'
			? topFor === q
				? top
				: []
			: id === 'books'
				? allBooks
				: id === 'comics'
					? comicsNow
					: allManga;
	let standing = $state<PartId[]>([]);
	let standingFor = $state<string | null>(null);
	$effect(() => {
		const words = q;
		const still = calm;
		// A sort other than Best match ranks nothing, so the usual order stands.
		const byRank = sort === 'best';
		const best = (items: SearchItem[]) =>
			items.length ? (byRank ? Math.max(...items.map((i) => i.rank ?? 0)) : 0) : null;
		const found = (['watch', 'books', 'manga', 'comics'] as PartId[]).map((id) => ({
			id,
			best: best(inPart(id))
		}));
		untrack(() => {
			const fresh = standingFor !== words;
			const next = partOrder(fresh ? [] : standing, found, still) as PartId[];
			// How much of the grid opens is settled with the order, and stands
			// with it: cards do not leave under someone who is scrolling.
			if (fresh || !still) {
				const at = next.indexOf('watch');
				topBrief = at !== -1 && at < next.length - 1;
			}
			standing = next;
			standingFor = words;
		});
	});
	/** The parts to draw now: never one whose answers have just gone. */
	const partsNow = $derived(
		(standingFor === q ? standing : []).filter((id) => inPart(id).length > 0)
	);

	/** Manga, books, people, characters and studios are found by name;
	 *  filters alone only find films, shows and anime. */
	const byName = (t: Tab) => !['all', 'movies', 'shows', 'anime'].includes(t);
	/** Found by name, but with a list of their own before anything is typed. */
	const LISTED: Tab[] = ['manga', 'books', 'comics'];
	/** Tabs that only mean something once a name is typed, so only shown then. */
	const NAMED_ONLY: Tab[] = ['people', 'characters', 'studios'];
	const tabsShown = $derived(TABS.filter((t) => q || !NAMED_ONLY.includes(t.id)));
	/** Which list the page opens with: anime's, manga's, books' or comics' on their tab. */
	const listKind = $derived(
		tab === 'anime' || tab === 'manga' || tab === 'books' || tab === 'comics' ? tab : undefined
	);
	$effect(() => {
		if (!q && byName(tab) && !LISTED.includes(tab)) untrack(() => choose('all'));
	});
	// The tab pressed before a name was typed opens once it has something.
	$effect(() => {
		const waiting = waitingTab;
		if (!q || !waiting || !ready(waiting)) return;
		untrack(() => {
			waitingTab = null;
			askingFor = null;
			if (counts[waiting]) choose(waiting);
		});
	});
	/** A tab found by name opens once it has something to show. */
	const ready = (t: Tab) =>
		t === 'books'
			? booksReady
			: t === 'comics'
				? comicsFor === q
				: t === 'manga'
					? mangaFor === q
					: moreReadyNow;
	const locked = (t: Tab) => byName(t) && (!q || !ready(t) || counts[t] === 0) && tab !== t;
	/** Trending, narrowed to films, shows or anime when that tab is open. */
	const trendingShown = $derived(
		uniqueBy(trending, titleKey).filter((t) =>
			tab === 'movies'
				? t.kind === 'movie' && !t.anime
				: tab === 'shows'
					? t.kind === 'tv' && !t.anime
					: tab === 'anime'
						? !!t.anime
						: tab === 'manga'
							? t.kind === 'manga'
							: tab === 'books'
								? t.kind === 'book'
								: tab === 'comics'
									? t.kind === 'comic'
									: !isReading(t.kind)
		)
	);
	/** Trending's first ten, ranked in a row of their own above the rest.
	 *  Books have only the week's list, so they always rank. */
	const RANKED = 10;
	const ranked = $derived(
		(list === 'trending' || tab === 'books' || tab === 'comics') && trendingShown.length > RANKED
			? trendingShown.slice(0, RANKED)
			: []
	);
	/** Where a search that found nothing on this tab did find something:
	 *  from Films or Shows that is Anime first, which is where a title
	 *  watched like a show most often turns out to be; from Books, Manga or
	 *  Comics another of those ("berserk" in Books is the manga, not its 13
	 *  characters); and a title before a person, character or studio. */
	const READ_TABS: Tab[] = ['manga', 'books', 'comics'];
	const NOT_TITLES: Tab[] = ['people', 'characters', 'studios'];
	const elsewhere = $derived.by(() => {
		const found = TABS.filter((t) => t.id !== 'all' && t.id !== tab && counts[t.id] > 0);
		const watched = (tab === 'movies' || tab === 'shows') && found.find((t) => t.id === 'anime');
		if (watched) return watched;
		const most = (among: typeof found) => among.sort((a, b) => counts[b.id] - counts[a.id])[0];
		const read = READ_TABS.includes(tab) && most(found.filter((t) => READ_TABS.includes(t.id)));
		return read || most(found.filter((t) => !NOT_TITLES.includes(t.id))) || most(found);
	});
	const NOUN: Record<Tab, string> = {
		all: 'results',
		movies: 'films',
		shows: 'shows',
		anime: 'anime',
		manga: 'manga',
		books: 'books',
		comics: 'comics',
		people: 'people',
		characters: 'characters',
		studios: 'studios'
	};

	/** What each filter menu says it is set to. */
	const genreValue = $derived(
		genres.length === 0
			? null
			: genres.length === 1
				? genres[0]
				: `${genres[0]} +${genres.length - 1}`
	);
	const yearValue = $derived(
		fromYear && toYear
			? fromYear === toYear
				? String(fromYear)
				: `${fromYear}–${toYear}`
			: fromYear
				? `${fromYear} on`
				: toYear
					? `to ${toYear}`
					: null
	);
	const scoreValue = $derived(
		minScore === '0' ? null : (SCORES.find((s) => s.value === minScore)?.label ?? null)
	);
	const statusValue = $derived(
		statuses.length === 0
			? null
			: statuses.length === 1
				? (WHERE.find((w) => w.id === statuses[0])?.label ?? null)
				: `${statuses.length} chosen`
	);
	const countryValue = $derived(COUNTRIES.find((c) => c.code === country)?.label ?? null);
	const formatValue = $derived(FORMATS.find((f) => f.value === format)?.label ?? null);
	const sortValue = $derived(
		sort === 'best' ? null : (SORTS.find((s) => s.value === sort)?.label ?? null)
	);
	const nothing = $derived(
		searched &&
			!loading &&
			moreReadyNow &&
			!moreNow.pending &&
			booksReady &&
			TABS.every((t) => t.id === 'all' || counts[t.id] === 0)
	);
	/** What a person does, in a word. */
	const job = (p: PersonResult) => jobWord(p.department);

	function characterHref(c: CharacterResult): string {
		const t = c.title;
		return titleHref(t) ?? `/search?q=${encodeURIComponent(t.name ?? c.name)}`;
	}

	function characterImage(c: CharacterResult): string | null {
		if (!c.image) return null;
		return c.image.source === 'anilist'
			? `/img/anilist/${c.image.path}`
			: img(c.image.path, 'w185');
	}
</script>

<svelte:head>
	<title>{pageTitle('Search')}</title>
</svelte:head>

{#snippet titleCard(item: SearchItem, first = false)}
	{@const key = titleKey(item)}
	{@const place = bookPlace(item)}
	<div class="result">
		<Poster
			labelled
			{first}
			book={isReading(item.kind)}
			kindBadge={!isReading(item.kind)}
			menu={menuOf(item)}
			kind={item.kind}
			ref={item}
			name={item.name}
			posterPath={item.poster_path}
			fallbackPath={item.backdrop_path}
			year={place ? null : item.year}
			note={place ??
				(item.kind === 'book' || isLightNovel(item) ? (item.authors?.[0] ?? null) : null)}
			status={item.in_library}
		/>

		{#if !item.in_library}
			<div class="quick">
				<button
					class="q hit"
					disabled={adding === key}
					title="Add to your library"
					aria-label="Add {item.name} to your library"
					onclick={(e) => add(item, e.currentTarget, e)}
				>
					<Icon name="plus" size={15} />
				</button>
				<button
					class="q secondary"
					disabled={adding === key}
					title={isReading(item.kind) ? "I'm reading it" : "I'm watching it"}
					aria-label="{isReading(item.kind) ? "I'm reading" : "I'm watching"} {item.name}"
					onclick={(e) => add(item, e.currentTarget, e, 'watching')}
				>
					<Icon name={STATUS_ICON.watching} size={15} />
				</button>
			</div>
		{/if}
	</div>
{/snippet}

{#snippet instead(name: string | null)}
	{#if q && name}<p class="faint spelled">Showing results for “{name}”</p>{/if}
{/snippet}

<!-- A film, show or anime on a phone. `result` and `poster` as on a card:
     `opened` knows a title's link by them, and so do the page's tests. -->
{#snippet titleRow(item: SearchItem, first = false)}
	<div class="result">
		<TitleRow
			class="poster"
			{first}
			kind={item.kind}
			ref={item}
			name={item.name}
			posterPath={item.poster_path}
			fallbackPath={item.backdrop_path}
			line={rowLine(item)}
			menu={menuOf(item)}
			status={item.in_library}
			busy={adding === titleKey(item)}
			onadd={(e) => add(item, e.currentTarget, e)}
			onkept={(e) => showFrom(e.currentTarget, menuOf(item), e)}
		/>
	</div>
{/snippet}

<!-- A phone's list of them. `paced` draws the rows after the first in
     their turn on a first load, as All's grid does. -->
{#snippet titleRows(items: SearchItem[], paced = false)}
	<div class="rows">
		{#each items.slice(0, FIRST) as item (titleKey(item))}{@render titleRow(item, true)}{/each}
		{#if paced}
			{#each eights(items) as group, at (at)}
				<Later>
					{#each group as item (titleKey(item))}{@render titleRow(item)}{/each}
				</Later>
			{/each}
		{:else}
			{#each items.slice(FIRST) as item (titleKey(item))}{@render titleRow(item)}{/each}
		{/if}
	</div>
{/snippet}

{#snippet personCard(p: PersonResult)}
	{@const src = img(p.profile_path, 'w185')}
	<a class="face-card" href="/person/{p.id}">
		<span class="face">
			{#if src}
				<img {src} alt="" loading="lazy" />
			{:else}
				<Monogram name={p.name} backdrop={img(p.stand_in, 'w185')} badge={job(p)} />
			{/if}
		</span>
		<strong>{p.name}</strong>
		<span class="faint sub">{job(p)}{p.known_for[0] ? ` · ${p.known_for[0]}` : ''}</span>
	</a>
{/snippet}

{#snippet characterCard(c: CharacterResult)}
	{@const src = characterImage(c)}
	<a class="face-card" href={characterHref(c)}>
		<span class="face">
			{#if src}<img {src} alt="" loading="lazy" />{:else}<span>{c.name.slice(0, 1)}</span>{/if}
		</span>
		<strong>{c.name}</strong>
		<span class="faint sub">Character{c.title.name ? ` in ${c.title.name}` : ''}</span>
		{#if c.actor}<span class="faint sub">Played by {c.actor.name}</span>{/if}
	</a>
{/snippet}

{#snippet studioCard(s: StudioResult)}
	{@const src = img(s.logo_path, 'w185')}
	<a class="studio" href="/studio/{s.id}">
		<span class="logo" class:blank={!src && !s.stand_in} class:borrowed={!src && !!s.stand_in}>
			{#if src}
				<img {src} alt="" loading="lazy" />
			{:else if s.stand_in}
				<StandIn src={img(s.stand_in, 'w185') ?? ''} badge="Studio" />
			{:else}
				<Icon name="film" size={22} />
			{/if}
		</span>
		<strong>{s.name}</strong>
		<span class="faint sub">Studio{s.country ? ` · ${s.country}` : ''}</span>
	</a>
{/snippet}

{#snippet seeAll(id: Tab)}
	<button class="link hit" onclick={() => choose(id)}>
		{phone ? `See all ${counts[id]}` : 'See all'}
	</button>
{/snippet}

{#snippet section(id: Tab, title: string)}
	{#snippet more12()}{@render seeAll(id)}{/snippet}
	{#if counts[id]}
		<Rail {title} action={counts[id] > 12 ? more12 : undefined}>
			{#if id === 'people'}
				{#each moreNow.people.slice(0, 12) as p (p.id)}{@render personCard(p)}{/each}
			{:else if id === 'characters'}
				{#each moreNow.characters.slice(0, 12) as c, i (i)}{@render characterCard(c)}{/each}
			{:else if id === 'studios'}
				{#each moreNow.studios.slice(0, 12) as s (s.id)}{@render studioCard(s)}{/each}
			{/if}
		</Rail>
	{:else if id === 'people' && !moreReadyNow}
		<RailSkeleton />
	{/if}
{/snippet}

{#snippet shelf(id: 'books' | 'manga' | 'comics')}
	{@const items = id === 'books' ? allBooks : id === 'comics' ? comicsNow : allManga}
	{#snippet more12()}{@render seeAll(id)}{/snippet}
	<!-- A phone's row scrolls sideways, so See all is how it becomes a page. -->
	<Rail
		title={id === 'books' ? 'Books' : id === 'comics' ? 'Comics' : 'Manga'}
		action={items.length > (phone ? ROW_SHOWS : 12) ? more12 : undefined}
	>
		{#each items.slice(0, 12) as item, i (titleKey(item))}{@render titleCard(
				item,
				i < FIRST
			)}{/each}
	</Rail>
{/snippet}

{#snippet showMore()}
	<LoadMore more={!!nextPage} loading={loadingMore} onmore={loadMore} />
{/snippet}

<div class="page">
	<h1 class="title">Search</h1>

	<!-- On a phone these two are docked at the foot of the screen, over the tab
	     bar and over the keyboard when it is up; on a computer the dock is no
	     box at all (`display: contents`). -->
	<div
		class="search-dock"
		class:afloat={keys > 0}
		style:--keys="{keys}px"
		bind:clientHeight={dockTall}
	>
		<div class="searchbar">
			<div class="box">
				<Icon name="search" size={19} />
				<input
					bind:this={input}
					bind:value={term}
					class="field-input"
					placeholder={askingFor
						? `Type a name to find ${askingFor}`
						: 'Films, shows, books and more'}
					maxlength="200"
					autocomplete="off"
					autocapitalize="off"
					spellcheck="false"
					aria-label="Search"
					enterkeyhint="search"
					onkeydown={(e) => {
						// The results are already there as you type; Enter puts the
						// phone keyboard away so they can be seen.
						if (e.key === 'Enter') e.currentTarget.blur();
					}}
				/>
				{#if term}
					<button class="clear hit" aria-label="Clear search" onclick={() => (term = '')}>
						<Icon name="x" size={17} />
					</button>
				{/if}
			</div>
			{#if offered.size}
				<button
					class="filter-toggle hit"
					class:on={panelOpen || shownCount > 0}
					aria-expanded={panelOpen}
					aria-controls="search-filters"
					onclick={() => (panelOpen = !panelOpen)}
				>
					<Icon name="filter" size={16} />
					<span class="word">Filters</span>
					{#if shownCount}<span class="badge">{shownCount}</span>{/if}
				</button>
			{/if}
			{#if sortBeside}
				<Select label="Sort by" value={sort} options={SORTS} onchange={(v) => (sort = v)} />
			{/if}
		</div>

		{#if panelOpen && offered.size}
			<div class="filterbar" id="search-filters" aria-label="Filters">
				{#if offered.has('genre')}
					<FilterMenu label="Genre" value={genreValue}>
						<!-- Five rows in sight and the rest a scroll away: every genre
						     at once was a wall of chips. -->
						<div class="list genres">
							{#each allGenres as g (g)}
								<button
									class="opt"
									role="menuitemcheckbox"
									aria-checked={genres.includes(g)}
									onclick={() => toggleGenre(g)}
								>
									<span class="tick square" class:on={genres.includes(g)}
										>{#if genres.includes(g)}<Icon name="check" size={13} />{/if}</span
									>
									{g}
								</button>
							{/each}
						</div>
					</FilterMenu>
				{/if}

				{#if offered.has('year')}
					<FilterMenu label="Year" value={yearValue}>
						<div class="years">
							<label class="field">
								<span>From</span>
								<input
									class="input"
									inputmode="numeric"
									placeholder="Any"
									value={fromYear ?? ''}
									oninput={(e) => (fromYear = yearInput(e.currentTarget.value, fromYear))}
								/>
							</label>
							<label class="field">
								<span>To</span>
								<input
									class="input"
									inputmode="numeric"
									placeholder="Any"
									value={toYear ?? ''}
									oninput={(e) => (toYear = yearInput(e.currentTarget.value, toYear))}
								/>
							</label>
						</div>
						<div class="spans" role="group" aria-label="Quick choices">
							{#each YEAR_SPANS as span (span.label)}
								{@const on = fromYear === span.from && toYear === span.to}
								<button
									class="chip small"
									class:on
									aria-pressed={on}
									onclick={() => {
										fromYear = on ? null : span.from;
										toYear = on ? null : span.to;
									}}>{span.label}</button
								>
							{/each}
						</div>
					</FilterMenu>
				{/if}

				{#if offered.has('rated')}
					<FilterMenu label="Rated" value={scoreValue}>
						<div class="list" role="radiogroup" aria-label="Rated at least">
							{#each SCORES as o (o.value)}
								<button
									class="opt"
									role="radio"
									aria-checked={minScore === o.value}
									onclick={() => (minScore = o.value)}
								>
									<span class="tick"
										>{#if minScore === o.value}<Icon name="check" size={15} />{/if}</span
									>
									{o.value === '0'
										? 'Any score'
										: tab === 'anime' || tab === 'manga'
											? `${o.label} and up`
											: `${o.label} on TMDB`}
								</button>
							{/each}
						</div>
					</FilterMenu>
				{/if}

				{#if offered.has('country')}
					<FilterMenu label="Country" value={countryValue}>
						<div class="list countries" role="radiogroup" aria-label="Made in">
							{#each [{ code: '', label: 'Anywhere' }, ...COUNTRIES] as c (c.code)}
								<button
									class="opt"
									role="radio"
									aria-checked={country === c.code}
									onclick={() => (country = c.code)}
								>
									<span class="tick"
										>{#if country === c.code}<Icon name="check" size={15} />{/if}</span
									>
									{c.label}
								</button>
							{/each}
						</div>
					</FilterMenu>
				{/if}

				{#if offered.has('format')}
					<FilterMenu label="Format" value={formatValue}>
						<div class="list" role="radiogroup" aria-label="Format">
							{#each [{ value: '', label: 'Any format', tab }, ...FORMATS.filter((f) => f.tab === tab)] as f (f.value)}
								<button
									class="opt"
									role="radio"
									aria-checked={format === f.value}
									onclick={() => {
										format = f.value;
										remember();
									}}
								>
									<span class="tick"
										>{#if format === f.value}<Icon name="check" size={15} />{/if}</span
									>
									{f.label}
								</button>
							{/each}
						</div>
					</FilterMenu>
				{/if}

				{#if offered.has('library')}
					<FilterMenu label="In my library" value={statusValue}>
						<div class="list">
							{#each WHERE as w (w.id)}
								<button
									class="opt"
									role="menuitemcheckbox"
									aria-checked={statuses.includes(w.id)}
									onclick={() => toggleStatus(w.id)}
								>
									<span class="tick square" class:on={statuses.includes(w.id)}
										>{#if statuses.includes(w.id)}<Icon name="check" size={13} />{/if}</span
									>
									{w.label}
								</button>
							{/each}
						</div>
					</FilterMenu>
				{/if}

				{#if offered.has('sort') && !sortBeside}
					<FilterMenu label="Sort" value={sortValue}>
						<div class="list" role="radiogroup" aria-label="Sort by">
							{#each SORTS as o (o.value)}
								<button
									class="opt"
									role="radio"
									aria-checked={sort === o.value}
									onclick={() => (sort = o.value)}
								>
									<span class="tick"
										>{#if sort === o.value}<Icon name="check" size={15} />{/if}</span
									>
									{o.label}
								</button>
							{/each}
						</div>
					</FilterMenu>
				{/if}

				{#if filterCount || format}
					<button class="link clear-all" onclick={clearFilters}>Clear filters</button>
				{/if}
			</div>
		{/if}
	</div>

	<div class="tabbar segmented" role="tablist" aria-label="What to search" bind:this={kinds}>
		{#each tabsShown as t (t.id)}
			<button
				class="tab hit"
				role="tab"
				aria-selected={tab === t.id}
				class:on={tab === t.id}
				disabled={!!q && locked(t.id)}
				onclick={() => choose(t.id)}
			>
				{t.label}
				{#if t.id !== 'all' && searched && (q || !byName(t.id)) && (counts[t.id] || answered(t.id))}
					<span class="count">{counts[t.id]}</span>
				{/if}
			</button>
		{/each}
	</div>

	<div class="body">
		<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
		<div class="results" onclick={opened}>
			{#if session.status && !session.status.tmdb_configured}
				<p class="notice">
					Search is unavailable until metadata is connected.
					<a href="/about">More</a>
				</p>
			{/if}

			{#if !asking || !searched}
				<!-- What was on screen stays until the first answer replaces it, so a
		     search starting moves nothing. -->
				<div class:dim={asking || switching}>
					{#if trendingShown.length}
						{#if tab !== 'books' && tab !== 'comics'}
							<div class="section-head lists">
								<div class="segmented" role="tablist" aria-label="What to show">
									<button
										role="tab"
										class:on={list === 'trending'}
										aria-selected={list === 'trending'}
										onclick={() => chooseList('trending')}>Trending this week</button
									>
									<button
										role="tab"
										class:on={list === 'top'}
										aria-selected={list === 'top'}
										onclick={() => chooseList('top')}>Top rated</button
									>
								</div>
							</div>
						{/if}
						{#if ranked.length}
							<!-- The week's ten, each over its place in big outlined figures. -->
							<Rail
								title={tab === 'comics' ? 'Most read comics' : 'Top 10 this week'}
								width="236px"
							>
								{#each ranked as item, i (titleKey(item))}
									<div class="ranked">
										<span class="poster-room" aria-hidden="true"
											><span class="rank" class:two={i >= 9}>{i + 1}</span></span
										>
										<div class="ranked-card">{@render titleCard(item, i < 6)}</div>
									</div>
								{/each}
							</Rail>
						{/if}
						<Grid>
							{#each trendingShown.slice(ranked.length) as item (titleKey(item))}{@render titleCard(
									item
								)}{/each}
						</Grid>
						<LoadMore
							more={!!trendingNext}
							loading={trendingLoading}
							onmore={() => trendingNext && loadTrending(list, trendingNext, listKind)}
						/>
					{:else if asking || trendingLoading}
						<Spinner label={asking ? 'Searching' : 'Loading'} />
					{:else}
						<Empty art="search" title="Find something" hint="Start typing." />
					{/if}
				</div>
			{:else if nothing}
				<Empty
					art="search"
					title="Nothing found"
					hint={filterCount
						? 'Try fewer filters, or a shorter name.'
						: 'Try a shorter name, or the original language.'}
				/>
			{:else if tab === 'all'}
				{@render instead(titlesSpelled)}
				{#if personFirst}{@render section('people', 'People')}{/if}
				{#each partsNow as part (part)}
					{#if part !== 'watch'}
						{@render shelf(part)}
					{:else}
						<section class="top" aria-labelledby="watch-part">
							<div class="section-head">
								<h2 id="watch-part">Films and shows</h2>
								<!-- A phone's heading says how many there are, as the rows of
								     books do; the button under the list stays for its end. -->
								{#if phone && !topOpen && top.length > topOpens}
									<button class="link hit" onclick={() => (topOpen = true)}>
										See all {top.length}
									</button>
								{/if}
							</div>
							{#if phone}
								{@render titleRows(topShown, true)}
							{:else}
								<Grid>
									{#each topShown.slice(0, FIRST) as item (titleKey(item))}
										{@render titleCard(item, true)}
									{/each}
									{#each eights(topShown) as group, at (at)}
										<Later>
											{#each group as item (titleKey(item))}{@render titleCard(item)}{/each}
										</Later>
									{/each}
								</Grid>
							{/if}
							{#if !topOpen && top.length > topOpens}
								<div class="more-row">
									<button class="btn" onclick={() => (topOpen = true)}>
										Show all {top.length} titles
									</button>
								</div>
							{:else}
								{@render showMore()}
							{/if}
						</section>
					{/if}
				{/each}
				{#if !partsNow.length && (loading || !allIn)}
					<Spinner label="Searching" />
				{/if}
				{#if booksPending && !counts.books}<p class="faint still">Books still loading…</p>{/if}
				{#if !personFirst && q}{@render section('people', 'People')}{/if}
				{@render section('characters', 'Characters')}
				{@render section('studios', 'Studios')}
			{:else if !counts[tab] && !answered(tab) && !(tab === 'books' && booksPending)}
				<Spinner label="Searching" />
			{:else if !counts[tab]}
				{#if tab === 'books' && booksPending}
					<p class="faint still">Books still loading…</p>
				{:else if tab === 'books' ? booksReady : tab === 'comics' ? comicsFor === q : tab === 'manga' ? mangaFor === q : moreReadyNow || tab === 'movies' || tab === 'shows'}
					{#if elsewhere}
						<Empty
							art="search"
							title="No {NOUN[tab]} found"
							hint="{counts[elsewhere.id]} in {elsewhere.label}."
						>
							<button class="btn primary" onclick={() => choose(elsewhere.id)}>
								Show {elsewhere.label}
							</button>
						</Empty>
					{:else}
						<Empty art="search" title="Nothing found" hint="Try All, or another name." />
					{/if}
				{/if}
			{:else if tab === 'anime'}
				{@render instead(titlesSpelled)}
				{#if phone}
					{@render titleRows(anime)}
				{:else}
					<Grid>
						{#each anime as item, i (titleKey(item))}{@render titleCard(item, i < FIRST)}{/each}
					</Grid>
				{/if}
				{@render showMore()}
			{:else if tab === 'movies' || tab === 'shows'}
				{@render instead(titlesSpelled)}
				{#if phone}
					{@render titleRows(tab === 'movies' ? films : shows)}
				{:else}
					<Grid>
						{#each tab === 'movies' ? films : shows as item, i (titleKey(item))}
							{@render titleCard(item, i < FIRST)}
						{/each}
					</Grid>
				{/if}
				{@render showMore()}
			{:else if tab === 'manga'}
				{@render instead(mangaSpelled)}
				<Grid>
					{#each manga as item, i (titleKey(item))}{@render titleCard(item, i < FIRST)}{/each}
				</Grid>
			{:else if tab === 'books'}
				{@render instead(booksSpelled)}
				<Grid>
					{#each booksShown as item, i (titleKey(item))}{@render titleCard(item, i < FIRST)}{/each}
				</Grid>
				{#if booksPending}<p class="faint still">Books still loading…</p>{/if}
			{:else if tab === 'comics'}
				<Grid>
					{#each comicsNow as item, i (titleKey(item))}{@render titleCard(item, i < FIRST)}{/each}
				</Grid>
				{#if comicsPending}<p class="faint still">Comics still loading…</p>{/if}
			{:else}
				<div class="cards">
					{#if tab === 'people'}
						{#each moreNow.people as p (p.id)}{@render personCard(p)}{/each}
					{:else if tab === 'characters'}
						{#each moreNow.characters as c, i (i)}{@render characterCard(c)}{/each}
					{:else if tab === 'studios'}
						{#each moreNow.studios as s (s.id)}{@render studioCard(s)}{/each}
					{/if}
				</div>
			{/if}
		</div>
	</div>
</div>

<style>
	/* Tall enough that the scrollbar never comes and goes with the results. */
	.page {
		min-height: 100dvh;
	}

	.title {
		font-size: 2.5rem;
		font-weight: 700;
		margin-bottom: 14px;
	}

	/* The kinds as chips: no track, the chosen one filled as `.chip.on` is. */
	.tabbar {
		width: auto;
		max-width: none;
		flex-wrap: wrap;
		gap: 8px;
		margin-bottom: 24px;
		padding: 0;
		border: 0;
		border-radius: 0;
		background: none;
		box-shadow: none;
	}

	.tabbar .tab {
		min-height: 36px;
		padding: 0 14px;
		border: 1px solid color-mix(in srgb, var(--accent) 25%, var(--line-strong));
		border-radius: var(--radius-btn);
	}

	.tabbar .tab.on {
		border-color: transparent;
		background: color-mix(in srgb, var(--accent), #000 var(--accent-deepen, 0%));
		box-shadow: none;
		color: var(--accent-ink);
	}

	.tabbar .tab.on .count {
		color: inherit;
		opacity: 0.8;
	}

	/* All's one list of titles, with the rows of people and studios under it. */
	.top {
		margin-bottom: 28px;
	}

	.more-row {
		display: flex;
		justify-content: center;
		margin-top: 20px;
	}

	.tab .count {
		font-size: 0.76rem;
		font-weight: 600;
		color: var(--text-faint);
		font-variant-numeric: tabular-nums;
	}

	.filterbar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
		margin: -4px 0 18px;
	}

	.clear-all {
		margin-left: 4px;
	}

	.years {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 8px;
		width: 248px;
		max-width: 100%;
	}

	.spans {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		width: 248px;
		max-width: 100%;
		margin-top: 10px;
	}

	.list {
		display: grid;
		gap: 2px;
		min-width: 200px;
	}

	.genres {
		max-height: calc(5.5 * 36px);
		overflow-y: auto;
		overscroll-behavior: contain;
	}

	.countries {
		max-height: min(360px, 60vh);
		overflow-y: auto;
	}

	.opt {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 34px;
		padding: 6px 9px;
		border: 0;
		border-radius: var(--pop-row-radius);
		background: none;
		color: var(--text);
		font-size: 0.875rem;
		text-align: left;
		cursor: pointer;
	}

	.opt:hover {
		background: var(--bg-hover);
	}

	.tick {
		display: grid;
		place-items: center;
		flex: none;
		width: 18px;
		height: 18px;
		color: var(--accent);
	}

	.tick.square {
		border: 1.5px solid var(--line-strong);
		border-radius: 5px;
	}

	.tick.square.on {
		border-color: var(--accent);
		background: var(--accent);
		color: var(--accent-ink);
	}

	.results {
		min-width: 0;
	}

	.dim {
		opacity: 0.55;
		transition: opacity var(--fast) var(--ease);
	}

	.filter-toggle {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		flex: none;
		height: 44px;
		padding: 0 16px;
		border: 1px solid var(--line-strong);
		border-radius: var(--radius-btn);
		background: var(--bg-elev);
		color: var(--text);
		font: inherit;
		font-size: 0.875rem;
		font-weight: 600;
		cursor: pointer;
	}

	.filter-toggle.on {
		color: var(--text);
		border-color: var(--accent);
	}

	.badge {
		display: grid;
		place-items: center;
		min-width: 18px;
		height: 18px;
		padding: 0 5px;
		border-radius: 9px;
		background: var(--accent);
		color: var(--accent-ink);
		font-size: 0.72rem;
	}

	.field {
		display: grid;
		gap: 6px;
		min-width: 0;
	}

	/* On a computer the dock is no box: the field and the filters lie in the
	   page as its own children. */
	.search-dock {
		display: contents;
	}

	/* The field, then Filters and the sort at the row's end. */
	.searchbar {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-bottom: 16px;
	}

	.box {
		flex: 1;
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
		max-width: 840px;
		margin-right: auto;
		padding: 0 8px 0 18px;
		background: var(--bg-elev);
		border: 1px solid var(--line-strong);
		border-radius: 14px;
		transition: border-color var(--fast) var(--ease);
	}

	.box:focus-within {
		border-color: var(--accent);
	}

	.field-input {
		flex: 1;
		min-width: 0;
		padding: 14px 0;
		background: none;
		border: none;
		outline: none;
		font-size: 1rem;
	}

	.clear {
		display: grid;
		place-items: center;
		background: none;
		border: none;
		color: var(--text-faint);
		cursor: pointer;
		padding: 4px;
	}

	.clear:hover {
		color: var(--text);
	}

	.notice {
		padding: 12px 15px;
		margin-bottom: 22px;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--warn) 12%, var(--bg-elev));
		border: 1px solid color-mix(in srgb, var(--warn) 40%, transparent);
		font-size: 0.86rem;
	}

	.link {
		background: none;
		border: none;
		padding: 0;
		color: var(--accent);
		font: inherit;
		font-size: 0.86rem;
		font-weight: 600;
		cursor: pointer;
	}

	.result {
		position: relative;
	}

	/* A place in the week's ten: the figure stands behind the card's left
	   edge, outlined so the poster in front stays the thing you read. Every
	   poster starts at the top, and the figure stands on the foot of a box
	   the poster's shape (`.poster-room`), so a name on two lines or a
	   status under a card moves nothing. */
	.ranked {
		position: relative;
		display: flex;
		align-items: flex-start;
		padding-left: 72px;
	}

	.poster-room {
		position: absolute;
		top: 0;
		left: 72px;
		right: 0;
		aspect-ratio: 2 / 3;
		z-index: 0;
		pointer-events: none;
	}

	.rank {
		position: absolute;
		left: -72px;
		bottom: 0;
		font-size: 9rem;
		font-weight: 900;
		line-height: 0.8;
		letter-spacing: -0.06em;
		color: transparent;
		-webkit-text-stroke: 3px color-mix(in srgb, var(--text) 55%, transparent);
		user-select: none;
		pointer-events: none;
	}

	/* Ten is two figures in the room of one: narrower, set into the gap
	   before it, and drawn a little brighter, so both read. */
	.rank.two {
		left: -106px;
		font-size: 7.6rem;
		letter-spacing: -0.13em;
		-webkit-text-stroke-color: color-mix(in srgb, var(--text) 75%, transparent);
	}

	.ranked-card {
		position: relative;
		z-index: 1;
		flex: 1;
		min-width: 0;
	}

	/* Top left: a title not in the library has no status label there, and
	   the corner opposite says film or show. Shown on hover or focus, so a
	   page of posters reads as posters; a touch screen holds the card for the
	   same actions in its menu. */
	.quick {
		position: absolute;
		top: 7px;
		left: 7px;
		display: flex;
		gap: 5px;
		opacity: 0;
		transition: opacity var(--fast) var(--ease);
	}

	@media (hover: none) {
		.quick {
			display: none;
		}
	}

	.result:hover .quick,
	.result:focus-within .quick {
		opacity: 1;
	}

	.q {
		width: 28px;
		height: 28px;
		display: grid;
		place-items: center;
		border-radius: 50%;
		border: 1px solid rgba(255, 255, 255, 0.18);
		background: rgba(10, 10, 14, 0.75);
		backdrop-filter: blur(8px);
		color: #fff;
		font-size: 0.82rem;
		cursor: pointer;
	}

	.q:hover {
		background: var(--accent);
		border-color: transparent;
	}

	/* Three posters across a phone leave room for one button beside the
	   badge; Watching is a tap away on the title page. */
	@media (max-width: 720px) {
		.q.secondary {
			display: none;
		}
	}

	/* A whole category: the same cards as the rails, wrapped. Fixed widths,
	   never 1fr, so three results do not stretch across the page. */
	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, var(--poster-min));
		gap: calc(var(--gap) * 1.4) var(--gap);
		justify-content: start;
	}

	.face-card,
	.studio {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 3px;
		text-align: center;
		min-width: 0;
	}

	.face-card strong,
	.studio strong {
		margin-top: 7px;
		font-size: 0.86rem;
		line-height: 1.25;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	.sub {
		font-size: 0.74rem;
		line-height: 1.25;
		max-width: 100%;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	/* People and characters alike, the whole picture: they are 2:3. */
	.face {
		display: grid;
		place-items: center;
		width: 100%;
		aspect-ratio: 2 / 3;
		border-radius: var(--radius-sm);
		overflow: hidden;
		background: var(--bg-elev-2);
		color: var(--text-dim);
		font-family: var(--font-display);
		font-size: 2rem;
		transition: transform var(--fast) var(--ease);
	}

	.face img {
		width: 100%;
		height: 100%;
		object-fit: contain;
	}

	.face-card:hover .face,
	.studio:hover .logo {
		transform: translateY(-2px);
	}

	/* Logos are drawn for white paper, often dark on transparent, so they sit
	   on a light tile in every theme. */
	.logo {
		display: grid;
		place-items: center;
		width: 100%;
		aspect-ratio: 3 / 2;
		padding: 14px;
		border-radius: var(--radius);
		background: #f6f4ec;
		border: 1px solid var(--line);
		transition: transform var(--fast) var(--ease);
	}

	.logo img {
		max-width: 100%;
		max-height: 100%;
		object-fit: contain;
	}

	/* A studio with no logo wears its best-known poster, edge to edge. */
	.logo.borrowed {
		padding: 0;
		overflow: hidden;
		background: var(--bg-elev-2);
	}

	.logo.blank {
		background: var(--bg-elev-2);
		color: var(--text-dim);
		font-family: var(--font-display);
		font-size: 1.8rem;
	}

	.spelled {
		margin: 0 0 0.75rem;
	}

	.still {
		padding: 4px 2px 12px;
		font-size: 0.9rem;
	}

	/* A phone's films and shows: one column of rows (`TitleRow`), which may
	   shrink, so one long name never widens the page. */
	.rows {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 10px;
	}

	/* --- A phone ------------------------------------------------------------
	   Under the tab bar's breakpoint the field is docked at the foot of the
	   screen, the kinds are chips in one row, and the page ends higher. */
	@media (max-width: 760px) {
		/* Room under the last result for the dock with its filters open, on
		   top of what the layout already leaves for the tab bar. */
		.page {
			padding-bottom: 128px;
		}

		.title {
			margin-bottom: 14px;
		}

		/* Just over the tab bar (10 px up, 64 tall, layer 40), and a layer
		   under whatever the layout opens over a page (39 and up), so under
		   every sheet and menu. No transform, filter or frost on the dock or
		   on the filters' strip: any of them would make that box the one a
		   filter's own sheet, fixed to the screen from inside the strip, is
		   placed in. */
		.search-dock {
			position: fixed;
			z-index: 37;
			inset: auto 12px calc(84px + env(safe-area-inset-bottom));
			display: flex;
			/* The filters open over the field, and still come after it. */
			flex-direction: column-reverse;
			gap: 8px;
		}

		/* The keyboard is up and the tab bar is under it: the field stands on
		   the keys. */
		.search-dock.afloat {
			bottom: calc(var(--keys) + 8px);
		}

		@media (prefers-reduced-motion: no-preference) {
			.search-dock {
				transition: bottom var(--fast) var(--ease);
			}
		}

		/* The bar's own frosted look, a rounded square a little rounder than
		   the button inside it. */
		.box {
			display: contents;
		}

		.searchbar {
			padding: 0 6px 0 16px;
			margin-bottom: 0;
			border: 1px solid var(--line-strong);
			border-radius: calc(var(--radius-btn) + 6px);
			/* Nearly solid: the tab bar's frost let posters show through
			   what was typed, in a light theme most of all. */
			background: color-mix(in srgb, var(--bg-float) 94%, transparent);
			-webkit-backdrop-filter: var(--frost);
			backdrop-filter: var(--frost);
			box-shadow:
				inset 0 1px 0 var(--shine),
				var(--shadow-3);
		}

		.field-input {
			padding: 15px 0;
			/* Never under sixteen pixels: an iPhone zooms the page in on a
			   smaller field as it takes the focus. */
			font-size: max(1rem, 16px);
			/* The hint is longer than the field: it ends in dots, not mid-word. */
			text-overflow: ellipsis;
		}

		/* A ring with the icon alone; the word stays for a screen reader. */
		.filter-toggle {
			position: relative;
			justify-content: center;
			width: 40px;
			height: 40px;
			padding: 0;
			background: none;
			color: var(--text-dim);
		}

		.searchbar:focus-within {
			border-color: var(--accent);
		}

		.filter-toggle .word {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
			white-space: nowrap;
		}

		.filter-toggle .badge {
			position: absolute;
			top: -6px;
			right: -6px;
		}

		/* One strip that scrolls sideways, solid like anything that opens
		   over the page. */
		.filterbar {
			flex-wrap: nowrap;
			overflow-x: auto;
			scrollbar-width: none;
			margin: 0;
			padding: 6px;
			border: 1px solid var(--line-strong);
			border-radius: calc(var(--radius-btn) + 6px);
			background: var(--bg-float);
			box-shadow: var(--shadow-3);
		}

		.filterbar::-webkit-scrollbar {
			display: none;
		}

		.clear-all {
			flex: none;
			margin-right: 8px;
		}

		/* One row to the screen's edges that scrolls sideways. */
		.tabbar {
			flex-wrap: nowrap;
			margin: 0 calc(var(--page-pad) * -1) 18px;
			padding: 3px var(--page-pad);
		}

		/* Thirty-eight tall to the eye; `.hit` makes it a finger's 44. */
		.tabbar .tab {
			min-height: 38px;
			padding: 0 15px;
		}

		/* With the field over the tab bar the page's foot ends higher: what
		   the keyboard scrolls into view, and the footer's own words, clear
		   the dock here as they clear the tab bar everywhere else. */
		:global(html:has(.search-dock)) {
			/* Toasts and the badge card rise clear of the docked field. */
			--dock-lift: 64px;
			scroll-padding-bottom: calc(152px + env(safe-area-inset-bottom));
		}

		:global(body:has(.search-dock) .site-footer) {
			padding-bottom: calc(168px + env(safe-area-inset-bottom));
		}
	}
</style>
