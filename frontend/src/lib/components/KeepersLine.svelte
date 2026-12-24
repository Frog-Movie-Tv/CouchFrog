<script lang="ts">
	import { api } from '#lib/api';
	import { isReading, type Keepers, type Kind } from '#lib/types';

	/*
	 * How many other people here keep a title, watch it now and have finished
	 * it; the viewer's own copy is on the page already and is not counted.
	 * Asked apart from the page, so the title never waits for it, and asked
	 * again when the viewer's own status changes, which moves the numbers.
	 */

	interface Props {
		titleId: number;
		kind: Kind;
		/** The viewer's status: a change reads the numbers again. */
		status?: string | null;
	}

	let { titleId, kind, status = null }: Props = $props();

	let counts = $state<Keepers | null>(null);

	$effect(() => {
		const id = titleId;
		void status;
		let current = true;
		api
			.keepers(id)
			.then((r) => {
				if (current) counts = r;
			})
			.catch(() => {
				// The page says enough without it.
			});
		return () => {
			current = false;
		};
	});

	const reading = $derived(isReading(kind));
	const chips = $derived.by(() => {
		if (!counts || counts.kept === 0) return [];
		const other = status ? 'other ' : '';
		const out = [`In ${counts.kept} ${other}${counts.kept === 1 ? 'library' : 'libraries'}`];
		if (counts.watching > 0) out.push(`${counts.watching} ${reading ? 'reading' : 'watching'} now`);
		if (counts.finished > 0) {
			const verb = reading ? 'read' : kind === 'movie' ? 'seen' : 'finished';
			out.push(`${counts.finished} ${verb} it`);
		}
		return out;
	});
</script>

<!-- Part of the line of scores: each count is a word after a dot, so the
     line reads "8.5 · In 24 libraries" whether or not there is a score. -->
{#each chips as chip (chip)}
	<span class="count">{chip}</span>
{/each}

<style>
	/* Words, not capsules: nothing here can be pressed, and in capsules they
	   read as three more buttons over the real ones. */
	.count {
		color: var(--text-faint);
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
</style>
