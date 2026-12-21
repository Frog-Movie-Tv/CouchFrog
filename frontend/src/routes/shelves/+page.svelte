<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { untrack } from 'svelte';
	import { flip } from 'svelte/animate';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { address, keepInAddress } from '#lib/address';
	import { api } from '#lib/api';
	import { keepShelves, lastShelves } from '#lib/bookcase';
	import { shown, timeLeft, titlesOn, type ShelfFilter } from '#lib/books';
	import Empty from '#lib/components/Empty.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import LibrarySwitch from '#lib/components/LibrarySwitch.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import NewShelf from '#lib/components/NewShelf.svelte';
	import ShelfCard from '#lib/components/ShelfCard.svelte';
	import ShelfRow from '#lib/components/ShelfRow.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { failure, type Failure } from '#lib/failure';
	import { plural } from '#lib/format';
	import { shelfMenu } from '#lib/menus';
	import { session } from '#lib/session.svelte';
	import { moved, sortable } from '#lib/sortable';
	import { toasts } from '#lib/toast.svelte';
	import type { Shelf } from '#lib/types';
	import { uniqueBy } from '#lib/unique';

	// The last answer draws at once, so Back from a shelf lands on the
	// bookcase it left and the zoom has somewhere to go.
	let shelves = $state<Shelf[]>(lastShelves() ?? []);
	let loading = $state(lastShelves() === null);
	let failed = $state<Failure | null>(null);
	// Home's "New shelf" tile lands here with ?new=1.
	let creating = $state(page.url.searchParams.has('new'));
	let arranging = $state(false);

	const FILTERS: { value: ShelfFilter; label: string }[] = [
		{ value: 'all', label: 'All' },
		{ value: 'watchlist', label: 'Watchlists' },
		{ value: 'manual', label: 'Hand-picked' },
		{ value: 'smart', label: 'Smart' }
	];

	// Which shelves show lives in the address, so Back from a shelf comes
	// back to the same view.
	const asked = $derived(address().searchParams);
	const filter = $derived(
		(FILTERS.find((f) => f.value === asked.get('show'))?.value ?? 'all') as ShelfFilter
	);

	function view(next: { show?: ShelfFilter }) {
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- built and read here, never state
		const params = new URLSearchParams(untrack(() => address().search));
		for (const [key, value] of Object.entries(next)) {
			if (!value || value === 'all') params.delete(key);
			else params.set(key, value);
		}
		const search = params.size ? `?${params}` : '';
		keepInAddress(`/shelves${search}`);
	}

	const counts = $derived.by(() => {
		const n: Record<ShelfFilter, number> = {
			all: shelves.length,
			watchlist: 0,
			manual: 0,
			smart: 0
		};
		for (const s of shelves) n[s.kind]++;
		return n;
	});
	/** Arranging is every shelf. */
	const visible = $derived(arranging ? shelves : shelves.filter((s) => shown(s, filter)));
	const toGo = $derived(
		shelves.filter((s) => s.kind === 'watchlist').reduce((n, s) => n + (s.minutes?.left ?? 0), 0)
	);
	/** The one quiet line under the heading: only what the answer can say for sure. */
	const summary = $derived.by(() => {
		const titles = titlesOn(shelves);
		return [
			plural(shelves.length, 'shelf', 'shelves'),
			titles ? plural(titles, 'title') : '',
			toGo > 0 ? `${timeLeft(toGo)} left on your watchlists` : ''
		]
			.filter(Boolean)
			.join(' · ');
	});

	// A phone draws each shelf as a card that opens it; anything wider as a
	// row, its covers links of their own. The tab bar's breakpoint.
	const narrow = typeof matchMedia === 'function' ? matchMedia('(max-width: 760px)') : null;
	let phone = $state(narrow?.matches ?? false);
	$effect(() => {
		if (!narrow) return;
		const changed = () => (phone = narrow.matches);
		narrow.addEventListener('change', changed);
		return () => narrow.removeEventListener('change', changed);
	});

	$effect(() => {
		if (session.authenticated) load();
	});

	function load() {
		failed = null;
		void api
			.shelves()
			.then((r) => {
				shelves = uniqueBy(r.shelves, (s) => s.id);
				keepShelves(shelves);
			})
			.catch((e) => {
				if (!shelves.length)
					failed = failure(e, { title: 'Could not load shelves', hint: 'Try again in a minute.' });
			})
			.finally(() => (loading = false));
	}

	function arrange() {
		if (!arranging && filter !== 'all') view({ show: 'all' });
		arranging = !arranging;
		if (!arranging) toasts.push('Order saved');
	}

	async function saveOrder() {
		keepShelves(shelves);
		try {
			await api.reorderShelves(shelves.map((s) => s.id));
		} catch (e) {
			toasts.error(e);
		}
	}

	async function created(shelf: Shelf) {
		creating = false;
		await goto(`/shelves/${shelf.id}${shelf.kind === 'smart' ? '?edit=1' : ''}`);
	}

	/** Shelves sliding to their places as the view changes; arranging slides its own. */
	const slide = $derived({ duration: arranging ? 0 : 560, easing: settle });
	function settle(t: number) {
		// A little past, then back: the shelf lands.
		const s = 1.15;
		return 1 + (s + 1) * (t - 1) ** 3 + s * (t - 1) ** 2;
	}

	/** A shelf filtered out leaves the flow at once, so the rest slide up while it fades. */
	function leave(node: HTMLElement) {
		const { offsetTop: top, offsetLeft: left, offsetWidth: width } = node;
		Object.assign(node.style, {
			position: 'absolute',
			top: `${top}px`,
			left: `${left}px`,
			width: `${width}px`
		});
		return {
			duration: 300,
			css: (t: number, u: number) =>
				`opacity: ${t}; transform: scale(${0.96 + 0.04 * t}); filter: blur(${u * 6}px)`
		};
	}

	function rise(_node: Element, { delay = 0 } = {}) {
		return {
			delay,
			duration: 420,
			css: (t: number, u: number) =>
				`opacity: ${t}; transform: translateY(${u * 22}px) scale(${0.97 + 0.03 * t}); filter: blur(${u * 6}px)`
		};
	}
