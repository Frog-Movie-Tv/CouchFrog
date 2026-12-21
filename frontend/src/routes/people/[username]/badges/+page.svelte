<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { address, keepInAddress } from '#lib/address';
	import { api } from '#lib/api';
	import {
		DIFFICULTY,
		GROUPS,
		SORTS,
		cards as toCards,
		climbed,
		fromAddress,
		grouped,
		narrow,
		share,
		sorted,
		toAddress,
		type BadgeCard,
		type Show,
		type Sort
	} from '#lib/badge-board';
	import { topSteps } from '#lib/badge-ladder';
	import BadgeDetail from '#lib/components/BadgeDetail.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import ProfileShell from '#lib/components/ProfileShell.svelte';
	import Select from '#lib/components/Select.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { prettyDate } from '#lib/format';
	import { moved, sortable } from '#lib/sortable';
	import { toasts } from '#lib/toast.svelte';
	import type { BadgeBoard, BadgeGroup, HeldBadge } from '#lib/types';
	import { uniqueBy } from '#lib/unique';

	const username = $derived(page.params.username ?? '');
	let board = $state<BadgeBoard | null>(null);
	let failed = $state(false);

	const first = fromAddress(address().searchParams);
	let show = $state<Show>(first.show);
	let sort = $state<Sort>(first.sort);
	let group = $state<BadgeGroup | 'all'>(first.group);
	let query = $state(first.query);
	let openId = $state<number | null>(null);

	async function load(name: string) {
		try {
			const b = await api.profileBadges(name);
			if (name !== username) return;
			board = {
				...b,
				earned: uniqueBy(b.earned, (x) => x.id),
				locked: uniqueBy(b.locked, (x) => x.id)
			};
		} catch {
			if (name === username) failed = true;
		}
	}

	$effect(() => {
		const name = username;
		board = null;
		failed = false;
		openId = null;
		void load(name);
	});

	// The choices live in the address, so Back comes back to them.
	$effect(() => {
		const wanted = toAddress({ show, sort, group, query });
		const timer = setTimeout(
			() => {
				if (wanted !== untrack(() => address().search)) {
					keepInAddress(
						`${untrack(() => address().pathname)}${wanted}`,
						untrack(() => page.state)
					);
				}
			},
			query ? 300 : 0
		);
		return () => clearTimeout(timer);
	});

	const all = $derived(board ? toCards(board) : []);
	const accounts = $derived(board?.accounts ?? 0);
	/* One card a ladder, at its highest step; the steps are in its detail. */
	const listed = $derived(climbed(all));
	const heldCount = $derived(listed.filter((c) => c.earned).length);
	const shown = $derived(sorted(narrow(listed, { show, group, query }), sort));
	const sections = $derived(
		sort === 'kind' ? grouped(shown) : [{ id: 'all', label: '', about: '', cards: shown }]
	);
	const open = $derived(all.find((c) => c.id === openId) ?? null);
	const ladderOf = (c: BadgeCard) =>
		c.ladder
			? all.filter((x) => x.ladder === c.ladder).sort((a, b) => (a.step ?? 0) - (b.step ?? 0))
			: [];

	const groupOptions = [
		{ value: 'all', label: 'Every kind' },
		...GROUPS.map((g) => ({ value: g.id, label: g.label }))
	];
	const count = (n: number) => n.toLocaleString();
	const day = (d: string) => prettyDate(`${d}T12:00:00`);

	/* Your own: what you chose to wear beside your name, in your order, which
	   is the order of `board.earned`. Everyone sees every badge you hold here;
	   the choice is only what sits beside your name. */
	const held = $derived(board?.earned ?? []);
	const beside = $derived(topSteps(held.filter((b) => b.shown)));
	const tops = $derived(new Set(topSteps(held).map((b) => b.id)));

	async function arrange(order: HeldBadge[]) {
		if (!board) return;
		board.earned = order;
		try {
			await api.arrangeBadges(order.map((b) => ({ id: b.id, shown: b.shown })));
		} catch (e) {
			toasts.error(e);
			await load(username);
		}
	}

	/** Chosen goes to the front, so it shows beside your name at once. */
	function setPinned(id: number, value: boolean) {
		const it = held.find((b) => b.id === id);
		if (!it) return;
		if (value) void arrange([{ ...it, shown: true }, ...held.filter((b) => b.id !== id)]);
		else void arrange(held.map((b) => (b.id === id ? { ...b, shown: false } : b)));
	}

	// Follows what is chosen, and moves under a drag until it is saved.
	let besideOrder = $derived(beside);
	/** Past the first three, worn but one tap away: folded until asked for. */
	let besideAll = $state(false);

	function saveBeside() {
		const ids = new Set(besideOrder.map((b) => b.id));
		void arrange([...besideOrder, ...held.filter((b) => !ids.has(b.id))]);
	}
