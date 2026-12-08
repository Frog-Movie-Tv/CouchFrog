<script lang="ts">
	/**
	 * A picture borrowed for someone or something that has none of its own:
	 * the poster of their best-known title, with a small word saying what
	 * they are, so it never reads as the title itself. Fills its box.
	 */
	interface Props {
		/** The borrowed poster, already sized. */
		src: string;
		/** "Actor", "Studio", …; left out where the box is too small. */
		badge?: string;
	}

	let { src, badge }: Props = $props();
</script>

<span class="stand-in">
	<img {src} alt="" loading="lazy" />
	{#if badge}<span class="badge">{badge}</span>{/if}
</span>

<style>
	.stand-in {
		position: relative;
		display: block;
		width: 100%;
		height: 100%;
		overflow: hidden;
		border-radius: inherit;
	}

	img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		/* Quieter than a real portrait, so the two never look alike. */
		filter: saturate(0.75) brightness(0.8);
	}

	.badge {
		position: absolute;
		left: 6px;
		bottom: 6px;
		max-width: calc(100% - 12px);
		padding: 2px 7px;
		border-radius: var(--radius-pill);
		background: rgb(0 0 0 / 0.58);
		backdrop-filter: blur(6px);
		color: #fff;
		font-size: 0.64rem;
		font-weight: 600;
		line-height: 1.5;
		letter-spacing: 0.01em;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
