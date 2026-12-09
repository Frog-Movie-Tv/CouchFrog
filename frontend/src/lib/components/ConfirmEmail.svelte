<script lang="ts">
	/**
	 * A line at the top of every page until the account's email is confirmed.
	 * Until then nobody else sees the account, so it says so plainly.
	 */
	import { api } from '#lib/api';
	import Icon from '#lib/components/Icon.svelte';
	import { session } from '#lib/session.svelte';
	import { toasts } from '#lib/toast.svelte';

	let sent = $state(false);
	let busy = $state(false);

	async function resend() {
		busy = true;
		try {
			await api.resendVerification();
			sent = true;
		} catch (e) {
			toasts.error(e);
		} finally {
			busy = false;
		}
	}
</script>

{#if session.authenticated && session.status?.verified === false}
	<div class="confirm" role="status">
		<Icon name="envelope" size={16} />
		<span>
			{sent
				? 'Sent. Open the link in the email to finish.'
				: 'Confirm your email so others can find you and see what you watch.'}
		</span>
		{#if !sent}
			<button class="btn ghost" disabled={busy} onclick={resend}>Send again</button>
		{/if}
		<a class="btn ghost" href="/settings#account">Change email</a>
	</div>
{/if}

<style>
	.confirm {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: center;
		gap: 6px 12px;
		margin: 8px var(--page-pad) 0;
		padding: 8px 14px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
		font-size: 0.86rem;
	}

	.confirm :global(svg) {
		color: var(--accent);
	}

	.btn {
		min-height: 30px;
		padding: 0 10px;
		font-size: 0.8rem;
	}
</style>
