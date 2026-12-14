<script lang="ts">
	import { NAME } from '#lib/brand';
	import Icon from '#lib/components/Icon.svelte';
	import { install } from '#lib/install.svelte';

	/* The app on a home screen or a desktop, from here whenever someone asks;
	   the guide itself comes by on its own from the third visit. */
	const standalone = $derived(
		typeof window !== 'undefined' &&
			(window.matchMedia?.('(display-mode: standalone)').matches ||
				(navigator as { standalone?: boolean }).standalone === true)
	);
	const way = $derived(install.way);
</script>

<div class="install list-pane">
	<div class="top">
		<span class="pip" aria-hidden="true"><Icon name="download" size={26} /></span>
		<span class="label">
			<strong>The app</strong>
			<span class="faint">
				{#if standalone || install.installed}
					Installed on this device.
				{:else if way}
					{NAME} in its own window, with notifications.
				{:else}
					This browser can't install apps. Chrome, Edge and Safari can.
				{/if}
			</span>
		</span>
		{#if way && !standalone}
			<button class="btn" onclick={() => (way === 'prompt' ? install.install() : install.show())}>
				Install
			</button>
		{/if}
	</div>
</div>

<style>
	.install {
		margin-top: 14px;
	}

	.top {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 12px;
		padding: 15px 18px;
	}

	.label {
		flex: 1 1 12em;
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}

	.label .faint {
		font-size: 0.82rem;
	}

	.pip {
		flex: none;
		width: 44px;
		height: 44px;
		display: grid;
		place-items: center;
		color: var(--accent);
	}
</style>
