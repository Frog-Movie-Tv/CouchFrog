<script lang="ts">
	interface Props {
		/** How much of the shelf is watched, 0 to 1, drawn along its front. */
		done?: number;
		/** A smart shelf: a slow glint runs along its edge. */
		sheen?: boolean;
	}

	let { done = 0, sheen = false }: Props = $props();
</script>

<!-- The floating ledge every shelf stands on, the Shelves page's and the
     Bookshelf's: a thin lit edge with no case around it, its colour from the
     shelf (`--glow`, else the accent). -->
<div class="ledge" class:sheen style:--done={done} aria-hidden="true"></div>

<style>
	.ledge {
		position: relative;
		height: 6px;
		margin: 0 4px;
		border-radius: 3px;
		background: linear-gradient(
			180deg,
			color-mix(in srgb, var(--text) 30%, var(--bg)),
			color-mix(in srgb, var(--text) 12%, var(--bg))
		);
		box-shadow:
			inset 0 1px 0 var(--shine),
			0 16px 22px -10px rgb(0 0 0 / 0.75);
	}

	.ledge::after {
		content: '';
		position: absolute;
		left: 0;
		bottom: 0;
		width: calc(var(--done) * 100%);
		height: 2px;
		border-radius: 2px;
		background: var(--glow, var(--accent));
	}

	.sheen::before {
		content: '';
		position: absolute;
		inset: 0 0 auto;
		height: 1px;
		border-radius: inherit;
		background: linear-gradient(
			90deg,
			transparent 0 38%,
			var(--glow, var(--accent)) 50%,
			transparent 62% 100%
		);
		background-size: 300% 100%;
		animation: sheen 5s linear infinite;
	}

	@keyframes sheen {
		from {
			background-position: 100% 0;
		}
		to {
			background-position: -100% 0;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.sheen::before {
			animation: none;
			background: color-mix(in srgb, var(--glow, var(--accent)) 50%, transparent);
		}
	}
</style>
