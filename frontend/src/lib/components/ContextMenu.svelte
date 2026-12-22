<script lang="ts">
	import { tick } from 'svelte';
	import { afterNavigate } from '$app/navigation';
	import { backCloses } from '#lib/layers.svelte';
	import { menu, type MenuEntry, type MenuItem } from '#lib/menu.svelte';
	import { SHEET_QUERY, screenRoom } from '#lib/onscreen';
	import Icon from './Icon.svelte';

	/*
	 * The one context menu, drawn where `menu.open` says: at the pointer, or
	 * beside what was pressed or held, on a phone as on a computer, and kept
	 * on screen between the top bar and the phone's tab bar. It was a sheet
	 * along the bottom on a phone until 2026-12-20; the owners chose small
	 * choices beside the thing they belong to, and sheets only for forms. A
	 * choice that has choices of its own opens beside it on a computer, as
	 * soon as the pointer rests on it; on a phone or after a hold (`stacked`)
	 * it opens as a second level in the same place, with a way back, since a
	 * finger cannot hover and a phone has no room beside.
	 */

	/** One level: what it is called, and its entries, or null while they load. */
	interface Level {
		title: string | undefined;
		entries: MenuEntry[] | null;
	}

	let levels = $state<Level[]>([]);
	let busy = $state(false);
	let stacked = $state(false);
	/** Where the page stood when the menu opened: a scroll since is a change of mind. */
	let scrolledFrom = 0;
	let panel: HTMLDivElement | undefined = $state();

	/** A choice's own choices, opened beside it: computers only. */
	interface Flyout {
		label: string;
		entries: MenuEntry[] | null;
		anchor: HTMLElement;
	}
	let flyout = $state<Flyout | null>(null);
	let flyoutPanel: HTMLDivElement | undefined = $state();
	let hoverTimer: ReturnType<typeof setTimeout> | undefined;
	/** Long enough that a pointer passing over a row on its way does not open it. */
	const HOVER_OPEN_MS = 90;
	/** A pointer cutting across a corner towards the flyout keeps it open. */
	const HOVER_CLOSE_MS = 220;

	const level = $derived(levels[levels.length - 1]);

	backCloses(
		() => !!menu.open,
		() => menu.close()
	);

	$effect(() => {
		const now = menu.open;
		flyout = null;
		clearTimeout(hoverTimer);
		if (!now) {
			levels = [];
			busy = false;
			return;
		}
		stacked = now.touch || matchMedia(SHEET_QUERY).matches;
		scrolledFrom = window.scrollY;
		levels = [{ title: now.source.title, entries: now.source.items() }];
	});

	// Placed once drawn: moved left or up as far as it takes to stay on
	// screen, and again whenever a level changes its size.
	$effect(() => {
		const now = menu.open;
		if (!now || !panel) return;
		void level;
		const pad = 8;
		const { head, foot } = screenRoom(pad);
		panel.style.maxHeight = `${Math.floor(foot - head)}px`;
		const r = panel.getBoundingClientRect();
		let x = now.x;
		let y = now.y;
		if (x + r.width > innerWidth - pad) x = Math.max(pad, innerWidth - pad - r.width);
		if (y + r.height > foot) y = Math.max(head, foot - r.height);
		panel.style.left = `${Math.round(Math.max(pad, x))}px`;
		panel.style.top = `${Math.round(Math.max(head, y))}px`;
	});

	// Beside the menu, level with its row; on the left when the right is full.
	$effect(() => {
		if (!flyout || !flyoutPanel || !panel) return;
		void flyout.entries;
		const pad = 8;
		const m = panel.getBoundingClientRect();
		const a = flyout.anchor.getBoundingClientRect();
		const r = flyoutPanel.getBoundingClientRect();
		let x = m.right - 4;
		if (x + r.width > innerWidth - pad) x = Math.max(pad, m.left - r.width + 4);
		let y = a.top - 6;
		if (y + r.height > innerHeight - pad) y = Math.max(pad, innerHeight - pad - r.height);
		flyoutPanel.style.left = `${Math.round(x)}px`;
		flyoutPanel.style.top = `${Math.round(y)}px`;
	});

	// The keyboard works from the first moment, without taking the focus ring
	// to an item nobody chose. A menu that names its likely choice (a status
	// picker's default) puts the focus there, so Enter takes it.
	$effect(() => {
		if (!menu.open || !panel) return;
		const likely = panel.querySelector<HTMLElement>(':scope > [data-focus]:enabled');
		(likely ?? panel).focus({ preventScroll: true });
	});

	afterNavigate(() => menu.close());

	async function openFlyout(item: MenuItem, anchor: HTMLElement, focusFirst = false) {
		clearTimeout(hoverTimer);
		if (flyout?.anchor === anchor) {
			if (focusFirst) focusIn(flyoutPanel);
			return;
		}
		flyout = { label: item.label, entries: null, anchor };
		let entries: MenuEntry[] = [];
		try {
			entries = (await item.children?.()) ?? [];
		} catch {
			// Nothing to list: the flyout says so.
		}
		// Still the flyout that asked, not one closed or moved on since.
		if (flyout?.anchor !== anchor) return;
		flyout.entries = entries;
		if (focusFirst) {
			await tick();
			focusIn(flyoutPanel);
		}
	}

	function focusIn(node: HTMLElement | undefined) {
		node?.querySelector<HTMLElement>('[role^="menuitem"]:enabled')?.focus();
	}

	function closeFlyout() {
		clearTimeout(hoverTimer);
		const anchor = flyout?.anchor;
		flyout = null;
		return anchor;
	}

	/** The pointer resting on a row: open what it holds, or close what another row opened. */
	function hover(e: PointerEvent, entry: MenuItem) {
		if (stacked || e.pointerType === 'touch') return;
		const anchor = e.currentTarget as HTMLElement;
		clearTimeout(hoverTimer);
		if (entry.children && !entry.disabled) {
			if (flyout?.anchor === anchor) return;
			hoverTimer = setTimeout(() => void openFlyout(entry, anchor), HOVER_OPEN_MS);
		} else if (flyout) {
			hoverTimer = setTimeout(closeFlyout, HOVER_CLOSE_MS);
		}
	}

	async function pick(item: MenuItem, from?: HTMLElement) {
		if (busy || item.disabled) return;
		// On a computer a row with choices opens them beside it; a second
		// click on it leaves them open.
		if (item.children && !stacked && from) return openFlyout(item, from);
		if (item.children) {
			flyout = null;
			const depth = levels.length;
			levels = [...levels, { title: item.label, entries: null }];
			let entries: MenuEntry[] = [];
			try {
				entries = await item.children();
			} catch {
				// Nothing to list: the level says so.
			}
			// Still the level that asked, not one closed or left since.
			if (levels.length === depth + 1 && levels[depth].title === item.label) {
				levels[depth].entries = entries;
			}
			return;
		}
		busy = true;
		try {
			await item.run?.();
		} finally {
			menu.close();
		}
	}

	function back() {
		if (levels.length > 1) levels = levels.slice(0, -1);
	}

	/** The rows of one panel, not those of the flyout drawn inside it. */
	function items(of: HTMLElement | undefined): HTMLElement[] {
		return Array.from(
			of?.querySelectorAll<HTMLElement>(':scope > [role^="menuitem"]:enabled') ?? []
		);
	}

	function onkeydown(e: KeyboardEvent) {
		const inFlyout = !!flyoutPanel?.contains(document.activeElement);
		const list = items(inFlyout ? flyoutPanel : panel);
		const at = list.indexOf(document.activeElement as HTMLElement);
		const go = (i: number) => list[(i + list.length) % list.length]?.focus();
		switch (e.key) {
			case 'Escape':
				// Only the menu: a dialog under it (the watch order) stays.
				e.stopPropagation();
				if (flyout) closeFlyout()?.focus();
				else menu.close();
				break;
			case 'ArrowDown':
				go(at + 1);
				break;
			case 'ArrowUp':
				go(at < 0 ? list.length - 1 : at - 1);
				break;
			case 'Home':
				go(0);
				break;
			case 'End':
				go(list.length - 1);
				break;
			case 'ArrowLeft':
				if (inFlyout) closeFlyout()?.focus();
				else back();
				break;
			case 'ArrowRight': {
				if (inFlyout) break;
				const entry = level?.entries?.find(
					(x) => x !== 'rule' && x.label === list[at]?.dataset.label
				);
				if (!entry || entry === 'rule' || !entry.children) break;
				if (stacked) void pick(entry);
				else void openFlyout(entry, list[at], true);
				break;
			}
			default:
				return;
		}
		e.preventDefault();
	}
