<script lang="ts">
	import Select from '#lib/components/Select.svelte';
	import { announcements } from '#lib/announcement.svelte';
	import { api } from '#lib/api';
	import { clockTime, relativeDate } from '#lib/format';
	import { toasts } from '#lib/toast.svelte';

	/** Administration → Announcement: one line over every page, for everyone. */
	let { onchange }: { onchange?: () => void } = $props();

	/** The server's limit. */
	const MOST = 200;
	const HOUR = 3_600_000;
	const FOR = [
		{ value: '1', label: 'For an hour' },
		{ value: '6', label: 'For 6 hours' },
		{ value: '24', label: 'For a day' },
		{ value: '72', label: 'For 3 days' },
		{ value: '168', label: 'For a week' },
		{ value: '', label: 'Until you take it down' }
	];

	let text = $state('');
	let hours = $state('24');
	let busy = $state(false);

	const up = $derived(announcements.current);

	async function announce(event: SubmitEvent) {
		event.preventDefault();
		if (!text.trim()) return;
		busy = true;
		try {
			const ends = hours ? new Date(Date.now() + Number(hours) * HOUR).toISOString() : null;
			announcements.set((await api.announce(text.trim(), ends)).announcement);
			text = '';
			toasts.push('Your announcement is up');
			onchange?.();
		} catch (e) {
			toasts.error(e);
		} finally {
			busy = false;
		}
	}

	async function takeDown() {
		const was = up;
		if (!was) return;
		busy = true;
		try {
			await api.takeDownAnnouncement();
			announcements.set(null);
			onchange?.();
			toasts.undoable('The announcement is down', async () => {
				announcements.set((await api.announce(was.text, was.ends_at)).announcement);
				onchange?.();
			});
		} catch (e) {
			toasts.error(e);
		} finally {
			busy = false;
		}
	}
</script>

{#if up}
	<div class="up">
		<p>{up.text}</p>
		<span class="faint">
			{up.ends_at ? `Up until ${relativeDate(up.ends_at)}, ${clockTime(up.ends_at)}` : 'Up for now'}
		</span>
		<button class="btn small" disabled={busy} onclick={takeDown}>Take down</button>
	</div>
{/if}

<form onsubmit={announce}>
	<label>
		<span class="sr-only">Announcement</span>
		<textarea
			class="input"
			rows="2"
			maxlength={MOST}
			placeholder="Everyone sees this at the top of every page."
			bind:value={text}></textarea>
	</label>
	<div class="row">
		<Select
			compact
			label="How long it stays"
			value={hours}
			options={FOR}
			onchange={(v) => (hours = v)}
		/>
		<button class="btn primary small" disabled={busy || !text.trim()}>
			{up ? 'Replace' : 'Announce'}
		</button>
	</div>
</form>

<style>
	.up {
		display: grid;
		justify-items: start;
		gap: 6px;
		margin-bottom: 14px;
		padding: 12px 14px;
		border-radius: var(--radius);
		background: var(--bg-elev-2);
		font-size: 0.875rem;
	}

	.up p {
		margin: 0;
	}

	.up .faint {
		font-size: 0.75rem;
	}

	form {
		display: grid;
		gap: 10px;
	}

	textarea {
		width: 100%;
		min-height: 64px;
		resize: vertical;
		font: inherit;
		font-size: 0.875rem;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 10px;
	}
</style>
