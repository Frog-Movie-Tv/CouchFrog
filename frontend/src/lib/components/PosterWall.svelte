<script lang="ts">
	/**
	 * Covers in tilted columns that drift past one another, behind the front
	 * page's heading. Decoration: the same titles are links in the rows under
	 * it. Each column is its covers twice, so the drift has no seam.
	 */
	import { img } from '#lib/api';

	let { posters }: { posters: string[] } = $props();

	const COLUMNS = 5;
	const columns = $derived(
		Array.from({ length: COLUMNS }, (_, c) => posters.filter((_, i) => i % COLUMNS === c))
	);
</script>

<div class="wall" aria-hidden="true">
	{#if posters.length >= COLUMNS * 3}
		<div class="tilt">
			{#each columns as column, c (c)}
				<div class="column" style:--c={c}>
					{#each [...column, ...column] as path, i (i)}
						<img
							src={img(path, 'w342')}
							srcset="{img(path, 'w185')} 185w, {img(path, 'w342')} 342w"
							sizes="(max-width: 1000px) 112px, 176px"
							alt=""
							decoding="async"
						/>
					{/each}
				</div>
			{/each}
		</div>
	{/if}
</div>

<style>
	.wall {
		position: absolute;
		overflow: hidden;
		pointer-events: none;
	}

	.tilt {
		position: absolute;
		inset: -30% -12%;
		display: flex;
		justify-content: center;
		gap: var(--wall-gap, 16px);
		transform: rotate(9deg);
		animation: arrive 0.9s var(--ease) both;
	}

	/* Two runs of covers, moved by exactly one: the end looks like the start. */
	.column {
		flex: none;
		width: var(--wall-cover, 176px);
		height: max-content;
		animation: drift calc(70s + var(--c) * 9s) linear infinite;
	}

	.column:nth-child(even) {
		animation-direction: reverse;
	}

	.column img {
		display: block;
		width: 100%;
		aspect-ratio: 2 / 3;
		margin-bottom: var(--wall-gap, 16px);
		border-radius: 14px;
		background: var(--bg-elev-2);
		object-fit: cover;
		box-shadow: 0 14px 34px rgb(0 0 0 / 0.45);
	}

	@keyframes drift {
		to {
			transform: translateY(-50%);
		}
	}

	@keyframes arrive {
		from {
			opacity: 0;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.tilt,
		.column {
			animation: none;
		}
	}
</style>
