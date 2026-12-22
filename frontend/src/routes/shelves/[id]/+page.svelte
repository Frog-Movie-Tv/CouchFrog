<script lang="ts">
	import { NAME, pageTitle } from '#lib/brand';
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { notOut, seenIt } from '#lib/add';
	import { address, keepInAddress } from '#lib/address';
	import { api, frogId, img, SEARCH_PAUSE } from '#lib/api';
	import { lastShelf, readShelf } from '#lib/bookcase';
	import { rowsOf, sortItems, timeLeft, type ItemSort } from '#lib/books';
	import BookRows from '#lib/components/BookRows.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import FaceOut from '#lib/components/FaceOut.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Ledge from '#lib/components/Ledge.svelte';
	import WatchlistTally from '#lib/components/WatchlistTally.svelte';
	import { settings } from '#lib/settings.svelte';
	import ShelfFromList from '#lib/components/ShelfFromList.svelte';
	import ShelfRules from '#lib/components/ShelfRules.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { failure, type Failure } from '#lib/failure';
	import { episodeCode, plural, runtime, year } from '#lib/format';
	import { showFrom, type MenuEntry, type MenuSource } from '#lib/menu.svelte';
	import { nextEntry, shelfMenu, titleMenu } from '#lib/menus';
	import { morph } from '#lib/morph.svelte';
	import { session } from '#lib/session.svelte';
	import { moved, sortable } from '#lib/sortable';
	import { titleHref } from '#lib/titles';
	import { toasts } from '#lib/toast.svelte';
	import {
		isReading,
		KIND_LABEL,
		type Length,
		type LibraryItem,
		type SearchItem,
		type Shelf,
		type ShelfRules as Rules,
		StepWord,
		byPage
	} from '#lib/types';
	import { uniqueBy } from '#lib/unique';

	const id = $derived(Number(page.params.id));

	// Opened from the bookcase, the shelf was read as the pointer came near:
	// it draws at once, so the zoom has its books to land on.
	const kept = lastShelf(Number(page.params.id));
	let shelf = $state<Shelf | null>(kept?.shelf ?? null);
	let items = $state<LibraryItem[]>(kept?.items ?? []);
	let lengths = $state<Record<string, Length>>(kept?.lengths ?? {});
	let loading = $state(!kept);
	let error = $state<Failure | null>(null);
	let editing = $state(false);
	/** Adding a pasted list, in its order. */
	let listing = $state(false);
	let editingRules = $state(page.url.searchParams.get('edit') === '1');
	let renaming = $state(false);
	let draftName = $state('');

	async function load() {
		try {
			const r = await readShelf(id);
			shelf = r.shelf;
			items = uniqueBy(r.items, (i) => i.id);
			lengths = r.lengths;
			error = null;
			// A shelf's card can send you here to rename it, or to add to it.
			const asked = page.url.searchParams;
			if (asked.get('rename') === '1' && !renaming) startRename();
			if (asked.get('add') === '1' && !adding && shelf.kind !== 'smart') void openAdding();
		} catch (e) {
			error = failure(e, {
				title: 'No shelf here',
				hint: 'It may have been deleted, or it belongs to someone else.'
			});
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		if (!session.authenticated || !id) return;
		void load();
	});

	/** How long a title is and how much of it is left, as the shelf was told. */
	const lengthOf = (item: LibraryItem): Length | undefined => lengths[String(item.id)];
	/** Seen: a film watched, a show caught up on, or anything called completed. */
	const isSeen = (item: LibraryItem) =>
		!!lengthOf(item)?.watched || item.entry?.status === 'completed';

	const seenCount = $derived(items.filter(isSeen).length);
	const minutesAll = $derived(items.reduce((n, i) => n + (lengthOf(i)?.total ?? 0), 0));
	const minutesLeft = $derived(items.reduce((n, i) => n + (lengthOf(i)?.left ?? 0), 0));
	/** A shelf of manga and books is read, not seen. */
	const seenWord = $derived(
		items.length && items.every((i) => isReading(i.kind)) ? 'read' : 'seen'
	);
	/** "14 titles · 5 seen · 31h left", each part only when there is one. */
	const facts = $derived(
		[
			plural(items.length, 'title'),
			seenCount ? `${seenCount} ${seenWord}` : '',
			minutesLeft ? `${timeLeft(minutesLeft)} left` : ''
		]
			.filter(Boolean)
			.join(' · ')
	);

	/** What to watch next: the first in the shelf's own order that is out and not seen. */
	const next = $derived(items.find((i) => !isSeen(i) && !notOut(i.release_date)) ?? null);

	/** What stands under the next title's name: what it is, and how much of it. */
	const nextLine = $derived.by(() => {
		if (!next) return '';
		const length = lengthOf(next);
		const parts = [KIND_LABEL[next.kind]];
		if (next.kind === 'movie') parts.push(runtime(length?.left || next.runtime));
		else if (isReading(next.kind)) {
			if (next.entry && byPage(next)) {
				if (next.watched_episodes) parts.push(`Page ${next.watched_episodes}`);
			} else if (next.entry) {
				parts.push(`${StepWord(next.kind)} ${next.watched_episodes + 1} next`);
			}
		} else {
			const at = next.next_episode;
			if (at) parts.push(`Next ${episodeCode(at.season, at.episode)}`);
			if (length?.episodes_left) parts.push(`${plural(length.episodes_left, 'episode')} left`);
		}
		return parts.filter(Boolean).join(' · ');
	});

	/**
	 * The next title's one press, the same action its own page and Home's
	 * tick run: a film seen (`seenIt`), a show's next episode or a manga's
	 * next chapter (`nextEntry`). A show not started has none here: which
	 * episode is first out is the title page's to say.
	 */
	const nextAction = $derived.by(() => {
		const item = next;
		if (!item) return null;
		if (item.kind === 'movie') {
			return {
				word: 'Seen',
				label: `Mark ${item.name} watched`,
				run: async () => {
					await seenIt({ id: item.id, name: item.name, kind: item.kind }, !!item.entry, load);
				}
			};
		}
		const reading = isReading(item.kind);
		const at = item.next_episode;
		if (reading ? !item.entry : !at) return null;
		const entry = nextEntry(
			{ ...item, status: item.entry?.status ?? null, favourite: item.entry?.favourite },
			{
				// The shelf is told only an episode that is out, so it is aired.
				next: at
					? {
							season_number: at.season,
							episode_number: at.episode,
							name: null,
							still_path: null,
							air_date: null,
							aired: true
						}
					: null,
				watched: item.watched_episodes
			},
			load
		);
		const run = entry?.run;
		if (!entry || !run) return null;
		return {
			word: byPage(item) ? 'Update page' : reading ? 'Read' : 'Seen',
			label: entry.label,
			run: async () => {
				await run();
			}
		};
	});

	/** One press at a time: a second while the first is on its way would mark two. */
	let marking = $state(false);
	async function markNext() {
		if (!nextAction || marking) return;
		marking = true;
		try {
			await nextAction.run();
		} finally {
			marking = false;
		}
	}

	/** The order to show it in lives in the address, so Back from a title keeps it. */
	const sorts = $derived.by(() => {
		const list: { value: ItemSort; label: string }[] = [{ value: 'order', label: 'Your order' }];
		// Lengths come for every shelf of films and shows, not only a watchlist.
		if (minutesAll > 0) list.push({ value: 'short', label: 'Shortest first' });
		if (shelf?.kind === 'watchlist') list.push({ value: 'long', label: 'Longest first' });
		list.push({ value: 'year', label: 'Year' });
		if (shelf?.kind !== 'watchlist') list.push({ value: 'name', label: 'Name' });
		return list;
	});
	const wanted = $derived(address().searchParams);
	const sortBy = $derived(sorts.find((s) => s.value === wanted.get('sort'))?.value ?? 'order');
	const oldest = $derived(wanted.get('oldest') === '1');
	/** Only what is still to see: a filter, beside whichever order is chosen. */
	const unseenOnly = $derived(wanted.get('unseen') === '1');
	/** Covers face out, or the list with each title's year and where it stands. */
	const listView = $derived(wanted.get('view') === 'list');
	const sorted = $derived(sortItems(items, sortBy, lengths, oldest));
	const shown = $derived(unseenOnly ? sorted.filter((i) => !isSeen(i)) : sorted);

	/** Write one of the page's own choices into the address, keeping the rest. */
	function keep(change: (params: URLSearchParams) => void) {
		const params = new URLSearchParams(untrack(() => address().search));
		change(params);
		const search = params.size ? `?${params}` : '';
		keepInAddress(`/shelves/${id}${search}`);
	}

	function sortTo(by: ItemSort) {
		// Year again turns it round: newest first, then oldest.
		const turned = by === 'year' && sortBy === 'year' && !oldest;
		keep((params) => {
			if (by === 'order') params.delete('sort');
			else params.set('sort', by);
			if (turned) params.set('oldest', '1');
			else params.delete('oldest');
		});
	}

	function setFlag(name: 'unseen' | 'view', value: string | null) {
		keep((params) => {
			if (value) params.set(name, value);
			else params.delete(name);
		});
	}

	// The tab bar's breakpoint: a phone stacks the page and keeps the shelf's
	// actions at its top.
	const narrow = typeof matchMedia === 'function' ? matchMedia('(max-width: 760px)') : null;
	let phone = $state(narrow?.matches ?? false);
	$effect(() => {
		if (!narrow) return;
		const changed = () => (phone = narrow.matches);
		narrow.addEventListener('change', changed);
		return () => narrow.removeEventListener('change', changed);
	});
	/** Three-quarters on a phone, as the size in Settings does. */
	const size = $derived(Math.round(settings.current.posterSize * (phone ? 0.79 : 1)));

	/** Covers to a ledge: three on a phone, up to six where there is room. */
	let room = $state(0);
	const per = $derived(
		phone ? 3 : room ? Math.max(3, Math.min(6, Math.floor((room - 4) / 124))) : 6
	);
	const rows = $derived(rowsOf(shown, () => 1, per, 0));
	/** Opened from the Shelves page: its name and covers are named for the zoom. */
	const named = $derived(!!shelf && morph.key === `shelf${shelf.id}`);

	const menuFor = (item: LibraryItem): MenuSource | undefined =>
		shelf
			? titleMenu(
					{ ...item, status: item.entry?.status ?? null, favourite: item.entry?.favourite },
					{ shelf: { ...shelf, remove: () => remove(item) }, onchanged: load }
				)
			: undefined;

	async function saveOrder() {
		try {
			await api.reorderShelf(
				id,
				items.map((i) => i.id)
			);
		} catch (e) {
			toasts.error(e);
		}
	}

	async function remove(item: LibraryItem) {
		const before = items;
		items = items.filter((i) => i.id !== item.id);
		try {
			await api.removeFromShelf(id, item.id);
			if (shelf) shelf.count = items.length;
			toasts.undoable(`Removed ${item.name}`, async () => {
				await api.addToShelf(id, item.id);
				await api.reorderShelf(
					id,
					before.map((i) => i.id)
				);
				await load();
			});
		} catch (e) {
			items = before;
			toasts.error(e);
		}
	}

	function startRename() {
		draftName = shelf?.name ?? '';
		renaming = true;
	}

	/** Ready to type over: the old name selected, as in any rename. */
	function focusName(input: HTMLInputElement) {
		input.focus();
		input.select();
	}

	/** Adding from your own library, without a trip to each title's page. */
	let adding = $state(false);
	let library = $state<LibraryItem[]>([]);
	let pick = $state('');
	const candidates = $derived.by(() => {
		const needle = pick.trim().toLowerCase();
		const on = new Set(items.map((i) => i.id));
		return library
			.filter((i) => !on.has(i.id) && (!needle || i.name.toLowerCase().includes(needle)))
			.slice(0, 40);
	});

	/** A watchlist picks from everything, so it searches as you type. */
	const watchlist = $derived(shelf?.kind === 'watchlist');
	let found = $state<SearchItem[]>([]);
	let searching = $state(false);
	let asked = 0;

	$effect(() => {
		if (!adding || !watchlist) return;
		const q = pick.trim();
		const ask = ++asked;
		if (q.length < 2) {
			found = [];
			searching = false;
			return;
		}
		searching = true;
		const calling = new AbortController();
		const wait = setTimeout(() => {
			api
				.search(q, 1, {}, calling.signal)
				.then((r) => {
					if (ask === asked) found = r.results.slice(0, 24);
				})
				.catch(() => undefined)
				.finally(() => {
					if (ask === asked) searching = false;
				});
		}, SEARCH_PAUSE);
		return () => {
			clearTimeout(wait);
			calling.abort();
		};
	});

	const onShelf = $derived(new Set(items.map((i) => i.id)));

	async function addFound(result: SearchItem) {
		try {
			const titleId = await frogId(result);
			if (onShelf.has(titleId)) return;
			await api.addToShelf(id, titleId);
			toasts.push(`Added ${result.name}`);
			await load();
		} catch (e) {
			toasts.error(e);
		}
	}

	async function openAdding() {
		adding = true;
		if (watchlist || library.length) return;
		try {
			library = (await api.library({ sort: 'name', order: 'asc', limit: 2000 })).items;
		} catch (e) {
			toasts.error(e);
		}
	}

	async function add(item: LibraryItem) {
		try {
			await api.addToShelf(id, item.id);
			items = [...items, item];
			if (shelf) shelf.count = items.length;
		} catch (e) {
			toasts.error(e);
		}
	}

	async function rename(event: SubmitEvent) {
		event.preventDefault();
		if (!shelf || !draftName.trim()) return;
		try {
			const r = await api.updateShelf(id, { name: draftName.trim() });
			shelf = r.shelf;
			renaming = false;
		} catch (e) {
			toasts.error(e);
		}
	}

	async function saveRules(rules: Rules) {
		try {
			await api.updateShelf(id, { rules });
			editingRules = false;
			await load();
		} catch (e) {
			toasts.error(e);
		}
	}

	async function destroy() {
		if (!shelf) return;
		const name = shelf.name;
		try {
			const gone = await api.deleteShelf(id);
			await goto('/shelves');
			toasts.undoable(`Deleted ${name}`, async () => {
				const { shelf: back } = await api.createShelf(gone);
				await goto(`/shelves/${back.id}`);
			});
		} catch (e) {
			toasts.error(e);
		}
	}

	/** Adding or arranging is over. */
	function done() {
		adding = false;
		editing = false;
	}

	/**
	 * A phone's "…": the shelf's menu as its card has it, in the same words,
	 * each running this page's own action since the shelf is already open.
	 */
	const ownMenu: MenuSource = {
		items: () => {
			const here = shelf;
			if (!here) return [];
			const entries: MenuEntry[] = [];
			if (here.kind === 'smart') {
				entries.push({
					label: 'Edit rules',
					icon: 'filter',
					run: () => {
						editingRules = true;
					}
				});
			} else {
				entries.push({
					label: 'Add titles',
					icon: 'plus',
					run: () => {
						void openAdding();
					}
				});
				entries.push({
					label: 'Add a list',
					icon: 'list',
					run: () => {
						listing = true;
					}
				});
			}
			entries.push({ label: 'Rename', icon: 'pencil', run: startRename });
			entries.push('rule', { label: 'Delete shelf', icon: 'trash', danger: true, run: destroy });
			// Copy link is the card's own entry, taken as it is.
			const link = shelfMenu(here)
				.items()
				.find((e) => e !== 'rule' && e.label === 'Copy link');
			if (link) entries.push('rule', link);
			return entries;
		}
	};
