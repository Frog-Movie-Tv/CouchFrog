<script lang="ts">
	import { ADD_ORDER } from '#lib/add';
	import { api } from '#lib/api';
	import { bookshelf } from '#lib/bookshelf.svelte';
	import { toasts } from '#lib/toast.svelte';
	import ColourPicker from '#lib/components/ColourPicker.svelte';
	import Rating from '#lib/components/Rating.svelte';
	import Score from '#lib/components/Score.svelte';
	import Select from '#lib/components/Select.svelte';
	import { deviceZone } from '#lib/day';
	import { REGIONS } from '#lib/regions';
	import { session } from '#lib/session.svelte';
	import { codeName } from '#lib/title-facts';
	import { SCORE_FORMATS, type ScoreFormat } from '#lib/format';
	import { settings } from '#lib/settings.svelte';
	import { STATUS_ICON, STATUS_LABEL, STATUSES, type Status, statusLabel } from '#lib/types';
	import Icon from '#lib/components/Icon.svelte';

	/** Watching: how ratings read, and what tracking does by default. */
	const s = $derived(settings.current);

	async function showShelf(show: boolean) {
		try {
			bookshelf.changed(await api.hideBookshelf(!show));
		} catch (e) {
			toasts.error(e);
		}
	}

	/** The one line under each sample: the sample already says the rest. */
	const SCALE: Record<ScoreFormat, string> = {
		pt100: 'Out of 100',
		pt10dec: 'Out of 10.0',
		pt10: 'Out of 10',
		star5: 'Stars',
		smiley3: 'Smileys'
	};

	/** A rating to try the chosen format on; not saved anywhere. */
	let preview = $state<number | null>(78);

	/** A status's colour as the page draws it now, for the picker to start on. */
	function colourOf(status: Status): string {
		const own = s.statusColors?.[status];
		if (own) return own;
		const drawn = getComputedStyle(document.documentElement)
			.getPropertyValue(`--status-${status}`)
			.trim();
		return /^#[0-9a-f]{6}$/i.test(drawn) ? drawn : '#888888';
	}

	function rename(status: Status, name: string) {
		const names = { ...s.statusNames };
		const trimmed = name.trim().slice(0, 24);
		if (trimmed && trimmed !== STATUS_LABEL[status]) names[status] = trimmed;
		else delete names[status];
		settings.set('statusNames', names);
	}

	function recolour(status: Status, colour: string | null) {
		const colours = { ...s.statusColors };
		if (colour) colours[status] = colour;
		else delete colours[status];
		settings.set('statusColors', colours);
	}

	/** Every zone the browser knows, after following this device. */
	const zoneOptions = [
		{ value: '', label: `This device (${deviceZone().replaceAll('_', ' ')})` },
		...(typeof Intl.supportedValuesOf === 'function' ? Intl.supportedValuesOf('timeZone') : []).map(
			(zone) => ({ value: zone, label: zone.replaceAll('_', ' ') })
		)
	];

	/** Where they are, then every country Where to watch knows, by name. */
	const regionOptions = $derived.by(() => {
		const here = session.status?.region_auto;
		return [
			{ value: '', label: here ? `Automatic (${codeName('region', here)})` : 'Automatic' },
			...REGIONS.map((code) => ({ value: code, label: codeName('region', code) })).sort((a, b) =>
				a.label.localeCompare(b.label)
			)
		];
	});
</script>

