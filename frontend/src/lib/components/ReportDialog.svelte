<script lang="ts">
	import Icon from './Icon.svelte';
	import { backCloses } from '#lib/layers.svelte';
	import { fly, fade } from 'svelte/transition';
	import { api, type ReportReason } from '#lib/api';
	import { toasts } from '#lib/toast.svelte';

	/**
	 * Reporting an account: why, and in the reporter's own words what
	 * happened, which is what the administrators read in Administration →
	 * Reports.
	 */
	let {
		username,
		name,
		open = $bindable(false)
	}: { username: string; name: string; open?: boolean } = $props();

	const REASONS: { reason: ReportReason; label: string; hint: string }[] = [
		{ reason: 'spam', label: 'Spam', hint: 'Ads, links or the same thing over and over' },
		{ reason: 'abuse', label: 'Abuse or harassment', hint: 'Insults, threats or hate' },
		{
			reason: 'impersonation',
			label: 'Pretending to be someone',
			hint: 'Another person or a brand'
		},
		{ reason: 'other', label: 'Something else', hint: 'Say what in your own words' }
	];
	/** The server's limit on a note. */
	const MOST = 1000;

	let reason = $state<ReportReason | null>(null);
	let note = $state('');
	let sending = $state(false);
	let dialog: HTMLDivElement | undefined = $state();

	// Each time it opens, it starts empty.
	$effect(() => {
		if (open) {
			reason = null;
			note = '';
			queueMicrotask(() => dialog?.querySelector<HTMLButtonElement>('.option')?.focus());
		}
	});

	const told = $derived(note.trim());
	const ready = $derived(!!reason && told.length > 0 && note.length <= MOST);

	function close() {
		if (!sending) open = false;
	}

	async function send() {
		if (!reason || !ready) return;
		sending = true;
		try {
			await api.report(username, reason, told);
			open = false;
			toasts.push('Thanks. The administrators will take a look.');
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

{#if open}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="scrim" transition:fade={{ duration: 120 }} onclick={close}></div>

	<div
		bind:this={dialog}
		class="dialog"
		role="dialog"
		aria-modal="true"
		aria-labelledby="report-title"
		transition:fly={{ y: 16, duration: 180 }}
	>
		<button class="btn ghost small close" aria-label="Close" onclick={close}>
			<Icon name="x" size={16} />
		</button>
		<h2 id="report-title">Report {name}</h2>
		<p class="muted">Only the administrators see this, and {name} is not told.</p>

		<div class="options" role="radiogroup" aria-labelledby="report-title">
			{#each REASONS as r (r.reason)}
				<button
					class="option"
					class:on={reason === r.reason}
					role="radio"
					aria-checked={reason === r.reason}
					onclick={() => (reason = r.reason)}
				>
					<span class="dot" aria-hidden="true"></span>
					<span class="words"><strong>{r.label}</strong><small>{r.hint}</small></span>
				</button>
			{/each}
		</div>

		<label class="what">
			<span>What happened?</span>
			<textarea
				class="input"
				rows="4"
				maxlength={MOST}
				placeholder="Where you saw it and what it said or did."
				bind:value={note}></textarea>
			<small class="faint count" class:over={note.length > MOST}>{note.length} / {MOST}</small>
		</label>

		<div class="actions">
			<button class="btn ghost" onclick={close} disabled={sending}>Cancel</button>
			<button class="btn primary" disabled={!ready || sending} onclick={send}>
				{sending ? 'Sending…' : 'Send report'}
			</button>
		</div>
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

	.options {
		display: flex;
		flex-direction: column;
		gap: 8px;
		margin: 18px 0 14px;
	}

	.option {
		display: flex;
		align-items: center;
		gap: 13px;
		padding: 11px 14px;
		border-radius: var(--radius);
		border: 1px solid var(--line);
		background: var(--bg-elev-2);
		color: var(--text-dim);
		text-align: left;
		cursor: pointer;
		transition: border-color var(--fast) var(--ease);
	}

	.option:hover {
		border-color: var(--line-strong);
	}

	.option.on {
		border-color: var(--accent);
		box-shadow: 0 0 0 1px var(--accent) inset;
		color: var(--text);
	}

	.option .words {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.option strong {
		font-size: 0.92rem;
		color: var(--text);
	}

	.option small {
		font-size: 0.76rem;
		color: var(--text-faint);
	}

	.what {
		display: flex;
		flex-direction: column;
		gap: 6px;
		margin-bottom: 16px;
		font-size: 0.84rem;
		font-weight: 650;
		color: var(--text-dim);
	}

	.what textarea {
		resize: vertical;
		min-height: 96px;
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

	.count.over {
		color: var(--danger, #ff6b6b);
	}

	.actions {
		display: flex;
		justify-content: flex-end;
		gap: 10px;
	}

	.dot {
		flex: none;
		width: 16px;
		height: 16px;
		border-radius: 50%;
		border: 1.5px solid var(--text-faint);
	}

	.on .dot {
		border: 5px solid var(--accent);
		background: var(--accent-ink);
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
