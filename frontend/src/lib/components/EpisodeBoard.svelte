<script lang="ts">
	import { api } from '#lib/api';
	import { episodeCode } from '#lib/format';
	import { splitRows } from '#lib/season-parts';
	import type { ScoreCell, ScoreSeason, SeasonPart } from '#lib/types';
	import Icon from './Icon.svelte';

	/*
	 * A show at a glance, over its episodes: every episode's score on TMDB as
	 * a grid, one row per season with its average, and under it each season's
	 * progress. Asked apart from the page and again after a tick (`version`).
	 */

	interface Props {
		titleId: number;
		/** Bumped when episodes are ticked, so the rows follow. */
		version?: number;
		/** The seasons AniList splits, each a row of its own. */
		parts?: SeasonPart[];
	}

	let { titleId, version = 0, parts = [] }: Props = $props();

	let answer = $state<ScoreSeason[]>([]);
	const seasons = $derived(splitRows(answer, parts));

	$effect(() => {
		const id = titleId;
		void version;
		let current = true;
		api
			.episodeScores(id)
			.then((r) => {
				if (current) answer = r.seasons;
			})
			.catch(() => {
				// The episode list below says the same, one season at a time.
			});
		return () => {
			current = false;
		};
	});

	/** Past this many episodes the grid waits to be asked for: a long
	 *  anime is a thousand cells nobody came to the page for. */
	const LONG = 300;
	const total = $derived(seasons.reduce((n, s) => n + s.episodes.length, 0));
	const scored = $derived(seasons.some((s) => s.episodes.some((e) => e.score !== null)));
	/** Shown or hidden as the person last chose, on every show; until they
	 *  choose, shown unless the show is long. */
	const GRID_KEY = 'frog.episodeRatings';
	let gridChoice = $state<'shown' | 'hidden' | null>(readChoice());
	function readChoice(): 'shown' | 'hidden' | null {
		try {
			const v = localStorage.getItem(GRID_KEY);
			return v === 'shown' || v === 'hidden' ? v : null;
		} catch {
			return null;
		}
	}
	function setGrid(shown: boolean) {
		gridChoice = shown ? 'shown' : 'hidden';
		try {
			localStorage.setItem(GRID_KEY, gridChoice);
		} catch {
			// A private window keeps the choice for this page only.
		}
	}
	const gridOpen = $derived(gridChoice ? gridChoice === 'shown' : total <= LONG);
	const showGrid = $derived(scored && gridOpen);

	/** A long show lists five seasons, from just before the one you are on;
	 *  the rest are one press away. */
	const FEW = 5;
	let allSeasons = $state(false);
	const firstOpen = $derived(
		Math.max(
			0,
			seasons.findIndex((s) => s.aired > 0 && s.watched < s.aired)
		)
	);
	const shownSeasons = $derived.by(() => {
		if (allSeasons || seasons.length <= FEW + 1) return seasons;
		const from = Math.min(Math.max(0, firstOpen - 1), seasons.length - FEW);
		return seasons.slice(from, from + FEW);
	});
	const widest = $derived(Math.max(1, ...seasons.map((s) => s.episodes.length)));

	/** Red through amber to green from 5 to 9.5; nothing below 5 is redder. */
	function tone(score: number): string {
		const t = Math.min(1, Math.max(0, (score - 5) / 4.5));
		return `hsl(${Math.round(t * 140)} 58% 40%)`;
	}

	function label(season: number, c: ScoreCell): string {
		const code = episodeCode(season, c.episode);
		const name = c.name ? ` · ${c.name}` : '';
		const score = c.score !== null ? ` · ${c.score.toFixed(1)}` : c.aired ? '' : ' · not out yet';
		return `${code}${name}${score}${c.watched ? ' · watched' : ''}`;
	}
</script>

