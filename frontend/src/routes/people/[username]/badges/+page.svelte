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
		highlights,
		narrow,
		secret,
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
	const total = $derived(Math.max(0, (board?.total ?? 0) - secret(all)));
	const earnedCount = $derived(all.filter((c) => c.earned).length);
	const percent = $derived(total ? Math.round((earnedCount / total) * 100) : 0);
	/* One card a ladder, at its highest step; the steps are in its detail. */
	const listed = $derived(climbed(all));
	const shown = $derived(sorted(narrow(listed, { show, group, query }), sort));
	const sections = $derived(
		sort === 'kind' ? grouped(shown) : [{ id: 'all', label: '', about: '', cards: shown }]
	);
	const best = $derived(highlights(all));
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

<ProfileShell tab="badges">
	{#snippet children(profile)}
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
			<section class="summary card" aria-label="Badges earned">
				<div class="tally">
					<p>
						<strong>{count(earnedCount)}</strong>
						<span class="dim">of {count(total)} earned</span>
					</p>
					<div
						class="meter"
						role="progressbar"
						aria-label="Badges earned"
						aria-valuemin={0}
						aria-valuemax={total}
						aria-valuenow={earnedCount}
					>
						<span style:width="{percent}%"></span>
					</div>
					<span class="faint percent">{percent}% of everything there is</span>
				</div>
				{#if best.newest}
					{@const c = best.newest}
					<button class="pick" onclick={() => (openId = c.id)}>
						<img src={c.small} alt="" width="48" height="48" />
						<span>
							<span class="faint">Newest</span>
							<strong>{c.name}</strong>
							{#if c.day}<span class="faint">{day(c.day)}</span>{/if}
						</span>
					</button>
				{/if}
				{#if profile.me && best.next}
					{@const c = best.next}
					<button class="pick" onclick={() => (openId = c.id)}>
						<img class="grey" src={c.small} alt="" width="48" height="48" />
						<span>
							<span class="faint">Next up</span>
							<strong>{c.name}</strong>
							{#if c.progress}<span class="faint"
									>{count(c.progress.have)} of {count(c.progress.need)}</span
								>{/if}
						</span>
					</button>
				{/if}
			</section>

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
				<div class="searchbar">
					<Icon name="search" size={17} />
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
				<div class="segmented" role="group" aria-label="Show">
					<button class:on={show === 'all'} onclick={() => (show = 'all')}>All</button>
					<button class:on={show === 'earned'} onclick={() => (show = 'earned')}>Earned</button>
					<button class:on={show === 'locked'} onclick={() => (show = 'locked')}
						>Still to earn</button
					>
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
									<img src={c.small} alt="" width="56" height="56" loading="lazy" />
									<span class="names">
										<strong>{c.name}</strong>
										{#if c.description}<span class="about">{c.description}</span>{/if}
										<span class="foot">
											{#if c.earned && c.ahead?.progress}
												{@const next = c.ahead.progress}
												<span class="progress" title="Next: {c.ahead.name}">
													<span class="step">Step {(c.step ?? 0) + 1} of {c.steps}</span>
													<span
														class="meter small"
														role="progressbar"
														aria-label="On to {c.ahead.name}: {count(next.have)} of {count(
															next.need
														)}"
														aria-valuemin={0}
														aria-valuemax={next.need}
														aria-valuenow={next.have}
													>
														<span
															style:width="{Math.min(1, next.have / Math.max(1, next.need)) * 100}%"
														></span>
													</span>
												</span>
											{:else if c.earned && c.held}
												<span class="when"
													><Icon name="check" size={12} />
													{c.held.earned_on
														? day(c.held.earned_on)
														: prettyDate(c.held.awarded_at)}</span
												>
											{:else if c.progress}
												<span class="progress">
													<span
														class="meter small"
														role="progressbar"
														aria-label="{c.name}: {count(c.progress.have)} of {count(
															c.progress.need
														)}"
														aria-valuemin={0}
														aria-valuemax={c.progress.need}
														aria-valuenow={c.progress.have}
													>
														<span style:width="{share(c) * 100}%"></span>
													</span>
													<span class="numbers"
														>{count(c.progress.have)} / {count(c.progress.need)}</span
													>
												</span>
											{/if}
											{#if c.difficulty}
												<span class="level d{c.difficulty}">{DIFFICULTY[c.difficulty - 1]}</span>
											{/if}
										</span>
									</span>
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
	.summary {
		display: grid;
		grid-template-columns: minmax(0, 1.4fr) repeat(2, minmax(0, 1fr));
		align-items: center;
		gap: 16px;
		padding: 18px 20px;
		margin-bottom: 12px;
	}

	.tally {
		display: grid;
		gap: 8px;
	}

	.tally p {
		margin: 0;
		display: flex;
		align-items: baseline;
		gap: 6px;
	}

	.tally strong {
		font-family: var(--font-display);
		font-size: 1.8rem;
		font-weight: 700;
		font-variant-numeric: tabular-nums;
	}

	.dim {
		color: var(--text-dim);
	}

	.percent {
		font-size: 0.8rem;
	}

	.pick {
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
		padding: 10px 12px;
		border: 1px solid var(--line);
		border-radius: var(--radius-sm);
		background: var(--bg-elev);
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
		transition:
			border-color var(--fast) var(--ease),
			transform var(--fast) var(--ease);
	}

	.pick:hover {
		border-color: var(--line-strong);
		transform: translateY(-1px);
	}

	.pick > span {
		display: grid;
		min-width: 0;
		font-size: 0.85rem;
	}

	.pick strong {
		font-size: 0.95rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.grey {
		filter: grayscale(1);
		opacity: 0.55;
	}

	.meter {
		display: block;
		height: 8px;
		border-radius: 999px;
		background: var(--bg-elev-2);
		overflow: hidden;
	}

	.meter > span {
		display: block;
		height: 100%;
		border-radius: inherit;
		background: var(--accent);
		transition: width 600ms var(--ease);
	}

	.meter.small {
		height: 5px;
		flex: 1;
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
		gap: 10px;
		margin: 4px 0 8px;
	}

	.searchbar {
		flex: 1 1 220px;
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 0 14px;
		background: var(--bg-elev);
		border: 1px solid var(--line-strong);
		border-radius: var(--radius-pill);
		color: var(--text-faint);
		transition: border-color var(--fast) var(--ease);
	}

	.searchbar:focus-within {
		border-color: var(--accent);
	}

	.searchbar input {
		flex: 1;
		min-width: 0;
		padding: 9px 0;
		background: none;
		border: none;
		outline: none;
		color: var(--text);
		font: inherit;
	}

	.none {
		margin: 16px 0 0;
	}

	.group header {
		margin: 26px 0 10px;
	}

	.group h2 {
		margin: 0;
		font-size: 1.05rem;
		font-weight: 650;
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
		margin: 12px 0 0;
		padding: 0;
		display: grid;
		/* Three at most, two on a narrower screen, one on a phone. */
		grid-template-columns: repeat(
			auto-fill,
			minmax(min(100%, max(320px, calc((100% - 24px) / 3))), 1fr)
		);
		gap: 12px;
	}

	.grid li {
		display: flex;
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
		flex: 1;
		display: flex;
		align-items: center;
		gap: 14px;
		min-width: 0;
		padding: 12px 14px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
		transition:
			border-color var(--fast) var(--ease),
			transform var(--fast) var(--ease),
			box-shadow var(--fast) var(--ease);
	}

	.badge-card:hover {
		border-color: var(--line-strong);
		transform: translateY(-2px);
		box-shadow: 0 10px 24px rgb(0 0 0 / 0.14);
	}

	.badge-card:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	.badge-card > img {
		flex: none;
		width: 56px;
		height: 56px;
		transition: transform var(--fast) var(--ease);
	}

	.badge-card:hover > img {
		transform: scale(1.05) rotate(-3deg);
	}

	.locked > img {
		filter: grayscale(1);
		opacity: 0.45;
	}

	.locked strong {
		color: var(--text-dim);
	}

	.names {
		flex: 1;
		display: grid;
		align-content: center;
		gap: 3px;
		min-width: 0;
	}

	.names strong {
		font-size: 0.98rem;
		overflow-wrap: anywhere;
	}

	.about {
		color: var(--text-dim);
		font-size: 0.84rem;
		line-height: 1.35;
	}

	.foot {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-top: 4px;
		font-size: 0.76rem;
		color: var(--text-faint);
	}

	.when {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		color: var(--good);
		font-weight: 600;
	}

	.level {
		margin-left: auto;
		font-weight: 600;
	}

	.level.d4,
	.level.d5 {
		color: var(--text-dim);
	}

	/* Takes the room beside the level, or its meter has no width. */
	.progress {
		display: flex;
		align-items: center;
		gap: 10px;
		flex: 1 1 auto;
		min-width: 0;
		max-width: 220px;
	}

	.numbers {
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}

	@media (max-width: 760px) {
		.summary {
			grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		}

		.tally {
			grid-column: 1 / -1;
		}
	}

	@media (max-width: 600px) {
		.summary {
			grid-template-columns: minmax(0, 1fr);
			padding: 14px 16px;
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

		.searchbar {
			flex-basis: 100%;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.grid li {
			animation: none;
		}

		.badge-card,
		.badge-card:hover,
		.badge-card:hover > img {
			transform: none;
		}
	}

	.step {
		flex: none;
		font-size: 0.72rem;
		font-weight: 700;
		color: var(--text-dim);
	}
</style>