</script>

<!-- A scroll under an open menu is a change of mind. -->
<svelte:window
	onscroll={() => {
		// The event for a scroll that brought the card into view can land
		// after the click that opened the menu; only a real move closes it.
		if (menu.open && Math.abs(window.scrollY - scrolledFrom) > 4) menu.close();
	}}
	onresize={() => menu.close()}
/>

{#if menu.open && level}
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		class="catch"
		class:scrim={stacked}
		onpointerdown={() => menu.close()}
		oncontextmenu={(e) => {
			e.preventDefault();
			menu.close();
		}}
	></div>
	<div
		class="menu"
		class:stacked
		class:busy
		role="menu"
		aria-label={levels[0].title ?? 'Actions'}
		tabindex="-1"
		bind:this={panel}
		{onkeydown}
	>
		{#if levels.length > 1}
			<button class="item back" role="menuitem" onclick={back}>
				<span class="ic"><Icon name="chevron-left" size={16} /></span>
				<span class="label">{level.title}</span>
			</button>
			<hr />
		{:else if level.title}
			<div class="title">{level.title}</div>
		{/if}

		{#if level.entries === null}
			<div class="loading faint">Loading</div>
		{:else if level.entries.length === 0}
			<div class="loading faint">Nothing here</div>
		{:else}
			{#each level.entries as entry, i (i)}
				{#if entry === 'rule'}
					<hr />
				{:else}
					{@render row(entry, true)}
				{/if}
			{/each}
		{/if}

		{#if flyout && !stacked}
			<div
				class="menu flyout"
				role="menu"
				aria-label={flyout.label}
				tabindex="-1"
				bind:this={flyoutPanel}
				onpointerenter={() => clearTimeout(hoverTimer)}
			>
				{#if flyout.entries === null}
					<div class="loading faint">Loading</div>
				{:else if flyout.entries.length === 0}
					<div class="loading faint">Nothing here</div>
				{:else}
					{#each flyout.entries as entry, i (i)}
						{#if entry === 'rule'}
							<hr />
						{:else}
							{@render row(entry, false)}
						{/if}
					{/each}
				{/if}
			</div>
		{/if}
	</div>
{/if}

{#snippet row(entry: MenuItem, top: boolean)}
	{@const opens = top && !!entry.children && !stacked}
	<button
		class="item"
		class:danger={entry.danger}
		class:open={opens && flyout?.label === entry.label}
		role={entry.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
		aria-checked={entry.checked}
		aria-haspopup={opens ? 'menu' : undefined}
		aria-expanded={opens ? flyout?.label === entry.label : undefined}
		disabled={entry.disabled || busy}
		data-label={entry.label}
		data-focus={top && entry.focus ? '' : undefined}
		onpointerenter={top ? (e) => hover(e, entry) : undefined}
		onclick={(e) => pick(entry, top ? e.currentTarget : undefined)}
	>
		{#if entry.icon}
			<!-- A status keeps its icon, on a tile of its colour; the one chosen
			     is ticked at the end of its row. -->
			<span class="ic" class:tile={!!entry.tone} style:--tone={entry.tone}>
				<Icon name={entry.icon} size={15} />
			</span>
		{:else if entry.checked !== undefined}
			<span class="ic"></span>
		{/if}
		<span class="label">{entry.label}</span>
		{#if entry.checked}<span class="tick"><Icon name="check" size={14} /></span>{/if}
		{#if entry.key && !stacked}<kbd class="key">{entry.key}</kbd>{/if}
		{#if entry.children}<span class="more"><Icon name="chevron-right" size={15} /></span>{/if}
	</button>
{/snippet}

<style>
	/* Over every sheet and dialog: a menu opens from inside them too (the
	   watch order's +, a picker's row). */
	.catch {
		position: fixed;
		inset: 0;
		z-index: var(--layer-popup-scrim);
	}

	/* A phone's page dims a little under a menu, so the menu reads as the
	   one thing to answer; a computer's does not. */
	.scrim {
		background: rgba(0, 0, 0, 0.36);
		animation: fade 160ms var(--ease) backwards;
	}

	@keyframes fade {
		from {
			opacity: 0;
		}
	}

	.menu {
		position: fixed;
		z-index: var(--layer-popup);
		min-width: 216px;
		max-width: min(300px, calc(100vw - 16px));
		max-height: calc(100dvh - 16px);
		overflow-y: auto;
		padding: var(--pop-pad);
		border-radius: var(--pop-radius);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--pop-shadow);
		outline: none;
		/* Grows out of where it was asked for. */
		transform-origin: top left;
		animation: pop 160ms var(--spring) backwards;
	}

	.flyout {
		z-index: calc(var(--layer-popup) + 1);
		min-width: 196px;
	}

	.title {
		padding: 7px 9px 5px;
		font-size: 0.68rem;
		font-weight: 600;
		letter-spacing: 0.05em;
		text-transform: uppercase;
		color: var(--text-faint);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.item {
		display: flex;
		align-items: center;
		gap: 10px;
		width: 100%;
		min-height: 34px;
		padding: 6px 9px;
		border: 0;
		border-radius: var(--pop-row-radius);
		background: none;
		color: var(--text);
		font-size: 0.875rem;
		text-align: left;
		cursor: pointer;
	}

	.item:hover:not(:disabled),
	.item.open,
	.item:focus-visible {
		background: var(--bg-hover);
		outline: none;
	}

	.item:disabled {
		cursor: default;
		opacity: 0.5;
	}

	.busy .item {
		cursor: progress;
	}

	.item.danger {
		color: var(--bad);
	}

	.ic {
		flex: none;
		width: 22px;
		height: 22px;
		display: grid;
		place-items: center;
		color: var(--text-dim);
	}

	.ic.tile {
		border-radius: var(--pop-row-radius);
		color: var(--tone);
		background: color-mix(in srgb, var(--tone) 16%, transparent);
	}

	.danger .ic {
		color: inherit;
	}

	.item[aria-checked='true'] {
		background: var(--bg-hover);
	}

	.tick {
		flex: none;
		display: grid;
		color: var(--accent);
	}

	.label {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.more {
		flex: none;
		color: var(--text-faint);
	}

	.key {
		flex: none;
		padding: 1px 6px;
		border: 1px solid var(--line);
		border-radius: 5px;
		font: inherit;
		font-size: 0.72rem;
		color: var(--text-faint);
	}

	.back .label {
		font-weight: 600;
	}

	.loading {
		padding: 12px;
		font-size: 0.86rem;
	}

	hr {
		border: 0;
		border-top: 1px solid var(--line);
		margin: 4px 2px;
	}

	/* Rows a thumb can hit, in the same menu beside what was pressed. */
	/* A thumb's rows: a little taller, never a sheet's worth of screen. */
	.stacked .item {
		min-height: 40px;
		padding: 8px 10px;
		font-size: 0.9rem;
	}
</style>
