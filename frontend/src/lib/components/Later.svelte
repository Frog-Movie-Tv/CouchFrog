<script lang="ts">
	/**
	 * A part of a page that waits its turn on the first load (lib/pace.ts):
	 * drawn at once near the screen, in turns; further down, when it comes
	 * near or the page is in use. `room` is the height it holds until then,
	 * which is also what tells a part far down from one near the top.
	 * Anywhere else it is drawn at once.
	 */
	import type { Snippet } from 'svelte';
	import { inTurn, onceUsed, waits } from '#lib/pace';

	let { children, waiting, room }: { children: Snippet; waiting?: Snippet; room?: string } =
		$props();

	let drawn = $state(!waits());
	let held: HTMLElement | undefined = $state();

	$effect(() => {
		if (drawn || !held) return;
		const draw = () => (drawn = true);
		let leave = onceUsed(draw);
		const seen = new IntersectionObserver(
			(entries) => {
				if (!entries.some((entry) => entry.isIntersecting)) return;
				seen.disconnect();
				leave();
				leave = inTurn(draw);
			},
			{ rootMargin: '600px 0px' }
		);
		seen.observe(held);
		return () => {
			seen.disconnect();
			leave();
		};
	});
</script>

{#if drawn}
	{@render children()}
{:else}
	<div bind:this={held} style:min-height={room}>{@render waiting?.()}</div>
{/if}
