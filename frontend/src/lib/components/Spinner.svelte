<script lang="ts">
	import { settings } from '#lib/settings.svelte';

	interface Props {
		label?: string;
	}
	let { label = 'Loading' }: Props = $props();
</script>

<div class="wrap" role="status" aria-live="polite">
	<img
		class="loading-mark"
		src="/mascots/{settings.current.mascot}.svg"
		width="64"
		height="64"
		alt=""
	/>
	<span class="faint">{label}</span>
</div>

<style>
	.wrap {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 10px;
		padding: 56px 0;
		font-size: 0.85rem;
	}
</style>
