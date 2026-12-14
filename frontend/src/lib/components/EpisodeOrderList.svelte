<script lang="ts">
	import { api, type ClearedWatch } from '#lib/api';
	import Icon from '#lib/components/Icon.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { episodeCode, prettyDate } from '#lib/format';
	import { toasts } from '#lib/toast.svelte';
	import type { EpisodeOrder, LibraryItem } from '#lib/types';

	/**
	 * A show's episodes in one of TMDB's other orders (DVD, story, by
	 * production), part by part. The episodes are the same ones the seasons
	 * list, by their aired numbers, so a tick here is a tick there.
	 */
	let {
		titleId,
		group,
		onprogress
	}: { titleId: number; group: string; onprogress?: (item: LibraryItem) => void } = $props();

	let order = $state<EpisodeOrder | null>(null);
	let failed = $state(false);
	let busy = $state<string | null>(null);

	$effect(() => {
		const id = titleId;
		const g = group;
		order = null;
		failed = false;
		let gone = false;
		api
			.episodeOrder(id, g)
			.then((o) => {
				if (!gone) order = o;
			})
			.catch(() => {
				if (!gone) failed = true;
			});
		return () => {
			gone = true;
		};
	});

	/** The first part with something left to watch opens; the rest stay shut. */
	const firstOpen = $derived(
		order
			? Math.max(
					0,
					order.parts.findIndex((p) => p.episodes.some((e) => !e.watched))
				)
			: 0
	);

	function patch(season: number, episode: number, watched: boolean) {
		if (!order) return;
		for (const part of order.parts) {
			for (const e of part.episodes) {
				if (e.season === season && e.episode === episode) e.watched = watched;
			}
		}
	}

	async function toggle(season: number, episode: number, was: boolean) {
		busy = `${season}-${episode}`;
		patch(season, episode, !was);
		let cleared: ClearedWatch[] = [];
		try {
			const answer = await api.setEpisodeWatched(titleId, season, episode, !was);
			cleared = answer.cleared ?? [];
			onprogress?.(answer.item);
		} catch (e) {
			patch(season, episode, was);
			toasts.error(e);
			return;
		} finally {
			busy = null;
		}
		if (was) {
			toasts.undoable(`Unmarked ${episodeCode(season, episode)}`, async () => {
				patch(season, episode, true);
				try {
					const answer = await api.setEpisodeWatched(
						titleId,
						season,
						episode,
						true,
						undefined,
						cleared
					);
					onprogress?.(answer.item);
				} catch (e) {
					patch(season, episode, false);
					toasts.error(e);
				}
			});
		}
	}
</script>

{#if failed}
	<p class="faint">This order could not be loaded. Try again in a minute.</p>
{:else if !order}
	<Spinner label="Loading the order" />
{:else}
	<div class="parts">
		{#each order.parts as part, p (p)}
			{@const seen = part.episodes.filter((e) => e.watched).length}
			<details open={p === firstOpen}>
				<summary>
					<span class="pname">{part.name}</span>
					<span class="faint">{seen} of {part.episodes.length}</span>
				</summary>
				<ol>
					{#each part.episodes as e (`${e.season}-${e.episode}`)}
						<li>
							<button
								class="tick"
								class:on={e.watched}
								aria-pressed={e.watched}
								aria-label="{e.watched ? 'Unmark' : 'Mark'} {episodeCode(
									e.season,
									e.episode
								)} watched"
								disabled={busy === `${e.season}-${e.episode}`}
								onclick={() => toggle(e.season, e.episode, e.watched)}
							>
								<Icon name="check" size={14} />
							</button>
							<span class="code faint">{episodeCode(e.season, e.episode)}</span>
							<span class="ename">{e.name ?? ''}</span>
							{#if e.air_date}<span class="date faint">{prettyDate(e.air_date)}</span>{/if}
						</li>
					{/each}
				</ol>
			</details>
		{/each}
	</div>
{/if}

<style>
	.parts {
		display: grid;
		gap: 6px;
	}

	details {
		border: 1px solid var(--line);
		border-radius: var(--radius-sm);
		background: var(--bg-elev);
		background-image: var(--grain);
	}

	summary {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		padding: 12px 14px;
		cursor: pointer;
		font-weight: 650;
	}

	summary .faint {
		font-size: 0.8rem;
		font-weight: 600;
	}

	ol {
		list-style: none;
		margin: 0;
		padding: 0 8px 8px;
		display: grid;
		gap: 2px;
	}

	li {
		display: grid;
		grid-template-columns: 30px 62px minmax(0, 1fr) auto;
		align-items: center;
		gap: 10px;
		padding: 4px 6px;
		border-radius: var(--radius-sm);
		font-size: 0.88rem;
	}

	li:hover {
		background: var(--bg-hover);
	}

	.tick {
		display: grid;
		place-items: center;
		width: 28px;
		height: 28px;
		border-radius: 50%;
		border: 1px solid var(--line-strong);
		background: transparent;
		color: transparent;
		cursor: pointer;
	}

	.tick:hover {
		color: var(--text-faint);
	}

	.tick.on {
		background: var(--status-completed);
		border-color: transparent;
		color: #fff;
	}

	.code {
		font-variant-numeric: tabular-nums;
		font-size: 0.8rem;
	}

	.ename {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.date {
		font-size: 0.78rem;
		white-space: nowrap;
	}

	@media (max-width: 600px) {
		li {
			grid-template-columns: 30px 58px minmax(0, 1fr);
		}

		.date {
			display: none;
		}
	}
</style>
