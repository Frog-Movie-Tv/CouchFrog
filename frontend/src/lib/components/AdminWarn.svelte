<script lang="ts">
	import Icon from './Icon.svelte';
	import { backCloses } from '#lib/layers.svelte';
	import { fly, fade } from 'svelte/transition';
	import { api } from '#lib/api';
	import { session } from '#lib/session.svelte';
	import { toasts } from '#lib/toast.svelte';

	/**
	 * Warning a member: what they have to change, in the moderator's own
	 * words. It lands in their notifications and their email, and does not
	 * say who sent it.
	 */
	let {
		person,
		open = $bindable(false),
		onsent
	}: {
		person: { id: number; username: string } | null;
		open?: boolean;
		onsent?: () => void;
	} = $props();

	/** The server's limit. */
	const MOST = 500;

	let message = $state('');
	let sending = $state(false);
	let field: HTMLTextAreaElement | undefined = $state();

	// Each time it opens, it starts empty.
	$effect(() => {
		if (open) {
			message = '';
			queueMicrotask(() => field?.focus());
		}
	});

	const ready = $derived(message.trim().length > 0);

	function close() {
		if (!sending) open = false;
	}

	async function send(event: SubmitEvent) {
		event.preventDefault();
		if (!person || !ready) return;
		sending = true;
		try {
			await api.warn(person.id, message.trim());
			toasts.push(`${person.username} has been warned`);
			open = false;
			onsent?.();
		} catch (e) {
			toasts.error(e);
		} finally {
			sending = false;
		}
	}

	backCloses(() => open, close);

	function onKey(event: KeyboardEvent) {
		if (open && event.key === 'Escape') {
			event.preventDefault();
			close();
		}
	}
</script>

<svelte:window onkeydown={onKey} />

{#if open && person}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="scrim" transition:fade={{ duration: 120 }} onclick={close}></div>

	<div
		class="dialog"
		role="dialog"
		aria-modal="true"
		aria-labelledby="warn-title"
		transition:fly={{ y: 16, duration: 180 }}
	>
		<button class="btn ghost small close" aria-label="Close" onclick={close}>
			<Icon name="x" size={16} />
		</button>
		<form onsubmit={send}>
			<h2 id="warn-title">Warn {person.username}</h2>
			<p class="muted">
				They get this in their notifications{session.status?.mail ? ' and by email' : ''}. Your name
				is not on it.
			</p>

			<label class="what">
				<span>What has to change?</span>
				<textarea
					bind:this={field}
					class="input"
					rows="4"
					maxlength={MOST}
					placeholder="What was wrong, and what to do about it."
					bind:value={message}></textarea>
				<small class="faint count">{message.length} / {MOST}</small>
			</label>

			<div class="actions">
				<button type="button" class="btn ghost" onclick={close} disabled={sending}>Cancel</button>
				<button type="submit" class="btn primary" disabled={!ready || sending}>
					{sending ? 'Sending…' : 'Send warning'}
				</button>
			</div>
		</form>
	</div>
{/if}

<style>
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 95;
		background: rgba(0, 0, 0, 0.55);
	}

	.dialog {
		position: fixed;
		z-index: 96;
		left: 50%;
		top: 50%;
		transform: translate(-50%, -50%);
		width: min(440px, calc(100vw - 28px));
		max-height: calc(100dvh - 40px);
		overflow-y: auto;
		padding: 22px;
		border-radius: var(--radius-lg);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-3);
	}

	h2 {
		font-size: 1.2rem;
	}

	.muted {
		margin-top: 6px;
		font-size: 0.86rem;
	}

	.what {
		display: flex;
		flex-direction: column;
		gap: 6px;
		margin: 18px 0 14px;
		font-size: 0.84rem;
		font-weight: 650;
		color: var(--text-dim);
	}

	textarea {
		resize: vertical;
		min-height: 110px;
		font: inherit;
		font-weight: 400;
		font-size: 0.92rem;
		color: var(--text);
	}

	.count {
		align-self: flex-end;
		font-weight: 400;
		font-size: 0.74rem;
	}

	.actions {
		display: flex;
		justify-content: flex-end;
		gap: 10px;
	}

	.close {
		position: absolute;
		top: 12px;
		right: 12px;
	}

	/* A phone gets a sheet along the bottom, in reach of a thumb. */
	@media (max-width: 600px) {
		.dialog {
			top: auto;
			bottom: 0;
			transform: translateX(-50%);
			width: 100vw;
			max-height: 88dvh;
			overflow-y: auto;
			padding: 26px 20px calc(20px + env(safe-area-inset-bottom));
			border-radius: 20px 20px 0 0;
		}

		.dialog::before {
			content: '';
			position: absolute;
			top: 8px;
			left: 50%;
			width: 36px;
			height: 4px;
			margin-left: -18px;
			border-radius: 2px;
			background: var(--line-strong);
		}

		.close {
			top: 16px;
		}
	}
</style>
