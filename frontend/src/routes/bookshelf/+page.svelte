<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import LibraryBrowser from '#lib/components/LibraryBrowser.svelte';
</script>

<svelte:head>
	<title>{pageTitle('Bookshelf')}</title>
</svelte:head>

<LibraryBrowser books />
