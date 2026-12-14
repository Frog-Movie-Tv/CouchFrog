<script lang="ts">
	// Pip, the mascot, as the site draws it: written into public/ by the
	// frontend's `npm run icons`.
	let { size = 32 }: { size?: number } = $props();
</script>

<img src="/mark.svg" alt="" width={size} height={size} />

<style>
	img {
		display: block;
		filter: drop-shadow(0 2px 6px rgba(0, 0, 0, 0.3));
	}
</style>
