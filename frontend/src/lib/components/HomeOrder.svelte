<script lang="ts">
	/** Home's rows, in the order they stand in: drag one, or use the arrow
	 *  keys on its grip. In Settings, and behind Edit Home on Home itself. */
	import Icon from '#lib/components/Icon.svelte';
	import { HOME_LAYOUT, HOME_ROWS, settings } from '#lib/settings.svelte';
	import { moved, sortable } from '#lib/sortable';
	import { toasts } from '#lib/toast.svelte';

	const s = $derived(settings.current);

	/** The order while a row is being dragged; saved once it is let go. */
	let rowDraft = $state<string[] | null>(null);
	const rows = $derived((rowDraft ?? s.homeRows).filter((id) => rowInfo(id)));

	function saveRows() {
		if (rowDraft) settings.set('homeRows', rowDraft);
		rowDraft = null;
	}

	function toggleRow(id: string) {
		settings.set(
			'homeRows',
			s.homeRows.includes(id) ? s.homeRows.filter((r) => r !== id) : [...s.homeRows, id]
		);
	}

	const hiddenRows = $derived(HOME_ROWS.filter((r) => !s.homeRows.includes(r.id)));

	/** A layout kept from before has rows a new one leaves off. */
	const isLayout = $derived(
		s.homeRows.length === HOME_LAYOUT.length && s.homeRows.every((id, i) => id === HOME_LAYOUT[i])
	);

	function useLayout() {
		const before = [...s.homeRows];
		settings.set('homeRows', [...HOME_LAYOUT]);
		toasts.undoable('Home uses the new layout', () => settings.set('homeRows', before));
	}

	function rowInfo(id: string): { label: string; hint: string } | undefined {
		return HOME_ROWS.find((r) => r.id === id);
	}
</script>

<ul
	class="builder list-pane"
	use:sortable={{
		onmove: (from, to) => (rowDraft = moved(rows, from, to)),
		onend: saveRows
	}}
>
	{#each rows as id (id)}
		{@const row = rowInfo(id)}
		{#if row}
			<li data-sort-item>
				<button
					class="grip"
					data-sort-handle
					aria-label="Move {row.label}: drag, or use the arrow keys"
				>
					<Icon name="grip" size={16} />
				</button>
				<span class="label">
					<strong>{row.label}</strong><span class="faint">{row.hint}</span>
				</span>
				<button class="icon-btn" aria-label="Remove {row.label}" onclick={() => toggleRow(id)}>
					<Icon name="x" size={15} />
				</button>
			</li>
		{/if}
	{/each}
</ul>

{#if hiddenRows.length || !isLayout}
	<div class="actions">
		{#each hiddenRows as row (row.id)}
			<button class="btn ghost small" onclick={() => toggleRow(row.id)}>
				<Icon name="plus" size={14} />
				{row.label}
			</button>
		{/each}
		{#if !isLayout}
			<button class="btn small" onclick={useLayout}>Use the new layout</button>
		{/if}
	</div>
{/if}

<style>
	/* Frog's own words here, never a person's, in rows with little room. */
	.builder {
		overflow-wrap: normal;
		list-style: none;
		padding: 0;
		margin: 0 0 12px;
	}

	.builder li {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 11px 14px;
		min-height: 54px;
	}

	.label {
		flex: 1;
		display: flex;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
	}

	.label .faint {
		font-size: 0.78rem;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 9px;
		align-items: center;
	}

	.grip {
		flex: none;
		width: 28px;
		display: grid;
		place-items: center;
		height: 32px;
		margin-left: -6px;
		padding: 0;
		border: 0;
		border-radius: 7px;
		background: none;
		color: var(--text-faint);
	}

	.grip:hover,
	.grip:focus-visible {
		color: var(--text);
	}

	/* Lifted: a pane of its own over the rows it passes. */
	.builder li:global([data-dragging]) {
		background: var(--bg-float);
		border-radius: var(--radius);
		box-shadow: var(--shadow-2);
	}

	.icon-btn {
		flex: none;
		display: grid;
		place-items: center;
		width: 28px;
		height: 28px;
		border-radius: 7px;
		border: 1px solid var(--line);
		background: var(--bg-elev-2);
		color: var(--text-dim);
		cursor: pointer;
	}

	.icon-btn:hover:not(:disabled) {
		color: var(--text);
	}

	/* Big enough for a finger. */
	@media (max-width: 760px) {
		.icon-btn,
		.grip {
			width: 44px;
			height: 44px;
		}
	}
</style>
