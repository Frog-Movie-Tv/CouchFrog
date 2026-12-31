<script lang="ts">
	import { session } from '#lib/session.svelte';
	import { NAME } from '#lib/brand';
	import { titleKey } from '#lib/titles';
	import { uniqueBy } from '#lib/unique';
	import { page } from '$app/state';
	import { api, img } from '#lib/api';
	import { titleMenu } from '#lib/menus';
	import Awards from '#lib/components/Awards.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import Grid from '#lib/components/Grid.svelte';
	import Poster from '#lib/components/Poster.svelte';
	import Rail from '#lib/components/Rail.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { failure, type Failure } from '#lib/failure';
	import { prettyDate } from '#lib/format';
	import Monogram from '#lib/components/Monogram.svelte';
	import { addMany, chooseStatus } from '#lib/add';
	import Icon from '#lib/components/Icon.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import PickBar from '#lib/components/PickBar.svelte';
	import Select from '#lib/components/Select.svelte';
	import { SvelteSet } from 'svelte/reactivity';
	import type { Accolade, PersonDetail, SearchItem } from '#lib/types';

	let person = $state<PersonDetail | null>(null);
	let loading = $state(true);
	let error = $state<Failure | null>(null);
	let seenOnly = $state(false);
	let expanded = $state(false);

	const id = $derived(Number(page.params.id));

	$effect(() => {
		void load(id);
	});

	let token = 0;

	/** A right-click's offer on a credit; the page reads itself again after. None while choosing. */
	const menuOf = (item: SearchItem) =>
		selecting
			? undefined
			: titleMenu({ ...item, status: item.in_library }, { onchanged: () => load(id) });

	async function load(personId: number) {
		const mine = ++token;
		loading = true;
		error = null;
		try {
			const res = await api.person(personId);
			if (mine !== token) return;
			person = res;
		} catch (e) {
			if (mine !== token) return;
			error = failure(e, {
				title: "This person isn't on TMDB",
				hint: 'The link may be wrong, or TMDB has removed them.'
			});
		} finally {
			if (mine === token) loading = false;
		}
	}

	/** What they won and were nominated for, asked apart: the page stands without it. */
	let awards = $state<Accolade[]>([]);
	$effect(() => {
		const personId = id;
		awards = [];
		// Only TMDB's people: AniList's and authors have ids below zero.
		if (!(personId > 0)) return;
		let gone = false;
		void api
			.personAwards(personId)
			.then((a) => {
				if (!gone) awards = a.awards;
			})
			.catch(() => {});
		return () => {
			gone = true;
		};
	});

	const all = $derived(uniqueBy(person?.credits ?? [], (c) => titleKey(c.item)));
	/** Acting or everything else, when they have both. */
	let part = $state<'cast' | 'crew' | null>(null);
	const acting = $derived(all.filter((c) => c.department === 'cast').length);
	const behind = $derived(all.length - acting);
	let sort = $state('date');
	let order = $state<'asc' | 'desc'>('desc');
	const shown = $derived.by(() => {
		const list = all.filter(
			(c) => (!seenOnly || c.item.in_library !== null) && (!part || c.department === part)
		);
		// The server lists the newest first.
		if (sort === 'name') list.sort((a, b) => a.item.name.localeCompare(b.item.name));
		return (sort === 'name') === (order === 'desc') ? list.reverse() : list;
	});
	/** What stands as finished in the library, of everything they made. */
	const finished = $derived(all.filter((c) => c.item.in_library === 'completed').length);
	const born = $derived(
		[
			person?.birthday
				? `${prettyDate(person.birthday)}${person.deathday ? ` - ${prettyDate(person.deathday)}` : ''}`
				: null,
			person?.place_of_birth
		]
			.filter(Boolean)
			.join(' · ')
	);
	const credits = $derived(shown.filter((c) => !c.appearance));
	const appearances = $derived(shown.filter((c) => c.appearance));
	const seenCount = $derived(
		(person?.credits ?? []).filter((c) => c.item.in_library !== null).length
	);

	let selecting = $state(false);
	let adding = $state(false);
	const picked = new SvelteSet<string>();
	const free = $derived(shown.map((c) => c.item).filter((t) => !t.in_library));
	const chosen = $derived(free.filter((t) => picked.has(titleKey(t))));

	function toggle(item: SearchItem) {
		const key = titleKey(item);
		if (picked.has(key)) picked.delete(key);
		else picked.add(key);
	}

	function selectAll() {
		const every = chosen.length === free.length;
		picked.clear();
		if (!every) for (const t of free) picked.add(titleKey(t));
	}

	function stopSelecting() {
		selecting = false;
		picked.clear();
	}

	/** What makes a poster a tick box while choosing. */
	function pickable(item: SearchItem) {
		if (!selecting) return {};
		const held = !!item.in_library;
		return {
			role: 'checkbox',
			'aria-checked': held ? undefined : picked.has(titleKey(item)),
			'aria-disabled': held ? true : undefined,
			onclick: (e: MouseEvent) => {
				e.preventDefault();
				e.stopPropagation();
				if (!held) toggle(item);
			},
			onkeydown: (e: KeyboardEvent) => {
				if (e.key !== ' ') return;
				e.preventDefault();
				if (!held) toggle(item);
			}
		};
	}

	/** Every ticked title into the library, with the status chosen for all of them. */
	async function addChosen(e: MouseEvent) {
		const list = chosen;
		if (!list.length) return;
		const naming = list.length === 1 ? list[0].name : `${list.length} titles`;
		const status = await chooseStatus(
			{ name: naming, kind: list.every((t) => t.kind === 'movie') ? 'movie' : 'tv' },
			e.currentTarget as HTMLElement,
			{ event: e, title: `Add ${naming}` }
		);
		if (!status) return;
		adding = true;
		try {
			const done = await addMany(list, status, () => load(id));
			if (done) picked.clear();
		} finally {
			adding = false;
		}
	}

	/** Two parts and a count: one voice actor can have dozens in one show. */
	function roleLine(role: string): string {
		const parts = role.split(' / ');
		if (parts.length <= 2) return role;
		return `${parts.slice(0, 2).join(' / ')} +${parts.length - 2} more`;
	}
