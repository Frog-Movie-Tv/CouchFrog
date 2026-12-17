<script lang="ts">
	import { api } from '#lib/api';
	import { NAME } from '#lib/brand';
	import { isReading, type Keepers, type Kind } from '#lib/types';

	/*
	 * How many people here keep a title, watch it now and have finished it.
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
		const out = [`Kept by ${counts.kept}`];
		if (counts.watching > 0) out.push(`${counts.watching} ${reading ? 'reading' : 'watching'} now`);
		if (counts.finished > 0) {
			const verb = reading ? 'read' : kind === 'movie' ? 'seen' : 'finished';
			out.push(`${counts.finished} ${counts.finished === 1 ? 'has' : 'have'} ${verb} it`);
		}
		return out;
	});
</script>

{#if chips.length}
	<p class="keepers">
		<span class="where">On {NAME}</span>
		{#each chips as chip (chip)}
			<span class="count">{chip}</span>
		{/each}
	</p>
{/if}

<style>
	/* Words, not capsules: nothing here can be pressed, and in capsules they
	   read as three more buttons over the real ones. */
	.keepers {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 2px 6px;
		margin: 2px 0 0;
		font-size: 0.8rem;
	}

	.where {
		color: var(--text-faint);
		font-weight: 600;
	}

	.count {
		color: var(--text-dim);
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}

	.count + .count::before {
		content: '·';
		content: '·' / '';
		margin-right: 6px;
		color: var(--text-faint);
	}
</style>
