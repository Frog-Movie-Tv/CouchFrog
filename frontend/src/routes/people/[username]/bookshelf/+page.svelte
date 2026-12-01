<script lang="ts">
	import { page } from '$app/state';
	import LibraryBrowser from '#lib/components/LibraryBrowser.svelte';
	import ProfileShell from '#lib/components/ProfileShell.svelte';

	const username = $derived(page.params.username ?? '');
</script>

<ProfileShell tab="bookshelf">
	{#key username}
		<LibraryBrowser owner={username} embedded books />
	{/key}
</ProfileShell>
