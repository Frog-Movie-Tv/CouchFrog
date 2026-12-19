<script module lang="ts">
	import type { LibraryAnswer } from '#lib/api';
	import type { LibraryItem, SharedLibrary } from '#lib/types';

	/** One reading: all of my own library, or pages of someone else's. */
	type Answer = LibraryAnswer | SharedLibrary;

	/**
	 * The last answers, so Back from a title draws the same grid at once and the
	 * browser has something to put the scroll position on, and switching between
	 * Library and Bookshelf draws the half chosen, never the one just left. A
	 * fresh reading replaces each straight after.
	 */
	// Read once as a page opens, never drawn from: no reactivity wanted.
	// eslint-disable-next-line svelte/prefer-svelte-reactivity
	const kept = new Map<string, Answer>();

	/** Keep an answer, forgetting the oldest past a handful. */
	function keep(key: string, answer: Answer) {
		kept.delete(key);
		kept.set(key, answer);
		while (kept.size > 6) kept.delete(kept.keys().next().value as string);
	}

	/**
	 * Your own halves, read whole: every filter after the first is answered
	 * from these in the browser (`narrow`), with no round trip. Replaced
	 * after anything changes the library from this page.
	 */
	// eslint-disable-next-line svelte/prefer-svelte-reactivity
	const wholes = new Map<string, LibraryItem[]>();

	/** How many of someone else's titles to read at a time. */
	const PAGE = 60;
</script>

