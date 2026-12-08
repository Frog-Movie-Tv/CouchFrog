<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Props {
		/** A smart shelf: a slow light runs along its edge. */
		sheen?: boolean;
		/** What the front edge carries: a shelf's label, or a card per title. */
		children?: Snippet;
	}

	let { sheen = false, children }: Props = $props();
</script>

<!-- A floating shelf seen from a little above: its top catches the light,
     its front edge is deep enough to carry a label and is lit along its top
     by the shelf's colour. It spans the bookcase rail to rail (`--case-pad`
     is how far in the bookcase's contents sit). -->
<div class="plank" class:sheen>
	<div class="top"></div>
	<div class="front">{@render children?.()}</div>
</div>

<style>
	.plank {
		position: relative;
		z-index: 1;
		margin: 0 calc(-1 * var(--case-pad, 10px) + 2px);
	}

	.top {
		position: relative;
		height: 8px;
		border-radius: 4px 4px 0 0;
		background: var(--shelf-top, var(--line-strong));
		box-shadow: inset 0 1px 0 var(--shine);
	}

	.front {
		position: relative;
		display: flex;
		align-items: center;
		gap: 14px;
		min-height: 46px;
		padding: 6px calc(var(--case-pad, 10px) + 2px);
		border-radius: 0 0 8px 8px;
		background: var(--shelf-face, var(--bg-elev-2));
		box-shadow:
			inset 0 -1px 0 var(--shine),
			0 18px 28px -16px rgb(0 0 0 / 0.6);
	}

	/* The lit edge where the top meets the front. */
	.front::before {
		content: '';
		position: absolute;
		left: 0;
		right: 0;
		top: 0;
		height: 2px;
		background: linear-gradient(
			90deg,
			transparent,
			var(--shelf-lit, var(--accent)) 18%,
			var(--shelf-lit, var(--accent)) 82%,
			transparent
		);
		opacity: 0.55;
	}

	/* A smart shelf: a slow glint runs along that edge. */
	.sheen .front::before {
		background: linear-gradient(
			90deg,
			transparent 0 38%,
			var(--shelf-lit, var(--accent)) 50%,
			transparent 62% 100%
		);
		background-size: 300% 100%;
		animation: sheen 5s linear infinite;
		opacity: 0.9;
	}

	@keyframes sheen {
		from {
			background-position: 100% 0;
		}
		to {
			background-position: -100% 0;
		}
	}

	@media (max-width: 720px) {
		.front {
			flex-wrap: wrap;
			gap: 6px 10px;
			padding: 7px calc(var(--case-pad, 10px) + 2px);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.sheen .front::before {
			animation: none;
		}
	}
</style>
