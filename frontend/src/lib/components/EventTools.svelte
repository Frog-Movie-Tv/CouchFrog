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

<!-- A bar along the foot of the event's card: darker than the picture, so
     it reads as the administrator's and not the event's own. -->
<div class="tools" aria-label="Administration">
	{#if pinning}
		<DatePicker time label="Moment it opens" placeholder="Choose a moment" bind:value={moment} />
		<span class="space"></span>
		<button class="btn small primary hit" onclick={() => pin()} disabled={!moment}>Pin</button>
		<button class="btn small hit" onclick={() => (pinning = false)}>Cancel</button>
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
		<span class="space"></span>
		<span class="only">Administrators only</span>
		<button
			class="btn small hit"
			aria-label={e.pinned ? 'Change moment' : 'Pin a moment'}
			onclick={() => {
				moment = e.pinned ? local(e.zero) : '';
				pinning = true;
			}}
		>
			<Icon name="calendar" size={14} />
			<span class="wide">{e.pinned ? 'Change moment' : 'Pin a moment'}</span>
			<span class="narrow">{e.pinned ? 'Change' : 'Pin'}</span>
		</button>
		{#if e.pinned}
			<button class="btn small hit" onclick={() => pin(true)}>Unpin</button>
		{/if}
		<button class="btn small danger hit" aria-label="Remove" onclick={remove}>
			<Icon name="trash" size={14} />
			<span class="wide">Remove</span>
		</button>
	{/if}
</div>

<style>
	.tools {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px 10px;
		min-height: 52px;
		padding: 10px 20px;
		background: var(--on-picture);
		/* On the event's picture, so light in every theme. */
		color: #fff;
	}

	.tools .btn:not(.primary) {
		color: inherit;
	}

	.switch {
		display: flex;
		align-items: center;
		gap: 10px;
		font-size: 0.78125rem;
		font-weight: 500;
		cursor: pointer;
	}

	/* A size down from a setting's switch: this one shares a bar with buttons. */
	.switch .toggle-switch {
		width: 40px;
		height: 24px;
	}

	.switch .toggle-switch::after {
		width: 18px;
		height: 18px;
	}

	.switch .toggle-switch:checked::after {
		transform: translateX(16px);
	}

	.space {
		flex: 1;
	}

	.only {
		font-size: 0.71875rem;
		color: var(--text-faint);
	}

	/* The small size everywhere, a phone too: five things share this bar.
	   `.hit` keeps the finger's 44 px around each. */
	.tools .btn.small {
		min-height: 32px;
		min-width: 32px;
	}

	.tools .btn.danger {
		color: var(--status-dropped);
		border-color: color-mix(in srgb, var(--status-dropped) 55%, transparent);
	}

	.narrow {
		display: none;
	}

	.tools :global(.date-field) {
		width: auto;
	}

	@media (max-width: 760px) {
		.tools {
			min-height: 50px;
			padding: 9px 14px;
		}

		.only,
		.wide {
			display: none;
		}

		.narrow {
			display: inline;
		}

		.tools .btn.danger {
			width: 32px;
			padding: 0;
		}
	}
</style>