<script lang="ts">
	import { inPopup } from '#lib/onscreen';
	import { NAME } from '#lib/brand';
	import { backCloses } from '#lib/layers.svelte';
	import { bookshelf } from '#lib/bookshelf.svelte';
	import Score from '#lib/components/Score.svelte';
	import { untrack } from 'svelte';
	import { afterNavigate } from '$app/navigation';
	import { navigating } from '$app/state';
	import { address, keepInAddress } from '#lib/address';
	import { titleHref } from '#lib/titles';
	import { withLine } from '#lib/together';
	import { SvelteSet } from 'svelte/reactivity';
	import Icon from '#lib/components/Icon.svelte';
	import { api, ApiError, img, type LibraryQuery, SEARCH_PAUSE } from '#lib/api';
	import { narrow } from '#lib/library-filter';
	import Empty from '#lib/components/Empty.svelte';
	import SpineRows from '#lib/components/SpineRows.svelte';
	import Grid from '#lib/components/Grid.svelte';
	import LibraryEditBar from '#lib/components/LibraryEditBar.svelte';
	import Poster from '#lib/components/Poster.svelte';
	import { contextMenu } from '#lib/menu.svelte';
	import { titleMenu } from '#lib/menus';
	import Select from '#lib/components/Select.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { episodeCode, plural, relativeDate, runtime, year } from '#lib/format';
	import { session } from '#lib/session.svelte';
	import { settings } from '#lib/settings.svelte';
	import { toasts } from '#lib/toast.svelte';
	import { uniqueBy } from '#lib/unique';
	import type { Kind, SharedItem, Status } from '#lib/types';
	import { KIND_LABEL, STATUS_ICON, STATUSES, statusLabel } from '#lib/types';

	interface Props {
		/** Whose library, read only. Left out, it is your own. */
		owner?: string;
		/** Under a profile's header, which already says whose and where. */
		embedded?: boolean;
		/** The bookshelf: manga and books, which the library leaves out. */
		books?: boolean;
	}

	let { owner, embedded = false, books = false }: Props = $props();

	type Sort = NonNullable<LibraryQuery['sort']>;
	type Order = 'asc' | 'desc';
	type Query = Pick<URLSearchParams, 'get'>;

	const SORTS: Sort[] = ['added', 'updated', 'last_watched', 'name', 'rating', 'release'];
	/** Names read from A; everything else from the newest or the highest. */
	const naturalOrder = (s: Sort): Order => (s === 'name' ? 'asc' : 'desc');

	// The filters live in the address, as Search's do, so Back from a title
	// lands on the same list and a filtered library can be shared as a link.
	const start = address().searchParams;
	const startSort = SORTS.find((s) => s === start.get('sort')) ?? 'added';

	let answer = $state<Answer | null>(null);
	let loading = $state(true);
	let failed = $state(false);
	/** Someone else's library that is private, or was never there. */
	let missing = $state(false);
	let sheetOpen = $state(false);
	backCloses(
		() => sheetOpen,
		() => (sheetOpen = false)
	);
	let menuOpen = $state(false);
	backCloses(
		() => menuOpen,
		() => (menuOpen = false)
	);

	let status = $state<Status | 'all'>(STATUSES.find((s) => s === start.get('status')) ?? 'all');
	let kind = $state<Kind | 'all'>(kindFrom(start));
	let genre = $state(start.get('genre') ?? '');
	let term = $state(start.get('q') ?? '');
	let favourite = $state(start.has('favourite'));
	let rewatched = $state(start.has('rewatched'));
	/** Shows with episodes out this week and not watched: your own library only. */
	let fresh = $state(start.has('new'));
	let sort = $state<Sort>(startSort);
	let order = $state<Order>(orderFrom(start, startSort));

	function kindFrom(params: Query): Kind | 'all' {
		const k = params.get('kind');
		if (books) return k === 'manga' || k === 'book' ? k : 'all';
		return k === 'tv' || k === 'movie' ? k : 'all';
	}

	function orderFrom(params: Query, s: Sort): Order {
		const o = params.get('order');
		return o === 'asc' || o === 'desc' ? o : naturalOrder(s);
	}

	const name = $derived(term.trim());
	const items = $derived<SharedItem[]>(answer?.items ?? []);
	/** How many titles the filters show, loaded or not. */
	const total = $derived(answer && 'total' in answer ? answer.total : items.length);
	const shared = $derived(answer && 'owner' in answer ? answer.owner : null);
	const ownerName = $derived(shared?.display_name || shared?.username || owner || '');
	const page_ = $derived(books ? 'bookshelf' : 'library');
	const home = $derived(owner ? `/people/${encodeURIComponent(owner)}/${page_}` : `/${page_}`);
	const kindChosen = $derived(kind !== 'all');
	const counts = $derived(answer?.counts ?? {});
	const everyStatus = $derived(Object.values(counts).reduce((n, c) => n + (c ?? 0), 0));
	/** The New chip: your own films and shows, once something is new or it is on. */
	const freshCount = $derived(answer && 'fresh' in answer ? (answer.fresh ?? 0) : 0);
	// Offered while anything at all is new, so choosing another status never
	// takes the chip away; its number is what that status holds.
	const freshAll = $derived(
		answer && 'freshAll' in answer ? Number(answer.freshAll ?? freshCount) : freshCount
	);
	const offersNew = $derived(!owner && !books && (freshAll > 0 || fresh));

	/** A show's corner: new this week, else what is left to watch while watching it. */
	function tagOf(item: SharedItem): string | null {
		if (owner || item.kind !== 'tv') return null;
		const own = item as LibraryItem;
		if ((own.new_episodes ?? 0) > 0) return `${own.new_episodes} new`;
		const left = item.total_episodes - item.watched_episodes;
		return item.entry?.status === 'watching' && left > 0 ? `${left} left` : null;
	}

	/** "17/28 · Next S02E05" under a show you are part way through. */
	function whereOf(item: SharedItem): string | null {
		if (owner || item.kind !== 'tv' || item.total_episodes <= 0 || item.watched_episodes <= 0)
			return null;
		const own = item as LibraryItem;
		const count = `${item.watched_episodes}/${item.total_episodes}`;
		const next = own.next_episode;
		return next ? `${count} · Next ${episodeCode(next.season, next.episode)}` : count;
	}

	const filtered = $derived(
		status !== 'all' || kindChosen || genre !== '' || name !== '' || favourite || rewatched || fresh
	);

	/** Nothing in it yet, and nothing filtered: no filters to offer over an empty page. */
	const bare = $derived(!loading && !failed && !missing && !items.length && !filtered);

	/** How many filters are on, for the mobile button's badge. */
	const activeCount = $derived(
		[status !== 'all', kindChosen, genre !== '', name !== '', favourite, rewatched, fresh].filter(
			Boolean
		).length
	);

	/** The library holds what is watched; the bookshelf what is read. */
	const kindOptions = $derived.by(() => {
		const options = books
			? [
					{ value: 'all', label: 'Everything' },
					{ value: 'manga', label: 'Manga' },
					{ value: 'book', label: 'Books' }
				]
			: [
					{ value: 'all', label: 'Everything' },
					{ value: 'movie', label: 'Films' },
					{ value: 'tv', label: 'Shows' }
				];
		// Counted only where the whole library is here (your own).
		const by = answer && 'kindCounts' in answer ? answer.kindCounts : undefined;
		if (!by) return options;
		const every = Object.values(by).reduce((n, c) => n + c, 0);
		return options.map((o) => ({ ...o, count: o.value === 'all' ? every : (by[o.value] ?? 0) }));
	});

	/** A status in the words of what is shown: a reader's on the bookshelf. */
	const labelOf = (s: Status) => statusLabel(s, kind === 'all' ? (books ? 'manga' : null) : kind);

	/** Filters behind the Filters button, for its badge. */
	const moreCount = $derived(
		[kindChosen, genre !== '', favourite, rewatched].filter(Boolean).length
	);

	let popWrap = $state<HTMLElement | null>(null);
	// The desktop popover closes on a click anywhere else on the page.
	$effect(() => {
		if (!sheetOpen || !popWrap) return;
		const away = (e: PointerEvent) => {
			if (
				popWrap &&
				!popWrap.contains(e.target as Node) &&
				!inPopup(e.target) &&
				window.innerWidth > 760
			) {
				sheetOpen = false;
			}
		};
		window.addEventListener('pointerdown', away, true);
		return () => window.removeEventListener('pointerdown', away, true);
	});

	const genreOptions = $derived(
		[
			{ value: '', label: 'Any genre' },
			// A link can name a genre this library no longer has; it still reads true.
			...[...new Set([...(answer?.genres ?? []), ...(genre ? [genre] : [])])].map((g) => ({
				value: g,
				label: g
			}))
		].map((o) => {
			const by = answer && 'genreCounts' in answer ? answer.genreCounts : undefined;
			return by ? { ...o, count: by[o.value] ?? 0 } : o;
		})
	);

	const sortOptions = $derived([
		{ value: 'added', label: 'Recently added' },
		{ value: 'updated', label: 'Recently updated' },
		{ value: 'last_watched', label: books ? 'Last read' : 'Last watched' },
		{ value: 'name', label: 'Name' },
		{ value: 'rating', label: owner ? 'Rating' : 'My rating' },
		{ value: 'release', label: 'Release date' }
	]);

	/** What the two directions are called for the sort chosen. */
	const orderLabels = $derived(
		sort === 'name'
			? { asc: 'A to Z', desc: 'Z to A' }
			: sort === 'rating'
				? { desc: 'Highest first', asc: 'Lowest first' }
				: { desc: 'Newest first', asc: 'Oldest first' }
	);

	/** The address these filters have, leaving out whatever is at its default. */
	function search(): string {
		const pairs: [string, string][] = [];
		if (status !== 'all') pairs.push(['status', status]);
		if (kindChosen) pairs.push(['kind', kind]);
		if (genre) pairs.push(['genre', genre]);
		if (name) pairs.push(['q', name]);
		if (favourite) pairs.push(['favourite', '1']);
		if (rewatched) pairs.push(['rewatched', '1']);
		if (fresh && !owner) pairs.push(['new', '1']);
		if (sort !== 'added') pairs.push(['sort', sort]);
		if (order !== naturalOrder(sort)) pairs.push(['order', order]);
		const text = new URLSearchParams(pairs).toString();
		return text ? `?${text}` : '';
	}

	function currentQuery(): LibraryQuery {
		return {
			status: status === 'all' ? undefined : status,
			shelf: books ? 'read' : 'watch',
			kind: kind === 'all' ? undefined : kind,
			genre: genre || undefined,
			q: name || undefined,
			favourite: favourite || undefined,
			rewatched: rewatched || undefined,
			fresh: (!owner && fresh) || undefined,
			sort,
			order
		};
	}

	/**
	 * Who is asking, whose and which half as well as what: a shared device has
	 * more than one library, and the two halves have the same filters.
	 */
	const keyOf = (text: string, half: string = page_) =>
		`${session.status?.username ?? ''}|${owner ?? ''}|${half}|${text}`;

	const firstAnswer = kept.get(keyOf(search()));
	if (firstAnswer) {
		answer = firstAnswer;
		loading = false;
	}

	/** Pointing at the other half reads it, so the switch draws at once. */
	let readingAhead = false;
	async function readAhead() {
		const half = books ? 'library' : 'bookshelf';
		const key = keyOf('', half);
		if (readingAhead || kept.has(key)) return;
		readingAhead = true;
		try {
			const read = await api.library({
				shelf: books ? 'watch' : 'read',
				sort: 'added',
				order: 'desc'
			});
			keep(key, read);
			wholes.set(wholeKey(half), read.items);
		} catch {
			// The click reads it anyway.
		} finally {
			readingAhead = false;
		}
	}

	/** A typed name waits for a pause; the rest of the filters apply at once. */
	let sent = untrack(() => name);
	/** The first reading on opening is always fresh: the library may have changed elsewhere. */
	let opening = true;

	$effect(() => {
		// Someone else's library is open to anyone their profile is.
		if (!session.authenticated && !owner) return;
		const query = currentQuery();
		const wanted = search();
		const timer = setTimeout(
			() => {
				sent = name;
				// Only while this page is the one shown and staying: a shallow step
				// written as another page opens is stamped with that page's place in
				// history, and Back to it would then move the address alone.
				const here = untrack(() => address());
				const path = (p: string) => decodeURIComponent(p);
				const going = navigating.to?.url.pathname;
				const staying =
					path(here.pathname) === path(home) && (!going || path(going) === path(home));
				if (staying && wanted !== here.search) {
					keepInAddress(`${home}${wanted}`);
				}
				void load(query, keyOf(wanted), opening);
				opening = false;
			},
			name === sent ? 0 : SEARCH_PAUSE
		);
		return () => clearTimeout(timer);
	});

	// Choosing Library in the menu while filtered is a new address, not ours.
	afterNavigate((navigation) => {
		if (navigation.shallow || navigation.type === 'enter') return;
		const params = address().searchParams;
		if (params.toString() === search().slice(1)) return;
		status = STATUSES.find((s) => s === params.get('status')) ?? 'all';
		kind = kindFrom(params);
		genre = params.get('genre') ?? '';
		term = params.get('q') ?? '';
		favourite = params.has('favourite');
		rewatched = params.has('rewatched');
		fresh = params.has('new');
		sort = SORTS.find((s) => s === params.get('sort')) ?? 'added';
		order = orderFrom(params, sort);
	});

	let token = 0;

	const wholeKey = (half: string = page_) => keyOf('*', half);

	/** The newest reading of the whole half; an older one landing late is dropped. */
	let wholeRead = 0;

	/**
	 * Your own library: drawn at once from the half already read, and read
	 * again when `fresh` (on opening, and after a change made here). Someone
	 * else's: from the server, a page at a time.
	 */
	async function load(query: LibraryQuery, key: string, fresh = false) {
		const mine = ++token;
		if (!owner) {
			const all = wholes.get(wholeKey());
			if (all) {
				answer = narrow(all, query);
				keep(key, answer);
				loading = false;
				failed = false;
				if (!fresh) return;
			} else {
				loading = true;
			}
			const reading = ++wholeRead;
			try {
				const read = await api.library({ shelf: query.shelf, sort: 'added', order: 'desc' });
				if (reading !== wholeRead) return;
				wholes.set(wholeKey(), read.items);
				// The filters as they are now, which may have moved meanwhile.
				answer = narrow(read.items, currentQuery());
				keep(keyOf(search()), answer);
				failed = false;
				missing = false;
			} catch (e) {
				if (reading !== wholeRead || all) return;
				failed = true;
				toasts.error(e);
			} finally {
				if (reading === wholeRead) loading = false;
			}
			return;
		}
		loading = true;
		try {
			// Everything already in view, so coming back does not shrink the page.
			const shared = books ? api.profileBookshelf : api.profileLibrary;
			const read = await shared(owner, { ...query, limit: Math.max(PAGE, items.length) });
			if (mine !== token) return;
			answer = read;
			keep(key, read);
			failed = false;
			missing = false;
		} catch (e) {
			if (mine !== token) return;
			failed = true;
			missing = !!owner && e instanceof ApiError && e.status === 404;
			if (!missing) toasts.error(e);
		} finally {
			if (mine === token) loading = false;
		}
	}

	/** The next page of someone else's library. */
	async function loadMore() {
		if (!owner || loading || !answer || items.length >= total) return;
		const mine = ++token;
		const before = answer;
		loading = true;
		try {
			const read = await (books ? api.profileBookshelf : api.profileLibrary)(owner, {
				...currentQuery(),
				limit: PAGE,
				offset: items.length
			});
			if (mine !== token) return;
			answer = {
				...read,
				items: uniqueBy([...before.items, ...read.items], (i) => i.id)
			};
			keep(keyOf(search()), answer);
		} catch (e) {
			if (mine === token) toasts.error(e);
		} finally {
			if (mine === token) loading = false;
		}
	}

	/** Reads on as the end of the list comes near. */
	function reachedEnd(node: HTMLElement) {
		const seen = new IntersectionObserver(
			(entries) => {
				if (entries.some((e) => e.isIntersecting)) void loadMore();
			},
			{ rootMargin: '600px' }
		);
		seen.observe(node);
		return { destroy: () => seen.disconnect() };
	}

	function reset() {
		status = 'all';
		kind = 'all';
		genre = '';
		term = '';
		favourite = false;
		rewatched = false;
		fresh = false;
	}

	function chooseSort(value: string) {
		sort = value as Sort;
		order = naturalOrder(sort);
	}

	const style = $derived(settings.current.cardStyle);

	/** Wider than a phone: the bookshelf stands its titles on shelves. */
	// Asked of a media query, not `innerWidth`: reading that forces a layout,
	// and it runs while a profile's tab swaps pages, when the page is briefly
	// too short to hold where the reader was, so the browser threw them to
	// the top.
	let wide = $state(
		typeof window !== 'undefined' && window.matchMedia('(min-width: 761px)').matches
	);
	$effect(() => {
		const query = window.matchMedia('(min-width: 761px)');
		const update = () => (wide = query.matches);
		update();
		query.addEventListener('change', update);
		return () => query.removeEventListener('change', update);
	});

	function progressOf(item: SharedItem): number {
		return item.total_episodes > 0 ? (item.watched_episodes / item.total_episodes) * 100 : 0;
	}

	// Edit mode: a click ticks a title instead of opening it, in every view.
	let editing = $state(false);
	const picked = new SvelteSet<number>();
	const shelved = $derived(books && wide && style === 'poster' && !editing);

	/** What is ticked and still on screen: a filter can take a title away. */
	const chosen = $derived(items.filter((i) => picked.has(i.id)));

	function toggle(id: number) {
		if (picked.has(id)) picked.delete(id);
		else picked.add(id);
	}

	function selectAll() {
		const every = chosen.length === items.length;
		picked.clear();
		if (!every) for (const item of items) picked.add(item.id);
	}

	function stopEditing() {
		editing = false;
		picked.clear();
	}

	/** What makes a title's link a tick box while editing. */
	function pickable(id: number) {
		if (!editing) return {};
		return {
			role: 'checkbox',
			'aria-checked': picked.has(id),
			onclick: (e: MouseEvent) => {
				e.preventDefault();
				e.stopPropagation();
				toggle(id);
			},
			onkeydown: (e: KeyboardEvent) => {
				if (e.key !== ' ') return;
				e.preventDefault();
				toggle(id);
			}
		};
	}

	/** After an action: the list as it is now, and nothing ticked. */
	async function changed() {
		picked.clear();
		await load(currentQuery(), keyOf(search()), true);
	}

	/** A right-click's offer on a title: none in someone else's library, or while editing. */
	function menuOf(item: SharedItem) {
		if (owner || editing) return undefined;
		return titleMenu(
			{ ...item, status: item.entry?.status ?? null, favourite: item.entry?.favourite },
			{ onchanged: changed }
		);
	}
