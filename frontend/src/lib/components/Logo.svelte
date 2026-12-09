<script lang="ts">
	import { settings } from '#lib/settings.svelte';
	import { NAME, TONE, family, wordParts, type FontChoice } from '#lib/brand';

	interface Props {
		size?: number;
		/** Show the wordmark beside the mascot. */
		word?: boolean;
		/** Only the brand page sets these, to compare faces side by side. */
		font?: FontChoice;
		tone?: 'one' | 'two';
	}

	let { size = 26, word = false, font, tone = TONE }: Props = $props();

	const src = $derived(`/mascots/${settings.current.mascot}.svg`);
	const [first, second] = wordParts(NAME);
</script>

<span
	class="logo"
	style:--size="{size}px"
	style:--face={font ? family(font) : undefined}
	style:--weight={font?.weight}
	style:--tracking={font ? `${font.tracking}em` : undefined}
>
	<img {src} alt="" width={size} height={size} />
	{#if word}<span class="word"
			>{first}{#if second}<span class:frog={tone === 'two'}>{second}</span>{/if}</span
		>{/if}
</span>

<style>
	.logo {
		display: inline-flex;
		align-items: center;
		gap: 9px;
	}

	img {
		width: var(--size);
		height: var(--size);
		display: block;
		/* A soft pond glow, so the mark sits on dark and light alike. */
		filter: drop-shadow(0 2px 6px rgba(0, 0, 0, 0.35));
	}

	.word {
		font-family: var(--face, var(--font-wordmark));
		font-weight: var(--weight, var(--wordmark-weight));
		letter-spacing: var(--tracking, var(--wordmark-tracking));
		font-size: calc(var(--size) * 0.76);
		line-height: 1;
		white-space: nowrap;
	}

	.frog {
		color: var(--brand-frog);
	}
</style>
