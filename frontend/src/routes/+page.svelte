<script lang="ts">
	/** Home for an account; the front page for everyone else. Each sets its title. */
	import HomeFeed from '#lib/components/HomeFeed.svelte';
	import Landing from '#lib/components/Landing.svelte';
	import { session } from '#lib/session.svelte';
</script>

{#if session.authenticated}
	<HomeFeed />
{:else}
	<Landing />
{/if}