</script>

{#snippet tick(id: number)}
	{#if editing}
		<span class="tick" class:on={picked.has(id)} aria-hidden="true">
			{#if picked.has(id)}<Icon name="check" size={14} />{/if}
		</span>
	{/if}
{/snippet}

<svelte:window
	onkeydown={(e) => {
		if (e.key !== 'Escape') return;
		menuOpen = false;
		sheetOpen = false;
	}}
/>

<div class:page={!embedded}>
	{#if owner && !embedded}
		<a class="back faint hit" href="/people/{encodeURIComponent(owner)}">
			<Icon name="chevron-left" size={16} />
			{ownerName}
		</a>
	{/if}
	<div class="lib-head">
		<div class="lib-title">
			{#if !owner && !embedded && (books || bookshelf.shown)}
				<!-- One place in the menu: what is watched and what is read are two
				     halves of it, switched here. -->
				<h1 class="hidden-title">{books ? 'Bookshelf' : 'Library'}</h1>
				<nav class="halves" aria-label="Library or Bookshelf">
					<a
						href="/library"
						class:on={!books}
						aria-current={books ? undefined : 'page'}
						onpointerenter={readAhead}
						onfocus={readAhead}
						ontouchstart={readAhead}>Library</a
					>
					<a
						href="/bookshelf"
						class:on={books}
						aria-current={books ? 'page' : undefined}
						onpointerenter={readAhead}
						onfocus={readAhead}
						ontouchstart={readAhead}>Bookshelf</a
					>
				</nav>
			{:else}
				<h1 class:quiet={embedded}>{books ? 'Bookshelf' : 'Library'}</h1>
				{#if answer}
					<span class="total">{plural(total, 'title')}</span>
				{/if}
			{/if}
		</div>
		<div class="head-tools">
			{#if !owner && items.length && !editing}
				<button class="btn ghost edit" aria-label="Edit" onclick={() => (editing = true)}>
					<Icon name="pencil" size={15} /> <span class="edit-word">Edit</span>
				</button>
			{/if}
			<div class="menu-wrap" class:gone={owner || books}>
				<button
					class="btn ghost icon-only"
					aria-label="Library options"
					aria-haspopup="menu"
					aria-expanded={menuOpen}
					onclick={() => (menuOpen = !menuOpen)}
				>
					<Icon name="more" size={18} />
				</button>
				{#if menuOpen}
					<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
					<div class="menu-catch" onclick={() => (menuOpen = false)}></div>
					<div class="menu" role="menu">
						<a role="menuitem" href="/rate"><Icon name="star" size={16} /> Rate your library</a>
						<a role="menuitem" href="/import"><Icon name="upload" size={16} /> Import</a>
						<a role="menuitem" href="/api/export/library.json" download>
							<Icon name="download" size={16} /> Download backup
						</a>
						<a role="menuitem" href="/api/export/library.csv" download>
							<Icon name="download" size={16} /> Download spreadsheet
						</a>
					</div>
				{/if}
			</div>
		</div>
	</div>

	{#snippet filterFields()}
		<div class="field">
			<span>Type</span>
			<Select
				full
				label="Type"
				value={kind}
				options={kindOptions}
				onchange={(v) => (kind = v as Kind | 'all')}
			/>
		</div>
		<div class="field">
			<span>Genre</span>
			<Select
				full
				label="Genre"
				value={genre}
				options={genreOptions}
				onchange={(v) => (genre = v)}
			/>
		</div>
		<div class="sheet-row">
			<button
				class="btn ghost"
				class:on={favourite}
				aria-pressed={favourite}
				onclick={() => (favourite = !favourite)}
			>
				<Icon name="heart" filled={favourite} />
				Favourites
			</button>
			{#if !books}
				<button
					class="btn ghost"
					class:on={rewatched}
					aria-pressed={rewatched}
					onclick={() => (rewatched = !rewatched)}
				>
					<Icon name="repeat" />
					Rewatched
				</button>
			{/if}
		</div>
	{/snippet}

	<!-- Desktop: one bar. Mobile: one button into a sheet. -->
	{#if !bare}
		<div class="toolbar">
			<div class="chips status-filter" role="group" aria-label="Status filter">
				<button class="chip" class:on={status === 'all'} onclick={() => (status = 'all')}>
					All
					{#if everyStatus}<span class="n">{everyStatus}</span>{/if}
				</button>
				{#each STATUSES as s (s)}
					<button class="chip" data-status={s} class:on={status === s} onclick={() => (status = s)}>
						<Icon name={STATUS_ICON[s]} size={15} />
						{labelOf(s)}
						{#if counts[s]}<span class="n">{counts[s]}</span>{/if}
					</button>
				{/each}
				{#if offersNew}
					<span class="strip-rule" aria-hidden="true"></span>
					<button
						class="chip new-toggle"
						class:on={fresh}
						aria-pressed={fresh}
						onclick={() => (fresh = !fresh)}
					>
						<Icon name="sparkle" size={15} />
						New episodes
						{#if freshCount}<span class="dot">{freshCount}</span>{/if}
					</button>
				{/if}
			</div>

			<div class="tools">
				<label class="find">
					<Icon name="search" size={15} />
					<input
						class="input"
						placeholder="Filter by name"
						aria-label="Filter by name"
						bind:value={term}
						enterkeyhint="search"
						onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
					/>
				</label>

				<Select
					label="Sort by"
					icon="sort"
					value={sort}
					options={sortOptions}
					onchange={chooseSort}
					{order}
					onorder={(o) => (order = o)}
					{orderLabels}
					orderFirst={naturalOrder(sort)}
				/>

				<div class="pop-wrap" bind:this={popWrap}>
					<button
						class="btn ghost"
						class:lit={moreCount > 0}
						aria-haspopup="dialog"
						aria-expanded={sheetOpen}
						onclick={() => (sheetOpen = !sheetOpen)}
					>
						<Icon name="filter" size={16} />
						Filters
						{#if moreCount}<span class="count">{moreCount}</span>{/if}
					</button>
					{#if sheetOpen}
						<div class="pop" role="dialog" aria-label="Filters">
							{@render filterFields()}
							<div class="sheet-row">
								<button class="btn ghost" onclick={reset}>Clear all</button>
								<button class="btn primary grow" onclick={() => (sheetOpen = false)}>
									Show {plural(total, 'title')}
								</button>
							</div>
						</div>
					{/if}
				</div>

				{#if filtered}
					<button class="btn ghost" onclick={reset}>Clear</button>
				{/if}
			</div>
		</div>

		<div class="mobile-bar">
			<button class="btn" onclick={() => (sheetOpen = true)}>
				<Icon name="filter" size={16} />
				Filters
				{#if activeCount}<span class="count">{activeCount}</span>{/if}
			</button>
			{#if filtered}
				<button class="btn ghost" onclick={reset}>Clear</button>
			{/if}
		</div>
	{/if}

	{#if sheetOpen}
		<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
		<div class="scrim" onclick={() => (sheetOpen = false)}></div>
		<div class="sheet" role="dialog" aria-modal="true" aria-label="Filters">
			<div class="handle" aria-hidden="true"></div>
			<div class="sheet-head">
				<h2>Filters</h2>
				{#if filtered}
					<button class="btn ghost" onclick={reset}>Clear all</button>
				{/if}
			</div>
			<div class="sheet-body">
				<label class="sheet-find">
					<Icon name="search" size={16} />
					<input
						class="input"
						placeholder="Filter by name"
						aria-label="Filter by name"
						bind:value={term}
						enterkeyhint="search"
						onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
					/>
				</label>

				<!-- One row that scrolls sideways, not three that fill the sheet. -->
				<div class="chips sheet-statuses" role="group" aria-label="Status filter">
					<button class="chip" class:on={status === 'all'} onclick={() => (status = 'all')}>
						All
						{#if everyStatus}<span class="n">{everyStatus}</span>{/if}
					</button>
					{#each STATUSES as s (s)}
						<button
							class="chip"
							data-status={s}
							class:on={status === s}
							onclick={() => (status = s)}
						>
							<Icon name={STATUS_ICON[s]} size={15} />
							{labelOf(s)}
							{#if counts[s]}<span class="n">{counts[s]}</span>{/if}
						</button>
					{/each}
					{#if offersNew}
						<button
							class="chip"
							class:on={fresh}
							aria-pressed={fresh}
							onclick={() => (fresh = !fresh)}
						>
							<Icon name="sparkle" size={15} />
							New
							{#if freshCount}<span class="n">{freshCount}</span>{/if}
						</button>
					{/if}
				</div>

				<div class="sheet-fields">
					<div class="field sort-field">
						<span>Sort</span>
						<Select
							full
							label="Sort"
							icon="sort"
							value={sort}
							options={sortOptions}
							onchange={chooseSort}
							{order}
							onorder={(o) => (order = o)}
							{orderLabels}
							orderFirst={naturalOrder(sort)}
						/>
					</div>

					{@render filterFields()}
				</div>
			</div>
			<div class="sheet-foot">
				<button class="btn primary grow" onclick={() => (sheetOpen = false)}>
					Show {plural(total, 'title')}
				</button>
			</div>
		</div>
	{/if}

	{#if missing}
		<Empty
			art="lost"
			title="No profile here"
			hint="It may be private, or there is no such account on {NAME}."
		>
			<a class="btn" href="/people">Everyone sharing</a>
		</Empty>
	{:else if loading && !items.length}
		<Spinner
			label={owner
				? `Loading this ${books ? 'bookshelf' : 'library'}`
				: `Loading your ${books ? 'bookshelf' : 'library'}`}
		/>
	{:else if failed && !items.length}
		<Empty
			art="failed"
			title={owner
				? `Could not load this ${books ? 'bookshelf' : 'library'}`
				: `Could not load your ${books ? 'bookshelf' : 'library'}`}
			hint="The server did not answer."
		>
			<button class="btn primary" onclick={changed}>Try again</button>
		</Empty>
	{:else if !items.length}
		<Empty
			art={filtered ? 'search' : 'rest'}
			title={filtered
				? 'Nothing matches'
				: owner
					? 'Nothing here yet'
					: books
						? 'Your bookshelf is empty'
						: 'Your library is empty'}
			hint={filtered
				? 'Loosen a filter and it will come back.'
				: owner
					? undefined
					: books
						? 'Every manga and book you add lives here.'
						: 'Everything you track will live here.'}
		>
			{#if filtered}
				<button class="btn" onclick={reset}>Clear filters</button>
			{:else if !owner && books}
				<a class="btn primary" href="/search?type=books">Find a book</a>
			{:else if !owner}
				<a class="btn primary" href="/search">Find something</a>
				<a class="btn ghost" href="/import">
					<Icon name="upload" size={16} />
					Import a library
				</a>
			{/if}
		</Empty>
	{:else if shelved}
		<div class="case-inner">
			<SpineRows {items} size={settings.current.posterSize} menuFor={menuOf} />
		</div>
	{:else if style === 'poster'}
		<Grid>
			{#each items as item (item.id)}
				<Poster
					{...pickable(item.id)}
					morph={!editing}
					menu={menuOf(item)}
					selected={editing ? picked.has(item.id) : undefined}
					kind={item.kind}
					ref={item}
					name={item.name}
					posterPath={item.poster_path}
					year={year(item.release_date)}
					status={item.entry?.status ?? null}
					rating={item.entry?.rating ?? null}
					watched={item.watched_episodes}
					total={item.total_episodes}
					rewatches={item.rewatches}
					together={item.watched_with}
					tag={tagOf(item)}
					where={whereOf(item)}
				/>
			{/each}
		</Grid>
	{:else if style === 'landscape'}
		<div class="landscape">
			{#each items as item (item.id)}
				<a
					class="land"
					class:on={picked.has(item.id)}
					href={titleHref(item)}
					use:contextMenu={menuOf(item)}
					{...pickable(item.id)}
				>
					<div class="art">
						{@render tick(item.id)}
						{#if item.backdrop_path || item.poster_path}
							<img
								src={img(item.backdrop_path ?? item.poster_path, 'w500')}
								alt=""
								loading="lazy"
							/>
						{/if}
						{#if item.total_episodes > 0 && settings.current.showProgress}
							<div class="bar"><i style:width="{progressOf(item)}%"></i></div>
						{/if}
					</div>
					<div class="land-meta">
						<strong>{item.name}</strong>
						<span class="faint">
							{year(item.release_date)}
							{#if item.watched_with?.length}· {withLine(item.watched_with)}{/if}
						</span>
						{#if item.entry?.status}<span class="status-tag" data-status={item.entry.status}
								><Icon name={STATUS_ICON[item.entry.status]} size={12} />{statusLabel(
									item.entry.status,
									item.kind
								)}</span
							>{/if}
					</div>
				</a>
			{/each}
		</div>
	{:else if style === 'list'}
		<ul class="list">
			{#each items as item (item.id)}
				<li>
					<a
						class:on={picked.has(item.id)}
						href={titleHref(item)}
						use:contextMenu={menuOf(item)}
						{...pickable(item.id)}
					>
						{@render tick(item.id)}
						{#if item.poster_path}
							<img src={img(item.poster_path, 'w92')} alt="" loading="lazy" />
						{/if}
						<span class="who">
							<strong>{item.name}</strong>
							<span class="faint">
								{year(item.release_date)} · {KIND_LABEL[item.kind]}
								{#if item.genres.length}· {item.genres.slice(0, 2).join(', ')}{/if}
								{#if item.watched_with?.length}· {withLine(item.watched_with)}{/if}
							</span>
						</span>
						{#if item.total_episodes > 0}
							<span class="faint nums">{item.watched_episodes}/{item.total_episodes}</span>
						{:else if item.runtime}
							<span class="faint nums">{runtime(item.runtime)}</span>
						{/if}
						<span class="score"><Score value={item.entry?.rating ?? null} /></span>
					</a>
				</li>
			{/each}
		</ul>
	{:else}
		<div class="table-wrap">
			<table class="compact">
				<thead>
					<tr>
						{#if editing}<th aria-label="Selected"></th>{/if}
						<th>Title</th>
						<th>Year</th>
						<th>Type</th>
						<th>Status</th>
						<th>Progress</th>
						<th>Rating</th>
						<th>{books ? 'Last read' : 'Last watched'}</th>
					</tr>
				</thead>
				<tbody>
					{#each items as item (item.id)}
						<tr
							class:on={picked.has(item.id)}
							use:contextMenu={menuOf(item)}
							onclick={editing ? () => toggle(item.id) : undefined}
						>
							{#if editing}<td>{@render tick(item.id)}</td>{/if}
							<td><a href={titleHref(item)} {...pickable(item.id)}>{item.name}</a></td>
							<td class="num">{year(item.release_date)}</td>
							<td>{KIND_LABEL[item.kind]}</td>
							<td>
								{#if item.entry}<span class="status-tag" data-status={item.entry.status}
										><Icon name={STATUS_ICON[item.entry.status]} size={12} />{statusLabel(
											item.entry.status,
											item.kind
										)}</span
									>{:else}—{/if}
							</td>
							<td class="num">
								{item.total_episodes > 0 ? `${item.watched_episodes}/${item.total_episodes}` : '—'}
							</td>
							<td class="num"><Score value={item.entry?.rating ?? null} /></td>
							<td>{relativeDate(item.last_watched_at) || '—'}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}

	{#if items.length < total}
		<div class="more" use:reachedEnd>
			<button class="btn ghost" disabled={loading} onclick={loadMore}>Show more</button>
		</div>
	{/if}

	{#if editing}
		<div class="bar-room" aria-hidden="true"></div>
		<LibraryEditBar
			{chosen}
			shown={items.length}
			onselectall={selectAll}
			ondone={stopEditing}
			onchanged={changed}
			{books}
		/>
	{/if}
</div>

<style>
	/* The name and how many, and the two things done to the whole list. */
	.lib-head {
		display: flex;
		align-items: flex-end;
		justify-content: space-between;
		gap: 12px 20px;
		margin-bottom: 22px;
	}

	.lib-title {
		display: flex;
		align-items: baseline;
		gap: 14px;
		min-width: 0;
	}

	.hidden-title {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}

	/* The two halves read as the page's title: the one you are on bright, the
	   other one dim beside it, a word to click rather than another pill. */
	.halves {
		display: flex;
		align-items: baseline;
		gap: 20px;
		overflow-wrap: normal;
	}

	.halves a {
		font-family: var(--font-display);
		font-size: clamp(1.75rem, 4vw, 2.6rem);
		font-weight: 800;
		letter-spacing: -0.032em;
		line-height: 1.15;
		color: var(--text-faint);
		text-decoration: none;
		transition: color var(--fast) var(--ease);
	}

	.halves a:hover {
		color: var(--text-dim);
	}

	.halves a.on {
		color: var(--text);
	}

	/* On a phone both halves and the tools share one line: the names come
	   down a size and Edit keeps only its pencil, so nothing runs under. */
	/* The narrowest phones (320 across, or a larger one zoomed in): one size
	   further down, or the "…" was pushed off the screen. */
	@media (max-width: 360px) {
		.lib-head .halves {
			gap: 10px;
		}

		.lib-head .halves a {
			font-size: 1.3rem;
		}

		.head-tools {
			gap: 6px;
		}
	}

	@media (max-width: 520px) {
		.halves {
			gap: 14px;
		}

		.halves a {
			font-size: 1.55rem;
		}

		.lib-title {
			flex: none;
		}

		.edit-word {
			display: none;
		}

		.edit {
			padding-inline: 11px;
		}
	}

	.total {
		font-size: 0.95rem;
		font-weight: 600;
		color: var(--text-faint);
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}

	/* Two rows under the heading: the statuses, with New at their end, and
	   under them the search, the sort and the rest of the filters. */
	.toolbar {
		display: flex;
		flex-direction: column;
		align-items: stretch;
		gap: 12px;
		margin-bottom: 28px;
	}

	.status-filter {
		align-items: center;
	}

	.strip-rule {
		width: 1px;
		height: 20px;
		margin: 0 4px;
		background: var(--line-strong);
	}

	.tools {
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
	}

	.find {
		position: relative;
		display: flex;
		align-items: center;
		flex: 1 1 auto;
		min-width: 140px;
		color: var(--text-faint);
	}

	.find :global(svg) {
		position: absolute;
		left: 12px;
		pointer-events: none;
	}

	.find .input {
		width: 100%;
		padding: 9px 12px 9px 34px;
		border-radius: var(--radius-btn);
		font-size: 0.86rem;
	}

	.pop-wrap {
		position: relative;
	}

	.btn.lit {
		border-color: color-mix(in srgb, var(--accent) 55%, transparent);
		color: var(--text);
	}

	/* The rest of the filters, under their button: a menu's glass. */
	.pop {
		position: absolute;
		z-index: 61;
		right: 0;
		top: calc(100% + 8px);
		width: 300px;
		display: flex;
		flex-direction: column;
		gap: 14px;
		padding: 16px;
		border-radius: var(--radius);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-3);
		animation: pop 180ms var(--spring) backwards;
		transform-origin: top right;
	}

	/* A status says its colour only once it is chosen: a thin line under it
	   and a tinted count. The rest are outlines in the text's colour. */
	.chip[data-status] {
		position: relative;
	}

	/* The chosen status is drawn as its label: filled with its colour. */
	.chip[data-status].on {
		background: var(--status);
		color: var(--status-ink);
		box-shadow: 0 6px 16px -8px color-mix(in srgb, var(--status) 70%, transparent);
	}

	.chip[data-status].on > :global(.icon) {
		color: inherit;
	}

	.chip[data-status].on .n {
		opacity: 0.8;
	}

	.head-tools {
		display: flex;
		align-items: center;
		gap: 10px;
	}

	.menu-wrap {
		position: relative;
	}

	.menu-catch {
		position: fixed;
		inset: 0;
		z-index: 60;
	}

	.menu {
		position: absolute;
		z-index: 61;
		right: 0;
		top: calc(100% + 6px);
		min-width: 220px;
		padding: 6px;
		border-radius: var(--radius);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-3);
		/* Grows out of what opened it. */
		animation: pop 180ms var(--spring) backwards;
	}

	.menu a {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 9px 11px;
		border-radius: var(--radius-sm);
		font-size: 0.86rem;
		color: var(--text-dim);
	}

	.menu a:hover {
		background: var(--bg-hover);
		color: var(--text);
	}

	.chip .n {
		font-size: 0.7rem;
		opacity: 0.7;
		font-variant-numeric: tabular-nums;
	}

	/* New is a switch at the end of the statuses, not one of them: it
	   narrows whichever status is chosen, so it has a dashed ring of its own
	   and its count stands in the accent. */
	.new-toggle {
		border-style: dashed;
		border-color: color-mix(in srgb, var(--accent) 60%, transparent);
		color: var(--text);
	}

	.new-toggle .dot {
		display: inline-grid;
		place-items: center;
		min-width: 19px;
		height: 19px;
		padding: 0 6px;
		border-radius: 7px;
		background: color-mix(in srgb, var(--accent), #000 var(--accent-deepen, 0%));
		color: var(--accent-ink);
		font-size: 0.72rem;
		font-variant-numeric: tabular-nums;
	}

	.new-toggle.on {
		border-style: solid;
	}

	.new-toggle.on .dot {
		background: color-mix(in srgb, var(--accent-ink) 22%, transparent);
	}

	.btn.on {
		color: var(--bad);
		border-color: color-mix(in srgb, var(--bad) 50%, transparent);
	}

	.icon-only {
		padding: 9px 11px;
	}

	.mobile-bar {
		display: none;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		margin-bottom: 20px;
	}

	.count {
		display: inline-grid;
		place-items: center;
		min-width: 19px;
		height: 19px;
		margin-left: 6px;
		padding: 0 5px;
		border-radius: var(--radius-pill);
		background: var(--accent);
		color: var(--accent-ink);
		font-size: 0.7rem;
	}

	.scrim {
		position: fixed;
		inset: 0;
		z-index: 70;
		background: rgba(0, 0, 0, 0.5);
	}

	.sheet {
		position: fixed;
		z-index: 71;
		inset: auto 0 0 0;
		max-height: 86dvh;
		overflow-y: auto;
		background: var(--bg-float);
		border-top: 1px solid var(--line-strong);
		border-radius: var(--radius-lg) var(--radius-lg) 0 0;
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-3);
		padding-bottom: calc(14px + env(safe-area-inset-bottom));
	}

	.handle {
		width: 42px;
		height: 4px;
		border-radius: var(--radius-pill);
		background: var(--line-strong);
		margin: 10px auto 4px;
	}

	.sheet-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		min-height: 40px;
		padding: 0 18px;
	}

	.sheet-head h2 {
		margin: 0;
		font-size: 1.05rem;
	}

	.sheet-body {
		display: flex;
		flex-direction: column;
		gap: 14px;
		padding: 8px 18px 14px;
	}

	.sheet-find {
		position: relative;
		display: flex;
		align-items: center;
	}

	.sheet-find > :global(svg) {
		position: absolute;
		left: 14px;
		color: var(--text-faint);
		pointer-events: none;
	}

	.sheet-find .input {
		padding-left: 40px;
	}

	/* Every status on one line, the sheet's edges letting it run on. */
	.sheet-statuses {
		display: flex;
		flex-wrap: nowrap;
		gap: 8px;
		margin: 0 -18px;
		padding: 2px 18px 4px;
		overflow-x: auto;
		scrollbar-width: none;
		scroll-padding-inline: 18px;
	}

	.sheet-statuses::-webkit-scrollbar {
		display: none;
	}

	.sheet-statuses > .chip {
		flex: none;
	}

	/* Sort across the top, then type and genre side by side, then the two
	   switches: the sheet reads in four short rows. */
	/* One field to a row: a list opens under its field, the sheet's width. */
	.sheet-fields {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 12px;
	}

	.sheet-fields > :global(.sort-field),
	.sheet-fields > :global(.sheet-row) {
		grid-column: 1 / -1;
	}

	.sort-line {
		display: flex;
		gap: 8px;
	}

	.sort-line > :global(.select) {
		flex: 1;
		min-width: 0;
	}

	.btn.icon-only {
		flex: none;
		width: 42px;
		padding: 0;
	}

	.sheet-foot {
		position: sticky;
		bottom: calc(-14px - env(safe-area-inset-bottom));
		display: flex;
		padding: 12px 18px calc(14px + env(safe-area-inset-bottom));
		margin-bottom: calc(-14px - env(safe-area-inset-bottom));
		background: var(--bg-float);
		border-top: 1px solid var(--line);
	}

	.sheet-row {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
	}

	.grow {
		flex: 1;
	}

	.landscape {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
		gap: var(--gap);
	}

	.land .art {
		position: relative;
		aspect-ratio: 16 / 9;
		border-radius: var(--radius-sm);
		overflow: hidden;
		background: var(--bg-elev-2);
	}

	.land img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		display: block;
	}

	.bar {
		position: absolute;
		inset: auto 0 0 0;
		height: 3px;
		background: rgba(255, 255, 255, 0.2);
	}

	.bar i {
		display: block;
		height: 100%;
		background: var(--accent);
	}

	.land-meta {
		display: flex;
		flex-direction: column;
		gap: 2px;
		padding-top: 8px;
		font-size: 0.86rem;
	}

	.land-meta .faint {
		font-size: 0.74rem;
	}

	.list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 6px;
	}

	.list a {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 9px 12px;
		border-radius: var(--radius-sm);
		border: 1px solid var(--line);
		background: var(--bg-elev);
	}

	.list a:hover {
		border-color: var(--line-strong);
	}

	.list img {
		width: 38px;
		border-radius: 5px;
		display: block;
	}

	.who {
		display: flex;
		flex-direction: column;
		gap: 2px;
		flex: 1;
		min-width: 0;
	}

	.who strong {
		font-size: 0.92rem;
	}

	.who .faint {
		font-size: 0.76rem;
	}

	.nums {
		font-size: 0.8rem;
		font-variant-numeric: tabular-nums;
	}

	.score {
		min-width: 4ch;
		text-align: right;
		font-weight: 650;
		font-size: 0.88rem;
	}

	.table-wrap {
		overflow-x: auto;
		border: 1px solid var(--line);
		border-radius: var(--radius);
	}

	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.86rem;
	}

	th,
	td {
		text-align: left;
		padding: 10px 14px;
		border-bottom: 1px solid var(--line);
		white-space: nowrap;
	}

	th {
		font-size: 0.78rem;
		color: var(--text-faint);
		/* Solid: the rows scroll under it. */
		background: var(--bg-float);
		position: sticky;
		top: 0;
	}

	tbody tr:hover {
		background: var(--bg-hover);
	}

	tbody tr:last-child td {
		border-bottom: none;
	}

	.num {
		font-variant-numeric: tabular-nums;
	}

	/* Edit mode: a round tick where a title would otherwise just be a link. */
	.tick {
		flex: none;
		display: grid;
		place-items: center;
		width: 24px;
		height: 24px;
		border-radius: 50%;
		border: 2px solid var(--line-strong);
		background: var(--bg-elev);
		color: var(--accent-ink);
	}

	.tick.on {
		border-color: var(--accent);
		background: var(--accent);
	}

	.land .tick {
		position: absolute;
		z-index: 1;
		top: 7px;
		left: 7px;
	}

	.land.on .art,
	.list a.on {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}

	tr.on td {
		background: var(--accent-soft);
	}

	.back {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		margin-bottom: 8px;
		font-size: 0.86rem;
		text-decoration: none;
	}

	.gone {
		display: none;
	}

	.more {
		display: grid;
		place-items: center;
		padding: 24px 0;
	}

	/* The bookshelf's titles stand by their spines on floating ledges, as on
	   the Shelves page. Nothing clips it: a cover comes forward over whatever
	   is near. */
	.case-inner {
		--case-pad: 30px;
		padding: 0 var(--case-pad) 6px;
	}

	/* The last row clears the bar. */
	.bar-room {
		height: 160px;
	}

	@media (max-width: 760px) {
		.toolbar {
			display: none;
		}

		.mobile-bar {
			display: flex;
		}
	}

	/* The sheet is the phone's; a desktop has the popover. */
	@media (min-width: 761px) {
		.scrim,
		.sheet {
			display: none;
		}
	}

	/* Under a profile's tabs the tab already names it; kept for screen readers. */
	h1.quiet {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}
</style>
