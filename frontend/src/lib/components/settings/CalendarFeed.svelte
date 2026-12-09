<script lang="ts">
	import { onDestroy } from 'svelte';
	import { api } from '#lib/api';
	import Icon from '#lib/components/Icon.svelte';
	import { relativeDate } from '#lib/format';
	import { toasts } from '#lib/toast.svelte';
	import type { CalendarFeedStatus } from '#lib/types';

	/**
	 * A private address for any calendar app: what you follow, kept up to
	 * date. Shown once when made; a new one shuts the old.
	 */
	let status = $state<CalendarFeedStatus | null>(null);
	let url = $state<string | null>(null);
	let busy = $state(false);
	let pending: ReturnType<typeof setTimeout> | null = null;

	/** Long enough to press Undo, as a revoked token waits. */
	const OFF_AFTER = 6000;

	api
		.calendarFeed()
		.then((s) => (status = s))
		.catch(toasts.error);

	async function make() {
		busy = true;
		try {
			const made = await api.renewCalendarFeed();
			url = made.url;
			status = await api.calendarFeed();
		} catch (e) {
			toasts.error(e);
		} finally {
			busy = false;
		}
	}

	async function copy() {
		if (!url) return;
		try {
			await navigator.clipboard.writeText(url);
			toasts.push('Address copied');
		} catch {
			toasts.push('Select the address and copy it', 'error');
		}
	}

	function sendOff() {
		pending = null;
		api.removeCalendarFeed().catch((e) => {
			toasts.error(e);
			api.calendarFeed().then((s) => (status = s));
		});
	}

	function turnOff() {
		const was = status;
		status = { on: false };
		url = null;
		pending = setTimeout(sendOff, OFF_AFTER);
		toasts.undoable('Calendar feed turned off', () => {
			if (pending === null) return;
			clearTimeout(pending);
			pending = null;
			status = was;
		});
	}

	/** Turning it off never waits on a page that is going away. */
	function flush() {
		if (pending === null) return;
		clearTimeout(pending);
		pending = null;
		void fetch('/api/account/calendar', {
			method: 'DELETE',
			credentials: 'same-origin',
			keepalive: true
		});
	}

	$effect(() => {
		window.addEventListener('pagehide', flush);
		return () => window.removeEventListener('pagehide', flush);
	});
	onDestroy(flush);
</script>

<div class="feed list-pane">
	<div class="row">
		<div class="top">
			<span class="pip" aria-hidden="true"><Icon name="calendar" size={26} /></span>
			<span class="label">
				<strong>Calendar feed</strong>
				<span class="faint">
					{#if status?.on}
						{status.last_read_at
							? `Last read ${relativeDate(status.last_read_at)}`
							: `Made ${relativeDate(status.created_at ?? '')}, not read yet`}
					{:else}
						What you follow, in Google Calendar, Outlook or Apple Calendar.
					{/if}
				</span>
			</span>
			{#if status?.on}
				<button class="btn" disabled={busy} onclick={make}>New address</button>
				<button class="btn ghost danger" onclick={turnOff}>Turn off</button>
			{:else if status}
				<button class="btn" disabled={busy} onclick={make}>Get an address</button>
			{/if}
		</div>

		{#if url}
			<div class="fresh" role="status">
				<span class="faint">
					Subscribe to it from your calendar app. It’s shown only once, and anyone with it sees what
					you follow.
				</span>
				<div class="secret">
					<code data-testid="calendar-address">{url}</code>
					<button class="btn small" onclick={copy}><Icon name="copy" size={15} /> Copy</button>
				</div>
			</div>
		{/if}
	</div>
</div>

<style>
	.feed {
		margin-top: 14px;
	}

	.row {
		display: flex;
		flex-direction: column;
		gap: 16px;
		padding: 15px 18px;
	}

	.top {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 12px;
	}

	.top .label {
		flex: 1 1 12em;
	}

	.pip {
		flex: none;
		width: 44px;
		height: 44px;
		display: grid;
		place-items: center;
		color: var(--accent);
	}

	.label {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}

	.label .faint {
		font-size: 0.82rem;
	}

	.fresh {
		margin-left: 56px;
		display: flex;
		flex-direction: column;
		gap: 8px;
		padding: 12px;
		border-radius: var(--radius-sm);
		border: 1px solid color-mix(in srgb, var(--accent) 40%, var(--line));
		background: var(--bg-elev-2);
		font-size: 0.86rem;
	}

	.secret {
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
	}

	.secret code {
		flex: 1;
		min-width: 0;
		padding: 8px 10px;
		border-radius: var(--radius-sm);
		background: var(--bg);
		font-size: 0.8rem;
		user-select: all;
		overflow-wrap: anywhere;
	}

	@media (max-width: 600px) {
		.fresh {
			margin-left: 0;
		}
	}
</style>
