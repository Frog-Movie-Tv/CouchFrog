<script lang="ts">
	interface Props {
		/** How much of the shelf is watched, 0 to 1, drawn along its front. */
		done?: number;
		/** A smart shelf: a slow glint runs along its edge. */
		sheen?: boolean;
		/** A board with a front edge, for the shelf's own page. */
		thick?: boolean;
	}

	let { done = 0, sheen = false, thick = false }: Props = $props();
</script>

<!-- The floating ledge every shelf stands on, the Shelves page's and the
     Bookshelf's: a hairline with a faint floor under it, its progress and
     glint in the shelf's colour (`--glow`, else the accent). -->
<div class="ledge" class:sheen class:thick style:--done={done} aria-hidden="true"></div>

<style>
	/* A hairline the covers stand on, with a quiet floor of light under it:
	   the panels' stroke, not a plank (the owners' call, 2026-12-21). */
	.ledge {
		position: relative;
		height: 12px;
		margin: 0 2px;
		border-top: 1px solid var(--line-strong);
		background: linear-gradient(
			180deg,
			color-mix(in srgb, var(--text) 5%, transparent),
			transparent
		);
		border-radius: 0 0 var(--pop-radius) var(--pop-radius);
	}

	.thick {
		margin: 0;
		border: 1px solid var(--line-strong);
		border-radius: 3px;
		background: color-mix(in srgb, var(--text) 13%, var(--bg));
		box-shadow: var(--shadow-1);
	}

	/* How much is seen, along the line itself. */
	.ledge::after {
		content: '';
		position: absolute;
		left: 0;
		top: -1px;
		width: calc(var(--done) * 100%);
		height: 1px;
		background: var(--glow, var(--accent));
		box-shadow: 0 0 8px var(--glow, var(--accent));
	}

	.sheen::before {
		content: '';
		position: absolute;
		inset: -1px 0 auto;
		height: 1px;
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