{#if seasons.length}
	<div class="board">
		{#if scored}
			{#if showGrid}
				<div class="grid-wrap">
					<table class="grid" style:--widest={widest}>
						<caption class="sr-only">Episode scores on TMDB, by season</caption>
						<thead>
							<tr>
								<th scope="col"><span class="sr-only">Season</span></th>
								{#each Array(widest) as _, i (i)}
									<th scope="col" class="n">{i + 1}</th>
								{/each}
								<th scope="col" class="avg">Average</th>
							</tr>
						</thead>
						<tbody>
							{#each seasons as s (s.key)}
								<tr>
									<th scope="row" class="s">{s.short}</th>
									{#each s.episodes as c (c.episode)}
										<td
											class="cell"
											class:none={c.score === null}
											class:watched={c.watched}
											style:--tone={c.score !== null ? tone(c.score) : undefined}
											title={label(s.season, c)}
										>
											{c.score !== null ? c.score.toFixed(1) : ''}
										</td>
									{/each}
									{#each Array(widest - s.episodes.length) as _, i (i)}
										<td class="pad"></td>
									{/each}
									<td class="avg">{s.average !== null ? s.average.toFixed(1) : '–'}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
				<p class="legend faint">
					<span class="key watched-key"></span> Watched
					<span class="from">Scores from TMDB</span>
					<button class="link-button" onclick={() => setGrid(false)}>Hide ratings</button>
				</p>
			{:else}
				<button class="btn ghost small" onclick={() => setGrid(true)}>
					<Icon name="chart" size={14} /> Episode ratings
				</button>
			{/if}
		{/if}

		<!-- The grid already says what is watched and each season's average:
		     the rows stand in for it only where it is not drawn. -->
		{#if !showGrid}
			<ul class="rows">
				{#each shownSeasons as s (s.key)}
					{@const out = Math.max(s.aired, 0)}
					<li>
						<span class="sname">{s.label}</span>
						<span
							class="bar"
							role="img"
							aria-label="{s.watched} of {out || s.episodes.length} watched"
						>
							<i style:width="{out ? Math.min(100, (s.watched / out) * 100) : 0}%"></i>
						</span>
						<span class="count">{s.watched}/{out || s.episodes.length}</span>
						<span class="savg">
							{#if s.average !== null}
								<Icon name="star" size={12} filled />
								{s.average.toFixed(1)}
							{/if}
						</span>
						{#if out > 0 && s.watched >= out}
							<span class="done" aria-label="Season watched"><Icon name="check" size={13} /></span>
						{:else}
							<span class="done empty" aria-hidden="true"></span>
						{/if}
					</li>
				{/each}
			</ul>
			{#if seasons.length > FEW + 1}
				<button class="link-button more" onclick={() => (allSeasons = !allSeasons)}>
					{allSeasons ? 'Fewer seasons' : `All ${seasons.length} seasons`}
					<Icon name={allSeasons ? 'chevron-up' : 'chevron-down'} size={12} />
				</button>
			{/if}
		{/if}
	</div>
{/if}

<style>
	.board {
		display: flex;
		flex-direction: column;
		gap: 14px;
		margin-bottom: 22px;
	}

	.board > .btn {
		align-self: flex-start;
	}

	/* A long show's grid scrolls inside itself, about ten seasons high, with
	   the episode numbers and season names staying in view. */
	.grid-wrap {
		overflow: auto;
		max-height: 340px;
		overscroll-behavior: contain;
		padding: 10px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
	}

	.grid {
		border-collapse: separate;
		border-spacing: 3px;
		font-size: 0.7rem;
		font-variant-numeric: tabular-nums;
	}

	.grid th {
		font-weight: 600;
		color: var(--text-faint);
	}

	.grid thead th {
		position: sticky;
		top: -10px;
		z-index: 1;
		background: var(--bg-float);
	}

	.grid .s {
		position: sticky;
		left: -10px;
		background: var(--bg-float);
	}

	.grid .n {
		min-width: 34px;
		text-align: center;
	}

	.grid .s {
		padding-right: 6px;
		text-align: left;
		white-space: nowrap;
	}

	.cell {
		min-width: 34px;
		height: 24px;
		border-radius: 5px;
		background: var(--tone);
		color: #fff;
		font-weight: 700;
		text-align: center;
	}

	.cell.none {
		background: var(--bg-elev-2);
	}

	/* Watched: a ring of the accent inside the cell, with a hairline of the
	   page between, so it reads on every score's colour and on light themes. */
	.cell.watched {
		box-shadow:
			inset 0 0 0 2px var(--accent),
			inset 0 0 0 3.5px var(--bg);
	}

	.avg {
		padding-left: 8px;
		font-weight: 700;
		color: var(--text);
		text-align: right;
		white-space: nowrap;
	}

	.legend {
		display: flex;
		align-items: center;
		gap: 6px;
		margin: -6px 0 0;
		font-size: 0.72rem;
	}

	.key {
		width: 12px;
		height: 12px;
		border-radius: 3px;
		background: var(--bg-elev-2);
		box-shadow:
			inset 0 0 0 2px var(--accent),
			inset 0 0 0 3.5px var(--bg);
	}

	.link-button {
		padding: 0;
		border: 0;
		background: none;
		color: var(--text-dim);
		font: inherit;
		font-weight: 600;
		cursor: pointer;
	}

	.link-button:hover {
		color: var(--text);
	}

	.link-button.more {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		align-self: flex-start;
		margin-top: -6px;
		font-size: 0.8rem;
	}

	.from {
		margin-left: auto;
	}

	.rows {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 6px;
	}

	.rows li {
		display: grid;
		grid-template-columns: 6.5em minmax(0, 1fr) 4.5em 3.6em 22px;
		align-items: center;
		gap: 12px;
		padding: 8px 12px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
		font-size: 0.84rem;
	}

	.sname {
		font-weight: 600;
		white-space: nowrap;
	}

	.bar {
		height: 5px;
		border-radius: var(--radius-pill);
		background: var(--line-strong);
		overflow: hidden;
	}

	.bar i {
		display: block;
		height: 100%;
		background: var(--accent);
	}

	.count {
		color: var(--text-dim);
		font-variant-numeric: tabular-nums;
		text-align: right;
	}

	.savg {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		color: var(--text-dim);
		font-variant-numeric: tabular-nums;
	}

	.savg :global(.icon) {
		color: var(--warn, #f5c542);
	}

	.done {
		display: grid;
		place-items: center;
		width: 22px;
		height: 22px;
		border-radius: 50%;
		background: var(--good);
		color: var(--bg);
	}

	/* Its place is kept and nothing is drawn: an empty ring read as a tick
	   to press. */
	.done.empty {
		background: none;
	}

	@media (max-width: 600px) {
		.rows li {
			grid-template-columns: 5.5em minmax(0, 1fr) 3.8em 3.2em 22px;
			gap: 8px;
			padding: 8px 10px;
		}
	}
</style>
