<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import LibraryBrowser from '#lib/components/LibraryBrowser.svelte';
</script>

<svelte:head>
	<title>{pageTitle('Library')}</title>
</svelte:head>

<LibraryBrowser />
