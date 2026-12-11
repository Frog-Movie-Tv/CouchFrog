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

	/* The mascots with open eyes blink now and then. Every one has its eyes
	   in the same place (`scripts/mascots.mjs`: centres 19 and 45 across, 20
	   down, on a 64 grid), so a lid is a skin-coloured disc drawn over each,
	   and this is its radius. Closed eyes, glasses and the bow, which lies
	   over the eyes' edge, have none. */
	const LIDS: Record<string, number> = { classic: 8.4, popcorn: 8.4, sprout: 8.4, starry: 8.9 };
	const lid = $derived(LIDS[settings.current.mascot]);
	const [first, second] = wordParts(NAME);
</script>

<span
	class="logo"
	style:--size="{size}px"
	style:--face={font ? family(font) : undefined}
	style:--weight={font?.weight}
	style:--tracking={font ? `${font.tracking}em` : undefined}
>
	<span class="mark">
		<img {src} alt="" width={size} height={size} />
		{#if lid}
			<i class="lid" style:--r={lid} style:--cx="19"></i>
			<i class="lid" style:--r={lid} style:--cx="45"></i>
		{/if}
	</span>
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

	.mark {
		position: relative;
		flex: none;
		width: var(--size);
		height: var(--size);
	}

	img {
		width: var(--size);
		height: var(--size);
		display: block;
		/* A soft pond glow, so the mark sits on dark and light alike. */
		filter: drop-shadow(0 2px 6px rgba(0, 0, 0, 0.35));
	}

	/* An eye's outline, on the drawing's 64 grid; the lid inside it comes
	   down from the top and goes back up. */
	.lid {
		--u: calc(var(--size) / 64);
		position: absolute;
		left: calc((var(--cx) - var(--r)) * var(--u));
		top: calc((20 - var(--r)) * var(--u));
		width: calc(var(--r) * 2 * var(--u));
		height: calc(var(--r) * 2 * var(--u));
		border-radius: 50%;
		overflow: hidden;
		pointer-events: none;
	}

	.lid::before {
		content: '';
		position: absolute;
		inset: 0;
		/* The skin where the eyes are, and the crease a closed lid leaves. */
		background: linear-gradient(#8fdd7e, #78cb6d);
		box-shadow: inset 0 calc(var(--u) * -1.6) 0 #2f7d46;
		translate: 0 -102%;
	}

	@media (prefers-reduced-motion: no-preference) {
		.lid::before {
			animation: blink 9s linear infinite;
		}
	}

	/* One blink, a pause, then two quick ones: a lid on a fixed beat reads as
	   a machine. Each takes about a sixth of a second. */
	@keyframes blink {
		0%,
		38% {
			translate: 0 -102%;
		}
		38.9% {
			translate: 0 0;
		}
		40%,
		84% {
			translate: 0 -102%;
		}
		84.9% {
			translate: 0 0;
		}
		86% {
			translate: 0 -102%;
		}
		87.6% {
			translate: 0 -102%;
		}
		88.5% {
			translate: 0 0;
		}
		89.6%,
		100% {
			translate: 0 -102%;
		}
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
