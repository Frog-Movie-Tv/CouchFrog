<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { goto } from '$app/navigation';
	import { session } from '#lib/session.svelte';
	import Spinner from '#lib/components/Spinner.svelte';

	// Your badges live on your profile's Badges tab; this is the short way there.
	$effect(() => {
		const name = session.status?.username;
		if (name) void goto(`/people/${encodeURIComponent(name)}/badges`, { replaceState: true });
	});
</script>

<svelte:head><title>{pageTitle('Badges')}</title></svelte:head>

<Spinner label="Opening your badges" />