</script>

<ProfileShell tab="badges" bare>
	{#snippet children(profile)}
		{@const base = `/people/${encodeURIComponent(profile.username)}`}
		{@const name = profile.display_name || profile.username}
		<PhoneHead title="Badges" back={base} />
		<a class="back" href={base}><Icon name="chevron-left" size={15} /> {name}</a>
		<h1>Badges</h1>
		{#if board}
			<p class="sub">{count(heldCount)} held · {count(listed.length - heldCount)} still to come</p>
		{/if}

		{#if failed}
			<Empty art="failed" title="Badges could not be loaded" hint="The server did not answer.">
				<button
					class="btn primary"
					onclick={() => {
						failed = false;
						void load(username);
					}}>Try again</button
				>
			</Empty>
		{:else if board === null}
			<Spinner label="Loading badges" />
		{:else}
			{#if profile.me && held.length}
				<section class="beside card" aria-labelledby="beside-title">
					<div class="beside-text">
						<strong id="beside-title">Beside your name</strong>
						<span class="faint">
							{beside.length
								? 'Drag to change the order. Open a badge to add it.'
								: 'Open a badge you hold to wear it here.'}
						</span>
					</div>
					<ol
						class="slots"
						use:sortable={{
							onmove: (from, to) => (besideOrder = moved(besideOrder, from, to)),
							onend: saveBeside
						}}
					>
						{#each besideOrder as b, i (b.id)}
							<li data-sort-item class:extra={i >= 3} hidden={i >= 3 && !besideAll}>
								<button
									class="slot"
									data-sort-handle
									aria-label="{b.name}: drag or use the arrow keys to move it"
									title={b.name}
								>
									<img src={b.small} alt="" width="44" height="44" />
								</button>
								<button
									class="unpin"
									aria-label="Take {b.name} from beside your name"
									onclick={() => setPinned(b.id, false)}
								>
									<Icon name="x" size={12} />
								</button>
							</li>
						{/each}
						{#each Array(Math.max(0, 3 - besideOrder.length)) as _, i (i)}
							<li class="empty" aria-hidden="true"></li>
						{/each}
						{#if besideOrder.length > 3}
							<li class="fold">
								<button
									class="slot more"
									aria-expanded={besideAll}
									onclick={() => (besideAll = !besideAll)}
									>{besideAll ? 'Less' : `+${besideOrder.length - 3}`}</button
								>
							</li>
						{/if}
					</ol>
				</section>
			{/if}

			<div class="tools">
				<div class="chips" role="group" aria-label="Show">
					<button class="chip" class:on={show === 'all'} onclick={() => (show = 'all')}
						>All {count(listed.length)}</button
					>
					<button class="chip" class:on={show === 'earned'} onclick={() => (show = 'earned')}
						>Held {count(heldCount)}</button
					>
					<button class="chip" class:on={show === 'locked'} onclick={() => (show = 'locked')}
						>To come {count(listed.length - heldCount)}</button
					>
				</div>
				<div class="right">
					<div class="searchbar">
						<Icon name="search" size={16} />
						<input
							bind:value={query}
							type="search"
							placeholder="Search badges"
							aria-label="Search badges"
							autocomplete="off"
							spellcheck="false"
							enterkeyhint="search"
						/>
					</div>
					<Select
						label="Kind"
						value={group}
						options={groupOptions}
						onchange={(v) => (group = v as BadgeGroup | 'all')}
					/>
					<Select
						label="Sort"
						value={sort}
						options={SORTS.filter((s) => !s.own || profile.me)}
						onchange={(v) => (sort = v as Sort)}
					/>
				</div>
			</div>

			{#if !shown.length}
				<p class="faint none">
					{query
						? `No badge matches “${query}”.`
						: show === 'earned'
							? profile.me
								? 'Your first one is not far off.'
								: 'None yet.'
							: 'Every badge earned.'}
				</p>
			{/if}

			{#each sections as section (section.id)}
				<section class="group" aria-label={section.label || 'Badges'}>
					{#if section.label}
						<header>
							<h2>{section.label} <span class="faint">{count(section.cards.length)}</span></h2>
							<p class="faint">{section.about}</p>
						</header>
					{/if}
					<ul class="grid">
						{#each section.cards as c, i (c.id)}
							<li style="--i: {Math.min(i, 18)}">
								<button class="badge-card" class:locked={!c.earned} onclick={() => (openId = c.id)}>
									<img src={c.small} alt="" width="72" height="72" loading="lazy" />
									<strong>{c.name}</strong>
									{#if c.earned && c.ahead?.progress}
										{@const next = c.ahead.progress}
										<span
											class="meter"
											title="Next: {c.ahead.name}"
											role="progressbar"
											aria-label="On to {c.ahead.name}: {count(next.have)} of {count(next.need)}"
											aria-valuemin={0}
											aria-valuemax={next.need}
											aria-valuenow={next.have}
										>
											<span style:width="{Math.min(1, next.have / Math.max(1, next.need)) * 100}%"
											></span>
										</span>
										<span class="small">Step {(c.step ?? 0) + 1} of {c.steps}</span>
									{:else if c.earned && c.held}
										<span class="small"
											>Held since {c.held.earned_on
												? day(c.held.earned_on)
												: prettyDate(c.held.awarded_at)}</span
										>
									{:else if c.progress}
										<span
											class="meter"
											role="progressbar"
											aria-label="{c.name}: {count(c.progress.have)} of {count(c.progress.need)}"
											aria-valuemin={0}
											aria-valuemax={c.progress.need}
											aria-valuenow={c.progress.have}
										>
											<span style:width="{share(c) * 100}%"></span>
										</span>
										<span class="small">{count(c.progress.have)} of {count(c.progress.need)}</span>
									{:else if c.description}
										<span class="small">{c.description}</span>
									{/if}
									{#if c.difficulty}
										<span class="level d{c.difficulty}">{DIFFICULTY[c.difficulty - 1]}</span>
									{/if}
								</button>
							</li>
						{/each}
					</ul>
				</section>
			{/each}

			{#if open}
				<BadgeDetail
					card={open}
					ladder={ladderOf(open)}
					{accounts}
					own={profile.me}
					pinnable={tops.has(open.id)}
					pinned={beside.some((b) => b.id === open?.id)}
					onpick={(c) => (openId = c.id)}
					onclose={() => (openId = null)}
					onpin={(c, v) => setPinned(c.id, v)}
				/>
			{/if}
		{/if}
	{/snippet}
</ProfileShell>

<style>
	.back {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		margin-bottom: 14px;
		font-size: 0.875rem;
		font-weight: 600;
		color: var(--accent-tint);
		text-decoration: none;
	}

	h1 {
		font-size: 2.5rem;
		font-weight: 700;
		line-height: 1.15;
	}

	.sub {
		margin: 12px 0 16px;
		font-size: 0.9375rem;
		color: var(--text-dim);
	}

	.meter {
		display: block;
		align-self: stretch;
		height: 5px;
		border-radius: 999px;
		background: var(--seg-on);
		overflow: hidden;
	}

	.meter > span {
		display: block;
		height: 100%;
		border-radius: inherit;
		background: var(--accent);
		transition: width 600ms var(--ease);
	}

	.beside {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		padding: 14px 20px;
		margin-bottom: 12px;
	}

	.beside-text {
		display: grid;
		gap: 2px;
		min-width: 0;
	}

	.beside-text .faint {
		font-size: 0.84rem;
	}

	.slots {
		list-style: none;
		margin: 0;
		padding: 4px 0 0;
		display: flex;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: 10px;
		max-width: 60%;
	}

	/* Past the first three: one tap away beside the name, so drawn quieter. */
	.slots li.extra .slot {
		opacity: 0.7;
	}

	.slots li {
		position: relative;
		width: 52px;
		height: 52px;
	}

	.slots li:global([data-dragging]) .slot {
		border-color: var(--accent);
	}

	.slot {
		width: 52px;
		height: 52px;
		display: grid;
		place-items: center;
		padding: 0;
		border: 1px solid var(--line);
		border-radius: 50%;
		background: var(--bg-elev);
		cursor: grab;
		touch-action: none;
	}

	.slot.more {
		cursor: pointer;
		color: var(--text-dim);
		font: inherit;
		font-size: 0.8rem;
		font-weight: 650;
	}

	.slot:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	.unpin {
		position: absolute;
		top: -4px;
		right: -4px;
		width: 20px;
		height: 20px;
		display: grid;
		place-items: center;
		padding: 0;
		border: 1px solid var(--line-strong);
		border-radius: 50%;
		background: var(--bg-float);
		color: var(--text-dim);
		cursor: pointer;
	}

	.empty {
		border: 1px dashed var(--line-strong);
		border-radius: 50%;
	}

	.tools {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		margin-bottom: 16px;
	}

	.chips,
	.right {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
	}

	.right {
		gap: 10px;
	}

	.searchbar {
		display: flex;
		align-items: center;
		gap: 8px;
		width: 220px;
		height: 38px;
		padding: 0 12px;
		background: var(--bg-elev-2);
		border: 1px solid transparent;
		border-radius: var(--radius-btn);
		color: var(--text-faint);
	}

	.searchbar:focus-within {
		border-color: var(--accent);
	}

	.searchbar input {
		flex: 1;
		min-width: 0;
		background: none;
		border: none;
		outline: none;
		color: var(--text);
		font: inherit;
		font-size: 0.8125rem;
	}

	.none {
		margin: 16px 0 0;
	}

	.group header {
		margin: 26px 0 10px;
	}

	.group h2 {
		margin: 0;
	}

	.group h2 .faint {
		font-weight: 500;
		margin-left: 4px;
	}

	.group header p {
		margin: 2px 0 0;
		font-size: 0.85rem;
	}

	.grid {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
		align-items: start;
		gap: 16px;
	}

	.grid li {
		animation: card-in 380ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
		animation-delay: calc(var(--i) * 18ms);
	}

	@keyframes card-in {
		from {
			opacity: 0;
			transform: translateY(8px);
		}
	}

	.badge-card {
		width: 100%;
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 8px;
		padding: 14px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
		color: var(--text);
		font: inherit;
		text-align: center;
		cursor: pointer;
		transition:
			border-color var(--fast) var(--ease),
			transform var(--fast) var(--ease);
	}

	.badge-card:hover {
		border-color: var(--line-strong);
		transform: translateY(-2px);
	}

	.badge-card:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	.badge-card > img {
		width: 72px;
		height: 72px;
	}

	.badge-card strong {
		font-size: 0.875rem;
		font-weight: 600;
		line-height: 1.2;
	}

	.locked > img {
		filter: grayscale(1);
		opacity: 0.45;
	}

	.locked strong {
		color: var(--text-dim);
	}

	.small {
		font-size: 0.75rem;
		color: var(--text-faint);
	}

	.level {
		font-size: 0.6875rem;
		font-weight: 600;
		color: var(--text-faint);
	}

	@media (max-width: 760px) {
		.back,
		h1 {
			display: none;
		}

		.sub {
			margin: 0 0 14px;
			font-size: 0.8125rem;
		}

		.grid {
			grid-template-columns: repeat(2, minmax(0, 1fr));
			gap: 14px;
		}

		.badge-card > img {
			width: 64px;
			height: 64px;
		}

		.right,
		.searchbar {
			width: 100%;
		}

		.beside {
			padding: 12px 16px;
			flex-direction: column;
			align-items: stretch;
		}

		.slots {
			max-width: none;
			justify-content: flex-start;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.grid li {
			animation: none;
		}

		.badge-card,
		.badge-card:hover {
			transform: none;
		}
	}
</style>
