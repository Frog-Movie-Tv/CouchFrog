<script lang="ts">
	/**
	 * Someone with no portrait: a blurred, darkened crop of the title's
	 * backdrop, cropped differently for every name so a row of them never
	 * looks like one picture repeated, under their initials in the wordmark
	 * face. With no backdrop, a soft gradient seeded from the name.
	 */
	interface Props {
		name: string;
		/** The title's backdrop, already sized; a small one is enough. */
		backdrop?: string | null;
		/** "Actor", "Director", …; left out where the box is too small. */
		badge?: string;
	}

	let { name, backdrop = null, badge }: Props = $props();

	/** A small, steady number from a name (FNV-1a). */
	function seed(text: string): number {
		let h = 0x811c9dc5;
		for (const ch of text) {
			h ^= ch.codePointAt(0) ?? 0;
			h = Math.imul(h, 0x01000193);
		}
		return h >>> 0;
	}

	/** Up to two initials, by grapheme, so an accented or emoji name stays whole. */
	function initials(full: string): string {
		const words = full.trim().split(/\s+/).filter(Boolean);
		const first = (w: string) => {
			const seg = new Intl.Segmenter(undefined, { granularity: 'grapheme' });
			return seg.segment(w)[Symbol.iterator]().next().value?.segment ?? '';
		};
		if (!words.length) return '';
		if (words.length === 1) return first(words[0]).toUpperCase();
		return (first(words[0]) + first(words[words.length - 1])).toUpperCase();
	}

	const n = $derived(seed(name));
	const letters = $derived(initials(name));
	// Where the crop sits, and the hue of the fallback, both from the name.
	const x = $derived(n % 101);
	const y = $derived((n >>> 8) % 101);
	const hue = $derived((n >>> 16) % 360);
</script>

<span class="monogram" class:plain={!backdrop} style:--x="{x}%" style:--y="{y}%" style:--hue={hue}>
	{#if backdrop}<img src={backdrop} alt="" loading="lazy" />{/if}
	<span class="letters" aria-hidden="true">{letters}</span>
	{#if badge}<span class="badge">{badge}</span>{/if}
</span>

<style>
	.monogram {
		position: relative;
		display: grid;
		place-items: center;
		width: 100%;
		height: 100%;
		overflow: hidden;
		border-radius: inherit;
		background: #0c1411;
		container-type: inline-size;
	}

	img {
		position: absolute;
		inset: -12%;
		width: 124%;
		height: 124%;
		object-fit: cover;
		object-position: var(--x) var(--y);
		transform: scale(1.9);
		transform-origin: var(--x) var(--y);
		filter: blur(9px) saturate(0.9) brightness(0.58);
	}

	.plain {
		background:
			radial-gradient(120% 90% at 20% 10%, hsl(var(--hue) 45% 38% / 0.9), transparent 60%),
			radial-gradient(120% 100% at 90% 100%, hsl(calc(var(--hue) + 50) 40% 22%), transparent 70%),
			#101815;
	}

	.letters {
		position: relative;
		color: rgb(255 255 255 / 0.92);
		font-family: var(--font-wordmark);
		font-weight: var(--wordmark-weight);
		letter-spacing: var(--wordmark-tracking);
		font-size: 34cqi;
		line-height: 1;
		text-shadow: 0 2px 18px rgb(0 0 0 / 0.45);
	}

	.badge {
		position: absolute;
		left: 6px;
		bottom: 6px;
		max-width: calc(100% - 12px);
		padding: 2px 7px;
		border-radius: var(--radius-pill);
		background: rgb(0 0 0 / 0.5);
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
