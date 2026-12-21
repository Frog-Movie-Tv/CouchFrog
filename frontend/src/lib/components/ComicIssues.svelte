<script lang="ts">
	import { untrack } from 'svelte';
	import { api, img } from '#lib/api';
	import { toasts } from '#lib/toast.svelte';
	import type { Issue, LibraryItem } from '#lib/types';
	import Icon from './Icon.svelte';
	import Rail from './Rail.svelte';

	/*
	 * A comic's issues, #1 to its last, each with its own cover: a comic is a
	 * series in Frog, read issue by issue like a manga's chapters. Pressing an
	 * issue marks the series read up to it, with Undo. Asked apart from the
	 * page, which never waits for them.
	 */
	interface Props {
		item: LibraryItem;
		onchange: (item: LibraryItem) => void;
	}

	let { item, onchange }: Props = $props();

	/** When to ask again while the server is still reading Metron. */
	const AGAIN = [2000, 4000, 8000, 16000];

	let issues = $state<Issue[]>([]);
	let track = $state<HTMLElement | undefined>();

	$effect(() => {
		const id = item.id;
		let gone = false;
		let timer: ReturnType<typeof setTimeout> | undefined;
		untrack(() => (issues = []));
		const ask = (tries: number) => {
			api
				.issues(id)
				.then((res) => {
					if (gone) return;
					issues = res.issues;
					if (res.pending && tries < AGAIN.length) {
						timer = setTimeout(() => ask(tries + 1), AGAIN[tries]);
					}
				})
				.catch(() => {
					// An extra: the page is whole without it.
				});
		};
		ask(0);
		return () => {
			gone = true;
			clearTimeout(timer);
		};
	});

	const read = $derived(item.watched_episodes ?? 0);

	// The next issue to read stands at the row's start once the row is drawn,
	// so a reader 60 issues in does not scroll past them all.
	$effect(() => {
		const at = read;
		if (!track || !issues.length || at < 3) return;
		const next = track.querySelector<HTMLElement>(`[data-place="${Math.min(at, issues.length)}"]`);
		const row = next?.closest<HTMLElement>('.track');
		if (next && row) row.scrollLeft = Math.max(0, next.offsetLeft - row.offsetLeft - 40);
	});

	/** "#12", or the issue's own words when it is not a number. */
	const label = (i: Issue) => (/^[\d.½-]+$/.test(i.number) ? `#${i.number}` : i.number);

	/** Its month and year, as a comic's cover gives it. */
	function when(date: string | null): string | null {
		if (!date) return null;
		const d = new Date(`${date}T00:00:00Z`);
		if (Number.isNaN(d.getTime())) return null;
		return d.toLocaleDateString(undefined, { month: 'short', year: 'numeric', timeZone: 'UTC' });
	}

	async function readTo(issue: Issue) {
		const before = read;
		// Pressing the last one read again takes it back off.
		const next = issue.place === before ? issue.place - 1 : issue.place;
		try {
			const { item: updated } = await api.track(item.id, { progress: next });
			onchange(updated);
			const said = next < before ? `${label(issue)} marked unread` : `Read up to ${label(issue)}`;
			toasts.undoable(said, async () => {
				const { item: back } = await api.track(item.id, { progress: before });
				onchange(back);
			});
		} catch (e) {
			toasts.error(e);
		}
	}
</script>

{#if issues.length}
	<section class="issues" bind:this={track} aria-label="Issues">
		<Rail title="Issues" width="128px">
			{#snippet action()}
				<span class="tally">{Math.min(read, issues.length)} of {issues.length} read</span>
			{/snippet}
			{#each issues as issue (issue.id)}
				{@const done = issue.place <= read}
				<button
					class="issue"
					class:done
					class:next={issue.place === read + 1}
					data-place={issue.place}
					aria-pressed={done}
					title={done ? `${label(issue)} read` : `Mark read up to ${label(issue)}`}
					onclick={() => readTo(issue)}
				>
					<span class="cover">
						{#if issue.image}
							<img
								src={img(issue.image, 'w185')}
								srcset="{img(issue.image, 'w185')} 185w, {img(issue.image, 'w342')} 342w"
								sizes="128px"
								alt=""
								loading="lazy"
								decoding="async"
							/>
						{:else}
							<span class="blank">{label(issue)}</span>
						{/if}
						{#if done}
							<span class="tick"><Icon name="check" size={14} /></span>
						{:else if issue.place === read + 1}
							<span class="next-tag">Next</span>
						{/if}
					</span>
					<span class="number">{label(issue)}</span>
					{#if when(issue.cover_date)}<span class="date">{when(issue.cover_date)}</span>{/if}
				</button>
			{/each}
		</Rail>
	</section>
{/if}

<style>
	.issues {
		margin-bottom: var(--section-gap);
	}
	.tally {
		color: var(--text-dim);
		font-size: 0.85rem;
		font-variant-numeric: tabular-nums;
	}
	.issue {
		display: flex;
		flex-direction: column;
		gap: 2px;
		width: 100%;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		text-align: left;
		cursor: pointer;
	}
	.cover {
		position: relative;
		display: block;
		aspect-ratio: 2 / 3;
		border-radius: var(--radius-poster, 10px);
		overflow: hidden;
		background: var(--bg-raised);
		box-shadow: 0 0 0 1px var(--border) inset;
		transition:
			transform 0.18s ease,
			opacity 0.18s ease;
	}
	.cover img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		display: block;
	}
	.blank {
		display: grid;
		place-items: center;
		height: 100%;
		font-weight: 700;
		font-size: 1.3rem;
		color: var(--text-dim);
	}
	.issue:hover .cover,
	.issue:focus-visible .cover {
		transform: translateY(-3px);
	}
	.issue:focus-visible {
		outline: none;
	}
	.issue:focus-visible .cover {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.done .cover img {
		opacity: 0.55;
	}
	.tick,
	.next-tag {
		position: absolute;
		left: 6px;
		bottom: 6px;
		display: inline-flex;
		align-items: center;
		gap: 4px;
		border-radius: var(--radius-btn, 8px);
		font-size: 0.72rem;
		font-weight: 700;
		letter-spacing: 0.02em;
	}
	.tick {
		padding: 4px;
		background: var(--accent);
		color: var(--accent-ink, #fff);
	}
	.next-tag {
		padding: 3px 7px;
		background: var(--bg-float);
		color: var(--text);
		box-shadow: 0 0 0 1px var(--border);
		text-transform: uppercase;
	}
	.number {
		margin-top: 6px;
		font-weight: 650;
		font-size: 0.92rem;
		font-variant-numeric: tabular-nums;
	}
	.date {
		color: var(--text-dim);
		font-size: 0.8rem;
	}
</style>
