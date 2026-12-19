<script lang="ts">
	import { api } from '#lib/api';
	import { toasts } from '#lib/toast.svelte';
	import type { EventSummary } from '#lib/types';
	import DatePicker from './DatePicker.svelte';
	import Icon from './Icon.svelte';

	/*
	 * An event's tools, for administrators only, under it on the Events page.
	 * Events make themselves from the films in cinemas and coming to them;
	 * here one is switched off for everyone, pinned to one moment, or removed,
	 * which keeps it away while its film still shows.
	 */

	let {
		e,
		onchanged,
		onremoved
	}: {
		e: EventSummary;
		/** Something about it changed: read the list again. */
		onchanged: () => void | Promise<void>;
		/** It went, and came back if Undo was pressed (`onchanged` then). */
		onremoved: (slug: string) => void;
	} = $props();

	/** An ISO moment as a local date field reads it. */
	function local(iso: string): string {
		const d = new Date(iso);
		const p = (n: number) => String(n).padStart(2, '0');
		return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
	}

	let pinning = $state(false);
	let moment = $state('');
	let busy = $state(false);

	async function toggle() {
		const on = e.on === false;
		busy = true;
		try {
			await api.setEventOn(e.slug, on);
			toasts.push(
				on ? `${e.title.name} is on for everyone` : `${e.title.name} is off for everyone`
			);
			await onchanged();
		} catch (err) {
			toasts.error(err);
		} finally {
			busy = false;
		}
	}

	async function pin(clear = false) {
		const typed = clear ? '' : moment;
		try {
			await api.pinEvent(e.slug, typed ? new Date(typed).toISOString() : null);
			toasts.push(
				typed
					? `Pinned to ${new Date(typed).toLocaleString('en-GB')}`
					: 'Back to midnight, where each person is'
			);
			pinning = false;
			await onchanged();
		} catch (err) {
			toasts.error(err);
		}
	}

	async function remove() {
		try {
			await api.removeEvent(e.slug);
			onremoved(e.slug);
			toasts.undoable(`${e.title.name} is no longer an event`, async () => {
				await api.restoreEvent(e.slug);
				await onchanged();
			});
		} catch (err) {
			toasts.error(err);
		}
	}
</script>

<div class="tools" aria-label="Administration">
	{#if pinning}
		<DatePicker time label="Moment it opens" placeholder="Choose a moment" bind:value={moment} />
		<button class="btn small primary" onclick={() => pin()} disabled={!moment}>Pin</button>
		<button class="btn small ghost" onclick={() => (pinning = false)}>Cancel</button>
	{:else}
		<label class="switch">
			<input
				type="checkbox"
				class="toggle-switch"
				checked={e.on !== false}
				disabled={busy}
				aria-label="{e.title.name} for everyone"
				onchange={toggle}
			/>
			<span>{e.on === false ? 'Off for everyone' : 'On for everyone'}</span>
		</label>
		<button
			class="btn small ghost"
			onclick={() => {
				moment = e.pinned ? local(e.zero) : '';
				pinning = true;
			}}
		>
			<Icon name="calendar" size={14} />
			{e.pinned ? 'Change moment' : 'Pin a moment'}
		</button>
		{#if e.pinned}
			<button class="btn small ghost" onclick={() => pin(true)}>Unpin</button>
		{/if}
		<button class="btn small danger" onclick={remove}>
			<Icon name="trash" size={14} />
			Remove
		</button>
	{/if}
</div>

<style>
	.tools {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px 8px;
		padding: 0 10px;
	}

	.switch {
		display: flex;
		align-items: center;
		gap: 8px;
		margin-right: auto;
		font-size: 0.82rem;
		font-weight: 600;
		color: var(--text-dim);
		cursor: pointer;
	}

	.tools :global(.date-field) {
		width: auto;
	}
</style>
