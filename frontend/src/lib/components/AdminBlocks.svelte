<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import { api } from '#lib/api';
	import { toasts } from '#lib/toast.svelte';
	import type { SignUpBlock } from '#lib/types';

	/** Administration → Blocked sign-ups: where new accounts may not come from. */
	let { onchange }: { onchange?: () => void } = $props();

	let blocks = $state<SignUpBlock[]>([]);
	let typed = $state('');
	let busy = $state(false);

	async function load() {
		blocks = (await api.signUpBlocks()).blocks;
	}
	load().catch(toasts.error);

	async function add(event: SubmitEvent) {
		event.preventDefault();
		if (!typed.trim()) return;
		busy = true;
		try {
			const { block } = await api.blockSignUps(typed.trim());
			typed = '';
			await load();
			toasts.push(`Nobody can sign up from ${block.value}`);
			onchange?.();
		} catch (e) {
			toasts.error(e);
		} finally {
			busy = false;
		}
	}

	async function remove(block: SignUpBlock) {
		try {
			await api.allowSignUps(block.id);
			await load();
			onchange?.();
			toasts.undoable(`${block.value} can sign up again`, async () => {
				await api.blockSignUps(block.value);
				await load();
				onchange?.();
			});
		} catch (e) {
			toasts.error(e);
		}
	}
</script>

<form onsubmit={add}>
	<input
		class="input"
		autocapitalize="none"
		autocomplete="off"
		spellcheck="false"
		maxlength="254"
		placeholder="example.com or 203.0.113.9"
		aria-label="Email domain or network address"
		bind:value={typed}
	/>
	<button class="btn small" disabled={busy || !typed.trim()}>Block</button>
</form>

{#if blocks.length}
	<ul>
		{#each blocks as block (block.id)}
			<li>
				<Icon name={block.kind === 'domain' ? 'envelope' : 'plug'} size={15} />
				<span>{block.value}</span>
				<button
					class="btn ghost icon-only small"
					aria-label="Allow sign-ups from {block.value}"
					onclick={() => remove(block)}
				>
					<Icon name="x" size={14} />
				</button>
			</li>
		{/each}
	</ul>
{/if}
<p class="faint">Stops new accounts from an email domain or a network. Members keep theirs.</p>

<style>
	form {
		display: flex;
		align-items: center;
		gap: 10px;
	}

	.input {
		flex: 1;
		min-width: 0;
		font-size: 0.875rem;
	}

	ul {
		list-style: none;
		margin: 10px 0 0;
		padding: 0;
		max-height: 240px;
		overflow-y: auto;
	}

	li {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 38px;
		color: var(--text-faint);
		font-size: 0.875rem;
	}

	li span {
		flex: 1;
		min-width: 0;
		color: var(--text);
	}

	p {
		margin: 10px 0 0;
		font-size: 0.75rem;
	}
</style>
