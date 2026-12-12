<script lang="ts">
	import { backCloses } from '#lib/layers.svelte';
	import { fly, fade } from 'svelte/transition';
	import { api } from '#lib/api';
	import { session } from '#lib/session.svelte';
	import { toasts } from '#lib/toast.svelte';
	import type { AdminUser } from '#lib/types';

	/**
	 * An administrator gives an account an email address, for someone locked
	 * out of an account that has none or one they can no longer read. The
	 * address counts as confirmed on the administrator's word, which is why
	 * it is typed here and never pasted in from a list.
	 */
	let { user, open = $bindable(false) }: { user: AdminUser | null; open?: boolean } = $props();

	let email = $state('');
	/** Send the reset link there as well, in the same go. */
	let alsoReset = $state(true);
	let saving = $state(false);
	let field: HTMLInputElement | undefined = $state();

	/** Whether this instance can send email at all. */
	const mail = $derived(session.status?.mail === true);

	// Each time it opens it starts from the account's own address.
	$effect(() => {
		if (open && user) {
			email = user.email ?? '';
			alsoReset = true;
			queueMicrotask(() => field?.select());
		}
	});

	const typed = $derived(email.trim());
	const ready = $derived(/^\S+@\S+\.\S+$/.test(typed));

	function close() {
		if (!saving) open = false;
	}

	async function save(event: SubmitEvent) {
		event.preventDefault();
		if (!user || !ready) return;
		saving = true;
		try {
			const set = await api.setUserEmail(user.id, typed);
			user.email = set.email;
			user.verified = set.verified;
			if (mail && alsoReset && !user.disabled) {
				await api.sendUserReset(user.id);
				toasts.push(`A reset link is on its way to ${set.email}`);
			} else {
				toasts.push(`${user.username}'s email is ${set.email}`);
			}
			open = false;
		} catch (e) {
			toasts.error(e);
		} finally {
			saving = false;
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

{#if open && user}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="scrim" transition:fade={{ duration: 120 }} onclick={close}></div>

	<div
		class="dialog"
		role="dialog"
		aria-modal="true"
		aria-labelledby="admin-email-title"
		transition:fly={{ y: 16, duration: 180 }}
	>
		<form onsubmit={save}>
			<h2 id="admin-email-title">Email for {user.username}</h2>
			<p class="muted">
				It counts as confirmed, so check it with them first. {#if user.email}The address they had is
					told.{/if}
			</p>

			<label class="what">
				<span>Email address</span>
				<input
					bind:this={field}
					class="input"
					type="email"
					autocomplete="off"
					spellcheck="false"
					maxlength="254"
					placeholder="name@example.com"
					bind:value={email}
				/>
			</label>

			{#if mail && !user.disabled}
				<label class="also">
					<span>Send a link to set a new password</span>
					<input class="toggle-switch" type="checkbox" bind:checked={alsoReset} />
				</label>
			{/if}

			<div class="actions">
				<button type="button" class="btn ghost" onclick={close} disabled={saving}>Cancel</button>
				<button type="submit" class="btn primary" disabled={!ready || saving}>
					{saving ? 'Saving…' : 'Save'}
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

	.also {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		margin-bottom: 18px;
		font-size: 0.9rem;
		cursor: pointer;
	}

	.actions {
		display: flex;
		justify-content: flex-end;
		gap: 10px;
	}
</style>