</script>

<svelte:head>
	<title
		>{shelf
			? `${shelf.name} · ${NAME}`
			: error
				? `${error.heading} · ${NAME}`
				: pageTitle('Shelf')}</title
	>
</svelte:head>

<div class="page" style:--glow={shelf?.accent ?? undefined}>
	{#if loading}
		<a class="back" href="/shelves"><Icon name="chevron-left" size={16} /> Shelves</a>
		<Spinner label="Loading shelf" />
	{:else if error || !shelf}
		<a class="back" href="/shelves"><Icon name="chevron-left" size={16} /> Shelves</a>
		<Empty
			art={error && !error.missing ? 'failed' : 'lost'}
			title={error?.title ?? 'No shelf here'}
			hint={error?.hint}
		>
			{#if error && !error.missing}
				<button class="btn primary" onclick={load}>Try again</button>
			{/if}
			<a class="btn" class:primary={!error || error.missing} href="/shelves">All shelves</a>
		</Empty>
	{:else}
		<div class="shelf">
			<!-- What the shelf is, and what to do with it: a column beside its
			     titles, or the top of the page on a phone. -->
			<div class="about">
				<div class="top">
					{#if phone}
						<a class="btn icon tap" href="/shelves" aria-label="Shelves" title="Shelves">
							<Icon name="chevron-left" size={18} />
						</a>
						<div class="top-tools">
							{#if adding || editing}
								<button class="btn primary" onclick={done}>
									<Icon name="check" size={16} /> Done
								</button>
							{:else}
								{#if shelf.kind !== 'smart' && items.length}
									<button
										class="btn icon tap"
										aria-label="Edit"
										title="Edit"
										onclick={() => (editing = true)}
									>
										<Icon name="grip" size={18} />
									</button>
								{/if}
								<button
									class="btn icon tap"
									aria-label="Rename"
									title="Rename"
									onclick={startRename}
								>
									<Icon name="pencil" size={18} />
								</button>
								<button
									class="btn icon tap"
									aria-label="Shelf options"
									aria-haspopup="menu"
									title="Options"
									onclick={(e) => showFrom(e.currentTarget, { ...ownMenu, title: shelf?.name }, e)}
								>
									<Icon name="more" size={18} />
								</button>
							{/if}
						</div>
					{:else}
						<a class="back" href="/shelves"><Icon name="chevron-left" size={16} /> Shelves</a>
					{/if}
				</div>

				<div class="title">
					{#if renaming}
						<form class="rename" onsubmit={rename}>
							<input
								class="input"
								bind:value={draftName}
								maxlength="60"
								aria-label="Shelf name"
								use:focusName
								onkeydown={(e) => {
									if (e.key === 'Escape') renaming = false;
								}}
							/>
							<button class="btn primary">Save</button>
							<button type="button" class="btn ghost" onclick={() => (renaming = false)}
								>Cancel</button
							>
						</form>
					{:else}
						<h1 style:view-transition-name={named ? `shelf-name-${shelf.id}` : undefined}>
							{shelf.name}
						</h1>
					{/if}
					{#if phone}<p class="facts">{facts}</p>{/if}
					{#if shelf.kind === 'smart'}
						<p class="kind"><Icon name="sparkle" size={14} /> Smart shelf</p>
					{:else if watchlist}
						<p class="kind"><Icon name="bookmark" size={14} /> Watchlist</p>
					{/if}
				</div>

				{#if !phone}
					<dl class="tiles">
						<div>
							<dt>{items.length === 1 ? 'title' : 'titles'}</dt>
							<dd>{items.length}</dd>
						</div>
						<div>
							<dt>{seenWord}</dt>
							<dd>{seenCount}</dd>
						</div>
						{#if minutesAll > 0}
							<div>
								<dt>left</dt>
								<dd>{minutesLeft ? timeLeft(minutesLeft) : '0m'}</dd>
							</div>
						{/if}
					</dl>
				{/if}

				{#if next && !editing}
					{@const art = img(next.poster_path, 'w92')}
					<div class="next">
						<a class="next-title" href={titleHref(next)}>
							{#if art}
								<img src={art} alt="" loading="lazy" />
							{:else}
								<span class="thumb"></span>
							{/if}
							<span class="next-words">
								<span class="over">Next on this shelf</span>
								<strong>{next.name}</strong>
								<span class="line">{nextLine}</span>
							</span>
						</a>
						{#if nextAction}
							<button
								class="btn primary"
								title={nextAction.label}
								disabled={marking}
								onclick={markNext}
							>
								<Icon name="check" size={18} />
								{nextAction.word}
							</button>
						{/if}
					</div>
				{/if}

				{#if !phone}
					<div class="actions">
						{#if shelf.kind === 'smart'}
							<button
								class="btn"
								class:primary={editingRules}
								onclick={() => (editingRules = !editingRules)}
							>
								<Icon name="filter" size={16} /> Rules
							</button>
						{:else}
							<button
								class="btn"
								class:primary={adding}
								onclick={() => (adding ? (adding = false) : openAdding())}
							>
								{#if adding}<Icon name="check" size={18} /> Done{:else}<Icon
										name="plus"
										size={18}
									/> Add titles{/if}
							</button>
							<button class="btn" onclick={() => (listing = true)}>
								<Icon name="list" size={18} /> Add a list
							</button>
							{#if items.length}
								<button class="btn" class:primary={editing} onclick={() => (editing = !editing)}>
									{#if editing}<Icon name="check" size={18} /> Done{:else}<Icon
											name="grip"
											size={18}
										/> Edit{/if}
								</button>
							{/if}
						{/if}
						<button class="btn icon" aria-label="Rename" title="Rename" onclick={startRename}>
							<Icon name="pencil" size={18} />
						</button>
						<button
							class="btn icon"
							aria-label="Delete shelf"
							title="Delete shelf"
							onclick={destroy}
						>
							<Icon name="trash" size={18} />
						</button>
					</div>
				{/if}
			</div>

			<div class="titles">
				{#if listing}
					<ShelfFromList
						shelfId={id}
						shelfName={shelf.name}
						{onShelf}
						onclose={() => (listing = false)}
						ondone={(added) => {
							listing = false;
							toasts.push(added ? `Added ${plural(added, 'title')}` : 'All of it was here already');
							void load();
						}}
					/>
				{/if}

				{#if shelf.kind === 'smart' && editingRules}
					<ShelfRules
						rules={shelf.rules}
						onsave={saveRules}
						oncancel={() => (editingRules = false)}
					/>
				{/if}

				{#if adding && watchlist}
					<section class="adder card" aria-label="Add anything">
						<input
							class="input"
							type="search"
							placeholder="Search films, shows and anime"
							aria-label="Search films, shows and anime"
							bind:value={pick}
							use:focusName
						/>
						{#if found.length}
							<ul>
								{#each found as result (`${result.kind}:${result.tmdb_id ?? ''}:${result.anilist_id ?? ''}`)}
									{@const here = result.id != null && onShelf.has(result.id)}
									<li>
										<button class="candidate" disabled={here} onclick={() => addFound(result)}>
											{#if result.poster_path}
												<img src={img(result.poster_path, 'w92')} alt="" loading="lazy" />
											{:else}
												<span class="thumb"></span>
											{/if}
											<span class="who">
												<strong>{result.name}</strong>
												<span class="faint"
													>{result.year ?? ''}{#if result.in_library}{result.year ? ' · ' : ''}In
														your library{/if}</span
												>
											</span>
											<Icon name={here ? 'check' : 'plus'} size={16} />
										</button>
									</li>
								{/each}
							</ul>
						{:else}
							<p class="faint">
								{pick.trim().length < 2
									? 'Type a name. Nothing you add here goes into your library.'
									: searching
										? 'Searching'
										: 'Nothing by that name.'}
							</p>
						{/if}
					</section>
				{:else if adding}
					<section class="adder card" aria-label="Add from your library">
						<input
							class="input"
							placeholder="Filter your library"
							aria-label="Filter your library"
							bind:value={pick}
							use:focusName
						/>
						{#if candidates.length}
							<ul>
								{#each candidates as item (item.id)}
									<li>
										<button class="candidate" onclick={() => add(item)}>
											{#if item.poster_path}
												<img src={img(item.poster_path, 'w92')} alt="" loading="lazy" />
											{:else}
												<span class="thumb"></span>
											{/if}
											<span class="who">
												<strong>{item.name}</strong>
												<span class="faint">{year(item.release_date)}</span>
											</span>
											<Icon name="plus" size={16} />
										</button>
									</li>
								{/each}
							</ul>
						{:else}
							<p class="faint">
								{library.length
									? 'Everything that matches is already here.'
									: 'Loading your library'}
							</p>
						{/if}
					</section>
				{/if}

				{#if items.length === 0}
					{#if shelf.kind === 'smart'}
						<Empty title="Nothing matches yet" hint="Loosen the rules to let more in." art="search">
							{#if !editingRules}
								<button class="btn primary" onclick={() => (editingRules = true)}>Edit rules</button
								>
							{/if}
						</Empty>
					{:else if !adding && watchlist}
						<Empty
							art="search"
							title="Nothing on this watchlist yet"
							hint="Add anything you want to see. It stays out of your library until you start it."
						>
							<button class="btn primary" onclick={openAdding}>Add titles</button>
							<button class="btn" onclick={() => (listing = true)}>Add a list</button>
						</Empty>
					{:else if !adding}
						<Empty
							title="Nothing on this shelf yet"
							hint="Pick from your library, or use Add to shelf on any title."
						>
							<button class="btn primary" onclick={openAdding}>Add from your library</button>
							<button class="btn" onclick={() => (listing = true)}>Add a list</button>
						</Empty>
					{/if}
				{:else if editing}
					<p class="faint hint">Drag to reorder.</p>
					<ol
						class="arrange"
						use:sortable={{
							onmove: (from, to) => (items = moved(items, from, to)),
							onend: saveOrder
						}}
					>
						{#each items as item (item.id)}
							{@const src = img(item.poster_path, 'w342')}
							<li data-sort-item>
								<button class="handle" data-sort-handle aria-label="Move {item.name}">
									<span class="cover"
										>{#if src}<img {src} alt="" draggable="false" />{:else}<span class="faint"
												>{item.name}</span
											>{/if}</span
									>
									<span class="name">{item.name}</span>
								</button>
								<button
									class="remove hit"
									aria-label="Remove {item.name}"
									onclick={() => remove(item)}
								>
									<Icon name="x" size={14} />
								</button>
							</li>
						{/each}
					</ol>
				{:else}
					{#if items.length > 1}
						<div class="toolbar">
							<div class="chips sorts" role="group" aria-label="Order">
								{#each sorts as s (s.value)}
									<button
										class="chip"
										class:on={sortBy === s.value}
										aria-pressed={sortBy === s.value}
										onclick={() => sortTo(s.value)}
									>
										{s.label}
										{#if s.value === 'year' && sortBy === 'year'}
											<Icon name={oldest ? 'arrow-up' : 'arrow-down'} size={13} />
										{/if}
									</button>
								{/each}
								{#if unseenOnly || (seenCount > 0 && seenCount < items.length)}
									<button
										class="chip"
										class:on={unseenOnly}
										aria-pressed={unseenOnly}
										onclick={() => setFlag('unseen', unseenOnly ? null : '1')}
									>
										Not {seenWord} yet
									</button>
								{/if}
							</div>
							<div class="segmented views" role="group" aria-label="View">
								<button class:on={!listView} onclick={() => setFlag('view', null)}>Covers</button>
								<button class:on={listView} onclick={() => setFlag('view', 'list')}>List</button>
							</div>
						</div>
					{/if}

					{#if shown.length === 0}
						<Empty art="done" title="Nothing left to {seenWord === 'read' ? 'read' : 'see'} here">
							<button class="btn primary" onclick={() => setFlag('unseen', null)}>Show all</button>
						</Empty>
					{:else if listView}
						{#if watchlist && !adding}
							<WatchlistTally {items} {lengths} />
						{/if}
						<div class="bookcase">
							<div class="inner">
								<BookRows
									items={shown}
									{lengths}
									{watchlist}
									sheen={shelf.kind === 'smart'}
									{size}
									{named}
									{menuFor}
								/>
							</div>
						</div>
					{:else}
						<!-- Covers face out, a ledge to each row. A fixed number to a
						     row, so a row of one stands at a cover's width, never the
						     ledge's. -->
						<div class="covers" bind:clientWidth={room} style:--per={per}>
							{#each rows as row, r (r)}
								<div class="row" style:--r={Math.min(r, 8)}>
									<div class="stand">
										{#each row as item, k (item.id)}
											<FaceOut
												id={item.id}
												kind={item.kind}
												name={item.name}
												posterPath={item.poster_path}
												next={item.id === next?.id}
												seen={isSeen(item)}
												menu={menuFor(item)}
												named={named && r * per + k < 48}
												first={r === 0}
											/>
										{/each}
									</div>
									<Ledge sheen={shelf.kind === 'smart'} />
								</div>
							{/each}
						</div>
					{/if}
				{/if}
			</div>
		</div>
	{/if}
</div>

<style>
	/* Beside each other on a computer: the shelf on the left, held in view
	   while its titles scroll. */
	.shelf {
		display: grid;
		grid-template-columns: clamp(260px, 27vw, 340px) minmax(0, 1fr);
		align-items: start;
		gap: 28px clamp(28px, 4.2vw, 60px);
		/* The shelf starts 40px under the bar. */
		margin-top: 8px;
	}

	.about {
		position: sticky;
		top: calc(var(--header-h) + 24px);
		display: flex;
		flex-direction: column;
		gap: 20px;
		min-width: 0;
	}

	.titles {
		min-width: 0;
	}

	.top {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
	}

	/* A plain page's buttons: the ring at a finger's size, not the dark
	   glass of a button over a picture, which a light theme drew as grey
	   squares. */
	.tap {
		width: var(--tap);
		min-height: var(--tap);
	}

	.top-tools {
		display: flex;
		gap: 6px;
	}

	.back {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		color: var(--accent);
		font-size: 0.875rem;
		font-weight: 600;
		line-height: 17px;
		text-decoration: none;
	}

	/* The heading settles in, then what is under it. */
	.title {
		display: flex;
		flex-direction: column;
		gap: 8px;
		min-width: 0;
		animation: settle 460ms var(--spring) backwards;
	}

	.tiles,
	.next,
	.actions {
		animation: settle 460ms var(--spring) 90ms backwards;
	}

	@keyframes settle {
		from {
			opacity: 0;
			transform: translateY(10px);
		}
	}

	h1 {
		font-size: 2.25rem;
		line-height: 42px;
	}

	.facts {
		color: var(--text-dim);
		font-size: 0.8125rem;
		font-weight: 500;
		font-variant-numeric: tabular-nums;
		line-height: 1.25;
	}

	.kind {
		display: flex;
		align-items: center;
		gap: 5px;
		color: var(--text-faint);
		font-size: 0.86rem;
		line-height: 1.4;
	}

	.rename {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
	}

	.rename .input {
		width: min(320px, 70vw);
	}

	/* Three figures: how many, how many seen, how long is left. The figure
	   stands over its word; the markup keeps the word first, as a list of
	   terms asks. */
	.tiles {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 10px;
		margin: 0;
	}

	.tiles > div {
		display: flex;
		flex-direction: column-reverse;
		gap: 2px;
		min-width: 0;
		padding: 12px 14px;
		border: 1px solid var(--line);
		border-radius: 16px;
		background: var(--bg-elev);
	}

	.tiles dd {
		margin: 0;
		font-family: var(--font-display);
		font-size: 1.375rem;
		font-weight: 700;
		font-variant-numeric: tabular-nums;
		line-height: 27px;
		white-space: nowrap;
	}

	.tiles dt {
		color: var(--text-faint);
		font-size: 0.75rem;
		line-height: 15px;
	}

	/* What to watch next, and the one press that says it is seen. */
	.next {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 88px;
		padding: 9px 12px 9px 10px;
		border: 1px solid color-mix(in srgb, var(--accent) 40%, transparent);
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--accent) 16%, transparent);
	}

	.next-title {
		flex: 1;
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
		color: inherit;
		text-decoration: none;
	}

	.next-title img,
	.next-title .thumb {
		flex: none;
		width: 46px;
		height: 68px;
		border-radius: 7px;
		background: var(--bg-elev-2);
		object-fit: cover;
		box-shadow: var(--shadow-1);
	}

	.next-words {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}

	.over {
		color: var(--accent-tint);
		font-size: 0.6875rem;
		font-weight: 600;
		line-height: 13px;
		letter-spacing: 0.07em;
		text-transform: uppercase;
	}

	.next-words strong {
		overflow: hidden;
		font-size: 1rem;
		font-weight: 600;
		line-height: 19px;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.next-title:hover strong {
		color: var(--accent);
	}

	.next-words .line {
		overflow: hidden;
		color: var(--text-dim);
		font-size: 0.75rem;
		line-height: 15px;
		font-variant-numeric: tabular-nums;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.next .btn {
		flex: none;
		min-height: 40px;
		padding: 0 13px;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
		align-items: center;
		min-width: 0;
	}

	/* The shelf's own actions stand a little taller than a row's. */
	.actions .btn {
		min-height: 44px;
	}

	.actions .btn.icon {
		width: 44px;
	}

	/* ---- its titles ---- */
	.toolbar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 10px 16px;
		margin-bottom: 24px;
	}

	.sorts {
		min-width: 0;
	}

	.views {
		flex: none;
	}

	.row + .row {
		margin-top: 24px;
	}

	.row {
		animation: fill 520ms var(--spring) calc(var(--r) * 60ms) backwards;
	}

	@keyframes fill {
		from {
			opacity: 0;
			transform: translateY(14px);
		}
	}

	/* Room above and beside for a lifted cover and the next one's ring. */
	.stand {
		display: grid;
		grid-template-columns: repeat(var(--per), minmax(0, 1fr));
		align-items: end;
		gap: 20px;
		padding: 10px 12px 0;
	}

	.hint {
		font-size: 0.82rem;
		margin-bottom: 12px;
	}

	.arrange {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(var(--poster-min), 1fr));
		gap: var(--gap);
	}

	.arrange li {
		position: relative;
	}

	.handle {
		display: block;
		width: 100%;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		text-align: inherit;
		border-radius: var(--radius-sm);
	}

	.cover {
		display: grid;
		place-items: center;
		aspect-ratio: 2 / 3;
		border-radius: var(--radius-sm);
		overflow: hidden;
		background: var(--bg-elev-2);
		border: 1px solid var(--line);
		font-size: 0.8rem;
		text-align: center;
		padding: 0;
	}

	.cover img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		display: block;
		user-select: none;
	}

	.name {
		display: block;
		margin-top: 6px;
		font-size: 0.82rem;
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.arrange :global([data-dragging] .cover) {
		box-shadow:
			0 0 0 2px var(--accent),
			var(--shadow-3);
	}

	.remove {
		position: absolute;
		top: -8px;
		right: -8px;
		width: 30px;
		height: 30px;
		display: grid;
		place-items: center;
		border-radius: 50%;
		border: 1px solid var(--line-strong);
		background: var(--bg-elev);
		color: var(--text);
		cursor: pointer;
		box-shadow: var(--shadow-2);
	}

	.remove:hover {
		border-color: var(--bad);
		color: var(--bad);
	}

	.adder {
		padding: 14px;
		margin-bottom: 22px;
		display: flex;
		flex-direction: column;
		gap: 10px;
	}

	.adder ul {
		list-style: none;
		margin: 0;
		padding: 0;
		max-height: 340px;
		overflow-y: auto;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.candidate {
		display: flex;
		align-items: center;
		gap: 12px;
		width: 100%;
		min-height: 48px;
		padding: 6px 10px;
		border: 0;
		border-radius: var(--radius-sm);
		background: none;
		color: var(--text);
		text-align: left;
		cursor: pointer;
	}

	.candidate:hover:not(:disabled) {
		background: var(--bg-hover);
	}

	.candidate:disabled {
		cursor: default;
		color: var(--text-faint);
	}

	.candidate img,
	.candidate .thumb {
		width: 28px;
		aspect-ratio: 2 / 3;
		border-radius: 4px;
		object-fit: cover;
		background: var(--bg-elev-2);
		flex: none;
	}

	.candidate .who {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 0;
		font-size: 0.88rem;
	}

	.candidate .who .faint {
		font-size: 0.76rem;
	}

	.adder p {
		font-size: 0.86rem;
		padding: 4px 2px;
	}

	/* The list: the planks the shelf's titles stand on with their names
	   (`.bookcase` in app.css). Inside it, the shelves run wall to wall. */
	.inner {
		--case-pad: 30px;
		overflow: hidden;
		padding: 0 var(--case-pad) 6px;
	}

	/* A phone: one column, the shelf's actions at its top, the orders in one
	   row that scrolls, three covers to a ledge. */
	@media (max-width: 760px) {
		.shelf {
			grid-template-columns: minmax(0, 1fr);
			gap: 18px;
		}

		.shelf {
			margin-top: 0;
		}

		.about {
			position: static;
			gap: 16px;
		}

		/* The way back and the shelf's tools: dark glass squares at the top. */
		.top {
			margin: -6px -4px 0;
		}

		.title {
			gap: 6px;
		}

		h1 {
			font-size: 1.75rem;
			line-height: 34px;
		}

		.next {
			min-height: 84px;
		}

		.next-title img,
		.next-title .thumb {
			width: 44px;
			height: 64px;
		}

		.next .btn {
			min-height: 44px;
			padding: 0 15px;
		}

		.toolbar {
			margin: 0 calc(var(--page-pad) * -1) 8px;
			padding: 0 var(--page-pad);
			overflow-x: auto;
			scrollbar-width: none;
		}

		.toolbar::-webkit-scrollbar {
			display: none;
		}

		.sorts {
			flex: none;
			flex-wrap: nowrap;
		}

		.stand {
			gap: 16px;
			padding: 8px 6px 0;
			--face-name: 0.6875rem;
		}

		.row + .row {
			margin-top: 8px;
		}

		.inner {
			--case-pad: 12px;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.title,
		.tiles,
		.next,
		.actions,
		.row {
			animation: none;
		}
	}
</style>
