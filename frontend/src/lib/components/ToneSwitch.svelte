<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import { currentTone, settings } from '#lib/settings.svelte';

	/** Light or dark, for whoever is not signed in: an account has its themes
	 *  in Settings. */
	const light = $derived(currentTone() === 'light');
</script>

<button
	class="btn icon"
	role="switch"
	aria-checked={light}
	aria-label="Light theme"
	title={light ? 'Switch to dark' : 'Switch to light'}
	onclick={() => settings.visitorTone(light ? 'dark' : 'light')}
>
	<Icon name={light ? 'moon' : 'sun'} size={18} />
</button>
