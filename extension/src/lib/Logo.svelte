<script lang="ts">
	import { NAME } from './brand';

	// The site's own logo, the mascot and the wordmark's letters as outlines,
	// written into public/ by the frontend's `npm run icons`; the light
	// version on a light screen.
	let { height = 26 }: { height?: number } = $props();
</script>

<picture>
	<source srcset="/logo-light.svg" media="(prefers-color-scheme: light)" />
	<img src="/logo.svg" alt={NAME} {height} style:height="{height}px" />
</picture>

<style>
	img {
		display: block;
		width: auto;
	}
</style>