</script>

<svelte:head>
	<title>{pageTitle('Shelves')}</title>
</svelte:head>

<div class="page">
	<div class="page-head">
		<div class="lead">
			<LibrarySwitch at="shelves" />
			{#if shelves.length}<p class="sub">{summary}</p>{/if}
		</div>
		<!-- With no shelf yet the page's own invitation is the one button. -->
		{#if loading || failed || shelves.length > 0}
			<div class="tools">
				{#if shelves.length > 1}
					<div
						class="chips filters"
						class:off={arranging}
						inert={arranging}
						role="group"
						aria-label="Show"
					>
						{#each FILTERS as f (f.value)}
							{#if f.value === 'all' || counts[f.value]}
								<button
									class="chip"
									class:on={filter === f.value}
									aria-pressed={filter === f.value}
									onclick={() => view({ show: f.value })}
								>
									{f.label}
									{#if f.value === 'all'}<span class="n">{counts.all}</span>{/if}
								</button>
							{/if}
						{/each}
					</div>
					<button
						class="btn square"
						class:ghost={!arranging}
						class:primary={arranging}
						aria-label={arranging ? 'Done' : 'Arrange'}
						onclick={arrange}
					>
						<Icon name={arranging ? 'check' : 'grip'} size={16} />
						<span class="word">{arranging ? 'Done' : 'Arrange'}</span>
					</button>
				{/if}
				{#if !arranging}
					<button
						class="btn primary square"
						aria-label="New shelf"
						onclick={() => (creating = true)}
					>
						<Icon name="plus" size={18} /> <span class="word">New shelf</span>
					</button>
				{/if}
			</div>
		{/if}
	</div>

	{#if loading}
		<Spinner label="Loading shelves" />
	{:else if failed}
		<LoadFailed {failed} onretry={load} />
	{:else if shelves.length === 0}
		<Empty title="No shelves yet" hint="Group titles your way, by hand or by rules.">
			<button class="btn primary" onclick={() => (creating = true)}>New shelf</button>
		</Empty>
	{:else}
		<ol
			class="case"
			class:arranging
			use:sortable={{
				onmove: (from, to) => (shelves = moved(shelves, from, to)),
				onend: saveOrder
			}}
		>
			{#each visible as shelf, i (shelf.id)}
				<li data-sort-item animate:flip={slide} in:rise={{ delay: 120 + i * 40 }} out:leave>
					{#snippet grip()}
						{#if arranging}
							<button class="grip" data-sort-handle aria-label="Move {shelf.name}">
								<Icon name="grip" size={16} />
							</button>
						{/if}
					{/snippet}
					{#if phone}
						<ShelfCard
							{shelf}
							index={i}
							places={5}
							ahead
							link={!arranging}
							menu={shelfMenu(shelf, load)}
						>
							{@render grip()}
						</ShelfCard>
					{:else}
						<ShelfRow {shelf} index={i} link={!arranging} menu={shelfMenu(shelf, load)}>
							{@render grip()}
						</ShelfRow>
					{/if}
				</li>
			{/each}
			{#if visible.length === 0}
				<li class="none">
					<p class="faint">
						No {FILTERS.find((f) => f.value === filter)?.label.toLowerCase()} yet.
					</p>
				</li>
			{/if}
		</ol>
	{/if}
</div>

{#if creating}
	<NewShelf oncreated={created} onclose={() => (creating = false)} />
{/if}

<style>
	.lead {
		min-width: 0;
	}

	/* Which shelves show, then the page's two actions. */
	.tools {
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
	}

	/* The page's own actions stand a little taller than a row's. */
	.tools .btn {
		min-height: 44px;
	}

	.tools .btn.primary {
		padding: 0 23px;
	}

	/* The heading's row starts 40px under the bar. */
	@media (min-width: 761px) {
		.page-head {
			margin-top: 8px;
		}
	}

	.filters {
		flex-wrap: nowrap;
		min-width: 0;
		transition: opacity 300ms var(--ease);
	}

	.filters.off {
		opacity: 0.35;
	}

	.n {
		font-variant-numeric: tabular-nums;
	}

	/* Each shelf floats on its own ledge, with room between them. */
	.case {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.case > li {
		position: relative;
		/* A long name must not set the shelf's width. */
		min-width: 0;
	}

	.case > li + li {
		margin-top: 26px;
	}

	.case.arranging > li + li {
		margin-top: 18px;
	}

	.none {
		padding: 40px 0 10px;
		text-align: center;
	}

	.grip {
		flex: none;
		display: grid;
		place-items: center;
		width: 30px;
		height: 30px;
		padding: 0;
		border: 0;
		border-radius: 8px;
		background: var(--bg-elev-2);
		color: var(--text-dim);
		cursor: grab;
		touch-action: none;
	}

	.grip:active {
		cursor: grabbing;
	}

	/* The shelf being moved lifts off the case. */
	.case :global([data-dragging]) {
		z-index: 10;
		filter: drop-shadow(0 30px 40px rgb(0 0 0 / 0.55));
	}

	/* A phone: the heading, then one row of the chips with the two actions as
	   squares at its end, then a card per shelf. */
	@media (max-width: 760px) {
		.page-head {
			margin-bottom: 14px;
		}

		.page-head .sub {
			display: none;
		}

		.tools {
			flex: 1 1 100%;
			gap: 8px;
		}

		/* The chips scroll under the squares when there are many kinds. */
		.filters {
			flex: 1;
			overflow-x: auto;
			scrollbar-width: none;
		}

		.filters::-webkit-scrollbar {
			display: none;
		}

		.filters .chip {
			flex: none;
		}

		.tools:not(:has(.filters)) {
			justify-content: flex-end;
		}

		.tools .square {
			flex: none;
			padding-inline: 0;
		}

		.square .word {
			display: none;
		}

		.case > li + li {
			margin-top: 14px;
		}
	}
</style>
