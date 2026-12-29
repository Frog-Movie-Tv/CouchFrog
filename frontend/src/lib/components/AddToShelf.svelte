<script lang="ts">
	import { backCloses } from '#lib/layers.svelte';
	import { anchorTo } from '#lib/onscreen';
	import { portal } from '#lib/portal';
	import Icon from './Icon.svelte';
	import NewShelf from './NewShelf.svelte';
	import { api } from '#lib/api';
	import { session } from '#lib/session.svelte';
	import { signIn } from '#lib/sign-in.svelte';
	import { toasts } from '#lib/toast.svelte';
	import type { Shelf } from '#lib/types';

	interface Props {
		/** Frog's id for the title. */
		titleId: number;
		name: string;
	}

	let { titleId, name }: Props = $props();

	let open = $state(false);
	// Back closes it on a phone, as Esc does on a computer.
	backCloses(
		() => open,
		() => (open = false)
	);
	let creating = $state(false);
	let shelves = $state<{ id: number; name: string; on: boolean; count?: number }[] | null>(null);
	let root: HTMLDivElement | undefined = $state();
	let button: HTMLButtonElement | undefined = $state();
	// The menu lives at the end of the page while open, so nothing the title
	// page draws around it can clip it, and on a phone it is a sheet.
	let panel: HTMLDivElement | undefined = $state();

	/** Opens the list from elsewhere: the title page's "…" on a phone. */
	export function show() {
		if (!open) void toggleMenu();
	}

	async function toggleMenu() {
		open = !open;
		if (open) {
			try {
				// Shelves are someone's own: a visitor signs in, then sees theirs.
				if (!session.authenticated) await signIn.ask();
				shelves = (await api.titleShelves(titleId)).shelves;
			} catch (e) {
				toasts.error(e);
				open = false;
			}
		}
	}

	async function toggle(shelf: { id: number; name: string; on: boolean; count?: number }) {
		const on = !shelf.on;
		const count = shelf.count;
		shelf.on = on;
		if (count !== undefined) shelf.count = Math.max(0, count + (on ? 1 : -1));
		try {
			if (on) await api.addToShelf(shelf.id, titleId);
			else await api.removeFromShelf(shelf.id, titleId);
			toasts.push(on ? `Added to ${shelf.name}` : `Removed from ${shelf.name}`);
		} catch (e) {
			shelf.on = !on;
			shelf.count = count;
			toasts.error(e);
		}
	}

	function created(shelf: Shelf) {
		creating = false;
		open = false;
		toasts.push(`Added ${name} to ${shelf.name}`);
	}
</script>

<svelte:window
	onclick={(e) => {
		// The menu is at the end of the page, not inside `root`, and stays open
		// so several shelves can be ticked. The path is read, since the tick
		// that was pressed is already drawn anew.
		const path = e.composedPath();
		if (open && root && !path.includes(root) && !(panel && path.includes(panel))) open = false;
	}}
	onkeydown={(e) => {
		if (open && e.key === 'Escape') open = false;
	}}
/>

<div class="add" bind:this={root}>
	<button
		class="btn"
		bind:this={button}
		aria-haspopup="menu"
		aria-expanded={open}
		aria-label="Add to collection"
		title="Add to collection"
		onclick={toggleMenu}
	>
		<Icon name="bookmark" size={20} /> <span class="label">Add to collection</span>
	</button>

	{#if open && shelves}
		<div class="layer" use:portal>
			<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
			<div class="scrim" onclick={() => (open = false)}></div>
			<div
				class="menu"
				role="menu"
				aria-label="Collections"
				bind:this={panel}
				use:anchorTo={button}
			>
				<p class="eyebrow">Add to collection</p>
				{#each shelves as shelf (shelf.id)}
					<button
						class="item"
						role="menuitemcheckbox"
						aria-checked={shelf.on}
						onclick={() => toggle(shelf)}
					>
						<span class="box" class:on={shelf.on}
							>{#if shelf.on}<Icon name="check" size={12} />{/if}</span
						>
						<span class="label">{shelf.name}</span>
						{#if shelf.count !== undefined}<span class="count">{shelf.count}</span>{/if}
					</button>
				{/each}
				{#if shelves.length}<hr />{/if}
				<button
					class="item new"
					role="menuitem"
					onclick={() => {
						open = false;
						creating = true;
					}}
				>
					<span class="tick"><Icon name="plus" size={15} /></span>
					<span class="label">New collection</span>
				</button>
			</div>
		</div>
	{/if}
</div>

{#if creating}
	<NewShelf {titleId} oncreated={created} onclose={() => (creating = false)} />
{/if}

<style>
	.add {
		position: relative;
		display: inline-flex;
	}

	/* Placed by `anchorTo` under its button, inside the window. */
	.menu {
		position: fixed;
		z-index: var(--layer-popup);
		left: 0;
		top: 0;
		min-width: 220px;
		max-width: min(320px, 86vw);
		max-height: 320px;
		overflow-y: auto;
		padding: var(--pop-pad);
		border-radius: var(--pop-radius);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--pop-shadow);
		/* Grows out of what opened it. */
		animation: pop 180ms var(--spring) backwards;
	}

	.item {
		display: flex;
		align-items: center;
		gap: 8px;
		width: 100%;
		padding: 9px 10px;
		border: 0;
		border-radius: var(--pop-row-radius);
		background: none;
		color: var(--text);
		text-align: left;
		font-size: 0.9rem;
		cursor: pointer;
	}

	.item:hover,
	.item:focus-visible {
		background: var(--bg-hover);
	}

	.eyebrow {
		margin: 0;
		padding: 8px 10px 6px;
		font-size: 0.66rem;
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-faint);
	}

	.tick,
	.box {
		flex: none;
		width: 16px;
		height: 16px;
		display: grid;
		place-items: center;
		color: var(--accent);
	}

	.box {
		border: 1.5px solid var(--text-faint);
		border-radius: 5px;
	}

	.box.on {
		border-color: var(--fill, var(--accent));
		background: var(--fill, var(--accent));
		color: var(--accent-ink);
	}

	.count {
		flex: none;
		font-size: 0.76rem;
		font-variant-numeric: tabular-nums;
		color: var(--text-faint);
	}

	.new {
		color: var(--accent-tint, var(--accent));
		font-weight: 600;
	}

	.label {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	hr {
		border: 0;
		border-top: 1px solid var(--line);
		margin: 4px 2px;
	}

	/* A phone's page dims a little under it, as under a card's menu. */
	.scrim {
		display: none;
	}

	@media (max-width: 600px) {
		.scrim {
			display: block;
			position: fixed;
			inset: 0;
			z-index: var(--layer-popup-scrim);
			background: rgb(0 0 0 / 0.36);
			animation: scrim-in 160ms ease backwards;
		}

		.menu {
			z-index: var(--layer-popup);
			max-width: calc(100vw - 16px);
		}

		.item {
			min-height: 44px;
			padding: 9px 12px;
			font-size: 0.94rem;
		}
	}

	@keyframes scrim-in {
		from {
			opacity: 0;
		}
	}
</style>
