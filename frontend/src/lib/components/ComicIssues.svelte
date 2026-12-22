<script lang="ts">
	import { untrack } from 'svelte';
	import { api, img } from '#lib/api';
	import { toasts } from '#lib/toast.svelte';
	import type { Issue, LibraryItem } from '#lib/types';
	import Rail from './Rail.svelte';
	import ReadCard from './ReadCard.svelte';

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
	/** A series of books rather than issues, named by its volumes' titles. */
	let volumes = $state(false);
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
					volumes = res.volumes === true;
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
	const label = (i: Issue) =>
		volumes ? `Volume ${i.number}` : /^[\d.½-]+$/.test(i.number) ? `#${i.number}` : i.number;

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
	<section class="issues" bind:this={track} aria-label={volumes ? 'Volumes' : 'Issues'}>
		<Rail title={volumes ? 'Volumes' : 'Issues'}>
			{#snippet action()}
				<span class="tally">{Math.min(read, issues.length)} of {issues.length} read</span>
			{/snippet}
			{#each issues as issue (issue.id)}
				{@const done = issue.place <= read}
				<ReadCard
					src={img(issue.image, 'w185')}
					srcset={issue.image
						? `${img(issue.image, 'w185')} 185w, ${img(issue.image, 'w342')} 342w`
						: undefined}
					name={label(issue)}
					title={item.name}
					sub={when(issue.cover_date)}
					read={done}
					next={issue.place === read + 1}
					hint={[
						volumes ? issue.name : null,
						done ? `${label(issue)} read` : `Mark read up to ${label(issue)}`
					]
						.filter(Boolean)
						.join(' · ')}
					place={issue.place}
					thin={!volumes}
					onpress={() => readTo(issue)}
				/>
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
</style>
