<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import { announcements } from '#lib/announcement.svelte';

	/** What the administrators have to say to everyone, until it is closed. */
	const up = $derived(announcements.showing);
</script>

{#if up}
	<div class="note" role="status">
		<span class="tile" aria-hidden="true"><Icon name="info" size={17} /></span>
		<p>{up.text}</p>
		<button class="close hit" aria-label="Close" onclick={() => announcements.close()}>
			<Icon name="x" size={16} />
		</button>
	</div>
{/if}

<style>
	.note {
		position: fixed;
		z-index: 50;
		/* The corner, over any toast: it can stay for days, and up there it hid
		   the page's name. */
		bottom: calc(18px + var(--toasts-tall, 0px));
		left: 18px;
		width: min(420px, calc(100vw - 36px));
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 11px 13px;
		border-radius: var(--radius);
		background: var(--bg-float);
		border: 1px solid color-mix(in srgb, var(--accent) 40%, transparent);
		box-shadow: var(--shadow-2);
	}

	.tile {
		flex: none;
		display: grid;
		place-items: center;
		width: 32px;
		height: 32px;
		border-radius: 9px;
		color: var(--accent-tint);
		background: color-mix(in srgb, var(--accent) 16%, transparent);
	}

	p {
		flex: 1;
		min-width: 0;
		margin: 0;
		font-size: 0.88rem;
		line-height: 1.4;
		color: var(--text);
	}

	.close {
		flex: none;
		display: grid;
		place-items: center;
		background: none;
		border: none;
		color: var(--text-faint);
		cursor: pointer;
		padding: 4px;
	}

	.close:hover {
		color: var(--text);
	}

	/* On a phone it stands over the tab bar, as the update banner does. */
	@media (max-width: 760px) {
		.note {
			bottom: calc(
				92px + env(safe-area-inset-bottom, 0px) + var(--dock-lift, 0px) + var(--toasts-tall, 0px)
			);
			left: 20px;
			width: calc(100vw - 40px);
		}
	}
</style>
