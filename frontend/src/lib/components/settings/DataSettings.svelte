<script lang="ts">
	import { NAME } from '#lib/brand';
	import Icon from '#lib/components/Icon.svelte';
	import { DEFAULTS, settings } from '#lib/settings.svelte';
	import { toasts } from '#lib/toast.svelte';

	/** Your data: bringing a library in, taking copies of it out. */
	const s = $derived(settings.current);

	function resetSettings() {
		const before = s;
		// Which release you have seen and whether you were welcomed are history,
		// not preferences; resetting them would bring both back.
		settings.replace({
			...DEFAULTS,
			lastSeenVersion: before.lastSeenVersion,
			onboarded: before.onboarded,
			homeRowsSeen: before.homeRowsSeen
		});
		toasts.undoable('Settings reset', () => settings.replace(before));
	}
</script>

<section class="block">
	<div class="section-head"><h2>Your data</h2></div>

	<div class="rows list-pane">
		<a class="row link-row" href="/import">
			<span class="label">
				<strong>Import</strong>
				<span class="faint">From another tracker or a {NAME} backup</span>
			</span>
			<Icon name="chevron-right" size={18} />
		</a>

		<div class="row">
			<span class="label">
				<strong>Download a copy</strong>
				<span class="faint">Everything you track</span>
			</span>
			<span class="buttons">
				<a class="btn ghost small" href="/api/export/library.json" download>
					<Icon name="download" size={14} /> Backup
				</a>
				<a class="btn ghost small" href="/api/export/library.csv" download>
					<Icon name="download" size={14} /> Spreadsheet
				</a>
			</span>
		</div>
	</div>
</section>

<section class="block">
	<div class="section-head"><h2>This device</h2></div>

	<div class="rows list-pane">
		<label class="row">
			<span class="label">
				<strong>Data saver</strong>
				<span class="faint">Smaller artwork everywhere</span>
			</span>
			<input
				type="checkbox"
				class="toggle-switch"
				checked={s.dataSaver}
				onchange={(e) => settings.set('dataSaver', e.currentTarget.checked)}
			/>
		</label>
		<div class="row">
			<span class="label">
				<strong>Reset settings</strong>
				<span class="faint">Every setting back as it came</span>
			</span>
			<button class="btn ghost small" aria-label="Reset all settings" onclick={resetSettings}
				>Reset</button
			>
		</div>
	</div>
</section>

<style>
	.block {
		margin-bottom: 36px;
	}

	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 20px;
		padding: 15px 18px;
		cursor: pointer;
	}

	div.row {
		cursor: default;
	}

	.label {
		display: flex;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
	}

	.label .faint {
		font-size: 0.78rem;
	}

	.link-row {
		color: inherit;
	}

	.buttons {
		display: flex;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: 6px;
	}

	.btn.small {
		flex: none;
		padding: 7px 13px;
		font-size: 0.8rem;
	}

	@media (max-width: 600px) {
		.row {
			flex-wrap: wrap;
		}
	}
</style>