</script>

<svelte:head>
	<title>
		{person?.name ? `${person.name} · ${NAME}` : error ? `${error.heading} · ${NAME}` : NAME}
	</title>
</svelte:head>

<div class="page">
	<PhoneHead back="/search" />
	{#if loading && !person}
		<Spinner label="Loading" />
	{:else if error}
		<Empty art={error.missing ? 'lost' : 'failed'} title={error.title} hint={error.hint}>
			{#if !error.missing}
				<button class="btn primary" onclick={() => load(id)}>Try again</button>
			{/if}
			<a class="btn" class:primary={error.missing} href="/">Go home</a>
		</Empty>
	{:else if person}
		<div class="layout">
			<header class="who">
				<!-- No portrait: their initials over their best-known title's picture;
				     with neither, the name stands alone rather than beside an empty frame. -->
				{#if person.profile_path}
					<div class="photo">
						<img src={img(person.profile_path, 'w342')} alt="Portrait of {person.name}" />
					</div>
				{:else if person.stand_in}
					<div class="photo">
						<Monogram name={person.name ?? ''} backdrop={img(person.stand_in, 'w342')} />
					</div>
				{/if}

				<h1>{person.name}</h1>
				{#if person.known_for_department}
					<p class="job">{person.known_for_department}</p>
				{/if}
				{#if born}<p class="born faint">{born}</p>{/if}

				{#if all.length && session.authenticated}
					<div
						class="card seen-of"
						role="img"
						aria-label="You have seen {finished} of {all.length}"
						style:--done={finished / all.length}
					>
						<strong>You have seen {finished} of {all.length}</strong>
						<i></i>
					</div>
				{/if}

				{#if person.biography}
					<p class="bio" class:clamped={!expanded}>{person.biography}</p>
					<button class="btn ghost small" onclick={() => (expanded = !expanded)}>
						{expanded ? 'Show less' : 'Read more'}
					</button>
				{/if}

				{#if awards.length}
					<section class="awards" aria-labelledby="awards-title"><Awards list={awards} /></section>
				{/if}
			</header>

			<section class="works">
				<div class="works-head">
					<h2>Filmography</h2>
					<div class="chips" role="group" aria-label="Filmography">
						<button
							class="chip"
							class:on={!seenOnly && !part}
							onclick={() => ((seenOnly = false), (part = null))}>All {all.length}</button
						>
						{#if acting && behind}
							<button
								class="chip"
								class:on={part === 'cast'}
								onclick={() => (part = part === 'cast' ? null : 'cast')}>Acting</button
							>
							<button
								class="chip"
								class:on={part === 'crew'}
								onclick={() => (part = part === 'crew' ? null : 'crew')}>Crew</button
							>
						{/if}
						{#if session.authenticated}
							<button class="chip" class:on={seenOnly} onclick={() => (seenOnly = !seenOnly)}>
								In your library {seenCount}
							</button>
						{/if}
					</div>
					<div class="tools">
						{#if free.length && !selecting}
							<button class="btn ghost small" onclick={() => (selecting = true)}>
								<Icon name="check" size={14} /> Select
							</button>
						{/if}
						<Select
							label="Sort by"
							value={sort}
							options={[
								{ value: 'date', label: 'Release' },
								{ value: 'name', label: 'Name' }
							]}
							onchange={(v) => ((sort = v), (order = v === 'name' ? 'asc' : 'desc'))}
							{order}
							onorder={(o) => (order = o)}
							orderLabels={sort === 'name'
								? { asc: 'A to Z', desc: 'Z to A' }
								: { desc: 'Newest first', asc: 'Oldest first' }}
							orderFirst={sort === 'name' ? 'asc' : 'desc'}
						/>
					</div>
				</div>

				{#if !shown.length}
					<Empty
						title={seenOnly ? 'Nothing of theirs is in your library yet' : 'No credits found'}
						hint={seenOnly ? 'Turn the filter off to see everything.' : undefined}
					/>
				{:else}
					<Grid>
						{#each credits as credit (titleKey(credit.item))}
							<div
								class="credit"
								class:seen={!session.authenticated || selecting || credit.item.in_library !== null}
							>
								<Poster
									{...pickable(credit.item)}
									morph={!selecting}
									selected={selecting && !credit.item.in_library
										? picked.has(titleKey(credit.item))
										: undefined}
									menu={menuOf(credit.item)}
									kind={credit.item.kind}
									ref={credit.item}
									name={credit.item.name}
									posterPath={credit.item.poster_path}
									fallbackPath={credit.item.backdrop_path}
									year={credit.item.year}
									status={credit.item.in_library}
								/>
								{#if credit.role}
									<span class="role faint" title={credit.role}>{roleLine(credit.role)}</span>
								{/if}
							</div>
						{/each}
					</Grid>
				{/if}

				{#if appearances.length}
					<div class="appearances">
						<Rail title="Appearances">
							{#each appearances as credit (titleKey(credit.item))}
								<div
									class="credit"
									class:seen={!session.authenticated ||
										selecting ||
										credit.item.in_library !== null}
								>
									<Poster
										{...pickable(credit.item)}
										morph={!selecting}
										selected={selecting && !credit.item.in_library
											? picked.has(titleKey(credit.item))
											: undefined}
										menu={menuOf(credit.item)}
										kind={credit.item.kind}
										ref={credit.item}
										name={credit.item.name}
										posterPath={credit.item.poster_path}
										fallbackPath={credit.item.backdrop_path}
										year={credit.item.year}
										status={credit.item.in_library}
									/>
								</div>
							{/each}
						</Rail>
					</div>
				{/if}
			</section>
		</div>
	{/if}
</div>

{#if selecting}
	<PickBar
		count={chosen.length}
		selectable={free.length}
		busy={adding}
		onselectall={selectAll}
		onadd={addChosen}
		ondone={stopSelecting}
	/>
{/if}

<style>
	/* Who they are in a column of its own, their work beside it. */
	.layout {
		display: grid;
		grid-template-columns: 300px minmax(0, 1fr);
		gap: 60px;
		align-items: start;
	}

	.who {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		min-width: 0;
	}

	.photo {
		width: 200px;
		aspect-ratio: 1;
		margin-bottom: 18px;
		border-radius: 50%;
		overflow: hidden;
		background: var(--bg-elev-2);
	}

	.photo img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		/* A portrait's face is in its upper half. */
		object-position: 50% 18%;
	}

	.who h1 {
		font-size: 2rem;
		font-weight: 700;
		line-height: 1.2;
	}

	.job {
		margin-top: 8px;
		font-size: 0.9375rem;
		color: var(--text-dim);
	}

	.born {
		margin-top: 2px;
		font-size: 0.8125rem;
	}

	.seen-of {
		display: grid;
		gap: 8px;
		width: 100%;
		margin-top: 16px;
		padding: 14px 14px 12px;
		font-size: 0.875rem;
	}

	.seen-of i {
		position: relative;
		height: 5px;
		overflow: hidden;
		border-radius: var(--radius-pill);
		background: var(--bg-hover);
	}

	.seen-of i::after {
		content: '';
		position: absolute;
		inset: 0 auto 0 0;
		width: calc(var(--done) * 100%);
		border-radius: inherit;
		background: var(--accent);
	}

	.bio {
		margin-top: 18px;
		font-size: 0.9375rem;
		line-height: 1.5;
		color: var(--text-dim);
		white-space: pre-line;
	}

	.bio.clamped {
		display: -webkit-box;
		-webkit-line-clamp: 6;
		line-clamp: 6;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	.bio + .btn {
		margin: 8px 0 0 -10px;
	}

	/* Under who they are, the column's whole width, read from the left. */
	.awards {
		align-self: stretch;
		margin-top: 28px;
	}

	.works {
		min-width: 0;
	}

	.works-head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 12px 18px;
		margin-bottom: 16px;
	}

	.works-head h2 {
		font-size: 1.375rem;
		font-weight: 700;
		overflow-wrap: normal;
	}

	.tools {
		display: flex;
		align-items: center;
		gap: 8px;
		margin-left: auto;
	}

	.credit {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}

	/* Everything they made, with what I have seen pulled forward. */
	.credit:not(.seen) {
		opacity: 0.56;
		transition: opacity var(--fast) var(--ease);
	}

	.credit:not(.seen):hover {
		opacity: 1;
	}

	.role {
		font-size: 0.72rem;
		line-height: 1.3;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	.appearances {
		margin-top: 44px;
	}

	/* A tablet and a phone: who they are first, centred, then the work. */
	@media (max-width: 900px) {
		.layout {
			grid-template-columns: minmax(0, 1fr);
			gap: 24px;
		}

		.who {
			align-items: center;
			text-align: center;
		}

		.photo {
			width: 96px;
			margin-bottom: 12px;
		}

		.who h1 {
			font-size: 1.375rem;
		}

		.job {
			margin-top: 4px;
			font-size: 0.8125rem;
		}

		.bio {
			text-align: left;
			font-size: 0.875rem;
		}

		.bio.clamped {
			-webkit-line-clamp: 3;
			line-clamp: 3;
		}

		.bio + .btn {
			align-self: flex-start;
		}

		/* Small enough that Select and the sort fit beside it. */
		.works-head h2 {
			font-size: 1.125rem;
		}

		.works-head {
			gap: 10px 8px;
		}

		/* The chips are a row of their own that scrolls; the tools stay beside the heading. */
		.works-head .chips {
			order: 3;
			flex: 0 0 100%;
			flex-wrap: nowrap;
			overflow-x: auto;
			scrollbar-width: none;
		}
	}

	/* Room under the grid for the bar while choosing. */
	.page:has(~ :global(.bar)) {
		padding-bottom: 90px;
	}
</style>
