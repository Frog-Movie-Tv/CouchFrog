<script lang="ts">
	/** A title on Home: its picture, its name and one line. Nothing on the
	 *  picture but a round tick, for whoever points at it. */
	import { contextMenu, type MenuSource } from '#lib/menu.svelte';
	import Icon from './Icon.svelte';

	interface Props {
		href: string | null;
		src: string | null;
		name: string;
		line?: string;
		/** A picture that lies down, for an episode; otherwise a cover. */
		wide?: boolean;
		/** Its colour, until the picture is there. */
		tint?: string;
		/** Everything there is to say, for a pointer that rests on it. */
		title?: string;
		/** What a right-click, or a hold, offers. */
		menu?: MenuSource;
		tick?: { label: string; run: () => unknown };
	}

	let { href, src, name, line, wide = false, tint, title, menu, tick }: Props = $props();

	let ticking = $state(false);
	async function press() {
		if (!tick || ticking) return;
		ticking = true;
		try {
			await tick.run();
		} finally {
			ticking = false;
		}
	}
</script>

<div class="cover-card" class:wide use:contextMenu={menu}>
	<a {href} {title}>
		<span class="art" style:--tint={tint}>
			{#if src}<img {src} alt="" loading="lazy" decoding="async" />{/if}
		</span>
		<strong>{name}</strong>
		{#if line}<span class="line">{line}</span>{/if}
	</a>
	{#if tick}
		<button
			class="tick hit"
			class:done={ticking}
			aria-label={tick.label}
			title={tick.label}
			disabled={ticking}
			onclick={press}
		>
			<Icon name="check" size={18} />
		</button>
	{/if}
</div>

<style>
	.cover-card {
		position: relative;
		min-width: 0;
	}

	a {
		display: block;
		color: inherit;
		text-decoration: none;
	}

	.art {
		display: block;
		aspect-ratio: 2 / 3;
		border-radius: 12px;
		overflow: hidden;
		background: var(--tint, var(--bg-elev-2));
	}

	.wide .art {
		aspect-ratio: 16 / 10;
	}

	img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
		transition: filter var(--fast) var(--ease);
	}

	.cover-card:hover img {
		filter: brightness(1.12);
	}

	strong,
	.line {
		display: block;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	strong {
		margin-top: 13px;
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 21px;
	}

	.line {
		font-size: 0.875rem;
		line-height: 20px;
		color: var(--text-dim);
	}

	.tick {
		position: absolute;
		top: 10px;
		right: 10px;
		display: grid;
		place-items: center;
		width: 40px;
		height: 40px;
		padding: 0;
		border: 0;
		border-radius: 50%;
		background: rgb(5 6 11 / 0.88);
		color: #fff;
		opacity: 0;
		cursor: pointer;
		transition: opacity var(--fast) var(--ease);
	}

	.cover-card:hover .tick,
	.tick:focus-visible,
	.tick.done {
		opacity: 1;
	}

	.tick:hover,
	.tick.done {
		background: #fff;
		color: #05060b;
	}

	@media (hover: none) {
		.tick {
			opacity: 1;
		}
	}

	@media (max-width: 760px) {
		strong {
			margin-top: 10px;
		}
	}
</style>