<section class="block">
	<div class="section-head"><h2>Ratings</h2></div>

	<div class="tiles small">
		{#each SCORE_FORMATS as f (f.id)}
			<button
				class="tile"
				class:on={s.scoreFormat === f.id}
				aria-label={f.label}
				aria-pressed={s.scoreFormat === f.id}
				onclick={() => settings.set('scoreFormat', f.id as ScoreFormat)}
			>
				<span class="sample"><Score value={preview ?? 78} format={f.id} /></span>
				<span class="scale">{SCALE[f.id]}</span>
			</button>
		{/each}
	</div>

	<div class="rows list-pane">
		{#if s.scoreFormat === 'star5'}
			<label class="row">
				<span class="label">
					<strong>Half stars</strong>
				</span>
				<input
					type="checkbox"
					class="toggle-switch"
					checked={s.halfStars}
					onchange={(e) => settings.set('halfStars', e.currentTarget.checked)}
				/>
			</label>
		{/if}

		<div class="row">
			<span class="label"><strong>Preview</strong></span>
			<Rating value={preview} onchange={(v) => (preview = v)} />
		</div>
	</div>
</section>

<section class="block">
	<div class="section-head"><h2>Watching</h2></div>

	<div class="rows list-pane">
		<div class="row">
			<span class="label">
				<strong>Adding a title</strong>
				<span class="faint">What the + does</span>
			</span>
			<Select
				label="Adding a title"
				value={s.addStatus}
				options={[
					{ value: 'ask', label: 'Ask each time' },
					...ADD_ORDER.map((st) => ({ value: st, label: statusLabel(st) }))
				]}
				onchange={(v) => settings.set('addStatus', v as Status | 'ask')}
			/>
		</div>

		<label class="row">
			<span class="label">
				<strong>Spoiler protection</strong>
				<span class="faint">Blur unwatched episode stills</span>
			</span>
			<input
				type="checkbox"
				class="toggle-switch"
				checked={s.spoilerProtection}
				onchange={(e) => settings.set('spoilerProtection', e.currentTarget.checked)}
			/>
		</label>

		<div class="row">
			<span class="label">
				<strong>Region</strong>
				<span class="faint">For where to watch and age ratings</span>
			</span>
			<Select
				label="Region"
				value={s.region ?? ''}
				options={regionOptions}
				onchange={(v) => settings.set('region', v)}
			/>
		</div>

		<div class="row">
			<span class="label">
				<strong>Time zone</strong>
				<span class="faint">For air times and the days they fall on</span>
			</span>
			<Select
				label="Time zone"
				value={s.timeZone ?? ''}
				options={zoneOptions}
				onchange={(v) => settings.set('timeZone', v)}
			/>
		</div>

		<label class="row">
			<span class="label"><strong>24-hour clock</strong></span>
			<input
				type="checkbox"
				class="toggle-switch"
				checked={s.clock24}
				onchange={(e) => settings.set('clock24', e.currentTarget.checked)}
			/>
		</label>

		<label class="row">
			<span class="label">
				<strong>Play trailers</strong>
				<span class="faint">Without sound, behind a title's page</span>
			</span>
			<input
				type="checkbox"
				class="toggle-switch"
				checked={s.trailerAutoplay ?? false}
				onchange={(e) => settings.set('trailerAutoplay', e.currentTarget.checked)}
			/>
		</label>

		{#if bookshelf.state}
			<label class="row">
				<span class="label">
					<strong>Show my bookshelf</strong>
					<span class="faint">In the menu and on your profile, once it has a book</span>
				</span>
				<input
					type="checkbox"
					class="toggle-switch"
					checked={!bookshelf.state.hidden}
					onchange={(e) => void showShelf(e.currentTarget.checked)}
				/>
			</label>
		{/if}
	</div>
</section>

<section class="block">
	<div class="section-head"><h2>Statuses</h2></div>
	<p class="faint lead">Call a status what you like and give it its own colour.</p>

	<!-- One tile a status: its icon in its colour, its name, its colour, and
	     the label as cards and pages will show it. -->
	<div class="statuses">
		{#each STATUSES as st (st)}
			{@const own = s.statusNames?.[st] ?? ''}
			<div class="status-tile" data-status={st}>
				<div class="tile-head">
					<span class="icon-tile" aria-hidden="true"><Icon name={STATUS_ICON[st]} size={18} /></span
					>
					<span class="was">{STATUS_LABEL[st]}</span>
					<ColourPicker
						value={colourOf(st)}
						label="Colour for {statusLabel(st)}"
						onchange={(c) => recolour(st, c)}
					/>
				</div>
				<input
					class="input name"
					value={own}
					maxlength="24"
					placeholder={STATUS_LABEL[st]}
					aria-label="Name for {STATUS_LABEL[st]}"
					onchange={(e) => rename(st, e.currentTarget.value)}
				/>
				<div class="tile-foot">
					<span class="status-tag" data-status={st}
						><Icon name={STATUS_ICON[st]} size={12} />{own || STATUS_LABEL[st]}</span
					>
					{#if own || s.statusColors?.[st]}
						<button
							class="btn ghost small"
							onclick={() => {
								rename(st, '');
								recolour(st, null);
							}}>Reset</button
						>
					{/if}
				</div>
			</div>
		{/each}
	</div>
</section>

<style>
	.block {
		margin-bottom: 44px;
	}

	/* Score formats: one pane of choices, the chosen one a raised capsule
	   ringed in the accent, as in a segmented control. */
	.tiles {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(118px, 1fr));
		gap: 6px;
		margin-bottom: 14px;
		padding: 8px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-2);
	}

	.tile {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 2px;
		padding: 14px 10px 12px;
		border: 0;
		border-radius: var(--radius-sm);
		background: none;
		color: inherit;
		cursor: pointer;
		text-align: center;
		transition: background var(--fast) var(--ease);
	}

	.tile:hover {
		background: var(--bg-hover);
	}

	.tile.on {
		background: var(--seg-on);
		box-shadow: inset 0 0 0 1.5px var(--accent);
	}

	.scale {
		font-size: 0.78rem;
		font-weight: 600;
		color: var(--text-dim);
		white-space: nowrap;
	}

	/* The format itself, drawn as it will read everywhere. */
	.sample {
		display: flex;
		align-items: center;
		justify-content: center;
		height: 34px;
		margin-bottom: 2px;
		font-size: 1.55rem;
		font-weight: 750;
		font-variant-numeric: tabular-nums;
		letter-spacing: -0.01em;
		color: var(--text);
	}

	.tile.on .sample {
		color: var(--accent);
	}

	/* Five stars at the numbers' size are wider than the tile. */
	.sample :global(.score-stars) {
		font-size: 1.05rem;
	}

	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 20px;
		padding: 15px 18px;
		cursor: pointer;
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

	.lead {
		margin: -4px 0 14px;
		font-size: 0.86rem;
	}

	.statuses {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 230px), 1fr));
		gap: 10px;
	}

	.status-tile {
		display: flex;
		flex-direction: column;
		gap: 12px;
		min-width: 0;
		padding: 14px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
		box-shadow: var(--lift);
	}

	.tile-head {
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
	}

	.icon-tile {
		flex: none;
		display: grid;
		place-items: center;
		width: 34px;
		height: 34px;
		border-radius: var(--radius-btn);
		color: var(--status);
		background: color-mix(in srgb, var(--status) 16%, transparent);
	}

	.was {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		color: var(--text-faint);
		font-size: 0.78rem;
		font-weight: 600;
		letter-spacing: 0.04em;
		text-transform: uppercase;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.status-tile .name {
		width: 100%;
	}

	.tile-foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
		min-height: 24px;
	}

	.tile-foot .status-tag {
		display: inline-flex;
		align-items: center;
		gap: 5px;
	}

	/* A dropdown goes under its words on a phone; a switch stays beside them. */
	@media (max-width: 720px) {
		.row:not(:has(.toggle-switch)) {
			align-items: flex-start;
			flex-direction: column;
			gap: 10px;
		}
	}
</style>
