<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { goto } from '$app/navigation';
	import Spinner from '#lib/components/Spinner.svelte';

	// The diary is the Activity page's Diary view now; old links and bookmarks land there.
	$effect(() => {
		void goto('/activity?view=diary', { replace: true });
	});
</script>

<svelte:head><title>{pageTitle('Diary')}</title></svelte:head>

<Spinner label="Opening your diary" />
