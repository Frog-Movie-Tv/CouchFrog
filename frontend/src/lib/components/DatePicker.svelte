<script lang="ts" module>
	/** YYYY-MM-DD for a day in the viewer's own calendar. */
	export function dayOf(d: Date): string {
		const p = (n: number) => String(n).padStart(2, '0');
		return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
	}

	/** A YYYY-MM-DD day as a local date at noon, so no zone moves it a day. */
	export function parseDay(day: string): Date | null {
		const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(day);
		if (!m) return null;
		const d = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]), 12);
		return Number.isNaN(d.getTime()) ? null : d;
	}

	/**
	 * Six weeks from the Monday on or before the month's first day, the way
	 * the Calendar draws a month, so the panel never changes height.
	 */
	export function monthGrid(year: number, month: number): Date[] {
		const first = new Date(year, month, 1, 12);
		const start = new Date(year, month, 1 - ((first.getDay() + 6) % 7), 12);
		return Array.from(
			{ length: 42 },
			(_, i) => new Date(start.getFullYear(), start.getMonth(), start.getDate() + i, 12)
		);
	}
</script>

<script lang="ts">
	import type { Snippet } from 'svelte';
	import { tick } from 'svelte';
	import { backCloses } from '#lib/layers.svelte';
	import { anchorTo, inPopup } from '#lib/onscreen';
	import { portal } from '#lib/portal';
	import { prettyDate } from '#lib/format';
	import Icon from './Icon.svelte';

	interface Props {
		/** YYYY-MM-DD, or YYYY-MM-DDTHH:MM with `time`; empty for none. */
		value?: string;
		/** What the picker is for, read out and shown as the panel's name. */
		label: string;
		min?: string;
		max?: string;
		/** Ask for a time of day as well. */
		time?: boolean;
		/** Offer Clear, which sets the value to empty. */
		clearable?: boolean;
		placeholder?: string;
		/** The trigger's own look: a field by default, or text in a sentence. */
		inline?: boolean;
		/** Drawn inside the trigger instead of the day, for `inline`. */
		children?: Snippet;
		/** A choice settled: a day picked, Clear, or Done with a time. */
		onchange?: (value: string) => void;
	}

	let {
		value = $bindable(''),
		label,
		min,
		max,
		time = false,
		clearable = false,
		placeholder = 'Choose a day',
		inline = false,
		children,
		onchange
	}: Props = $props();

	const WEEKDAYS = Array.from({ length: 7 }, (_, i) =>
		new Date(2024, 0, 1 + i).toLocaleDateString(undefined, { weekday: 'short' })
	);
	const MONTHS = Array.from({ length: 12 }, (_, i) =>
		new Date(2024, i, 1).toLocaleDateString(undefined, { month: 'short' })
	);

	let open = $state(false);
	let view = $state<'days' | 'months'>('days');
	let trigger: HTMLButtonElement | undefined = $state();
	let layer: HTMLDivElement | undefined = $state();
	let grid: HTMLDivElement | undefined = $state();
	/** The month on show. */
	let shown = $state({ year: 2000, month: 0 });
	/** The day keyboard focus is on. */
	let focusDay = $state('');
	/** The day chosen so far, and with `time` its hour and minute. */
	let draft = $state('');
	let hour = $state('20');
	let minute = $state('00');

	const today = $derived(dayOf(new Date()));
	const days = $derived(monthGrid(shown.year, shown.month));
	const heading = $derived(
		new Date(shown.year, shown.month, 1).toLocaleDateString(undefined, {
			month: 'long',
			year: 'numeric'
		})
	);
	const shownDay = $derived(value ? value.slice(0, 10) : '');
	const words = $derived(
		value
			? prettyDate(shownDay) + (time && value.length > 10 ? `, ${value.slice(11, 16)}` : '')
			: ''
	);

	const allowed = (day: string) => (!min || day >= min) && (!max || day <= max);

	backCloses(
		() => open,
		() => close()
	);

	async function toggle() {
		if (open) return close();
		draft = shownDay;
		if (time) {
			hour = value.slice(11, 13) || '20';
			minute = value.slice(14, 16) || '00';
		}
		const start = parseDay(draft) ?? parseDay(max && today > max ? max : today) ?? new Date();
		shown = { year: start.getFullYear(), month: start.getMonth() };
		focusDay = dayOf(start);
		view = 'days';
		open = true;
		await tick();
		focusCurrent();
	}

	function close(restore = true) {
		if (!open) return;
		open = false;
		if (restore) trigger?.focus();
	}

	function commit(next: string) {
		value = next;
		onchange?.(next);
		close();
	}

	function choose(day: string) {
		if (!allowed(day)) return;
		if (time) {
			draft = day;
			focusDay = day;
			return;
		}
		commit(day);
	}

	function done() {
		if (!draft) return close();
		const h = String(Math.min(23, Math.max(0, Number(hour) || 0))).padStart(2, '0');
		const m = String(Math.min(59, Math.max(0, Number(minute) || 0))).padStart(2, '0');
		commit(`${draft}T${h}:${m}`);
	}

	function step(months: number) {
		const d = new Date(shown.year, shown.month + months, 1, 12);
		shown = { year: d.getFullYear(), month: d.getMonth() };
	}

	function focusCurrent() {
		grid?.querySelector<HTMLButtonElement>(`[data-day="${focusDay}"]`)?.focus();
	}

	async function moveFocus(by: { days?: number; months?: number }) {
		const d = parseDay(focusDay) ?? new Date();
		const next = new Date(
			d.getFullYear(),
			d.getMonth() + (by.months ?? 0),
			d.getDate() + (by.days ?? 0),
			12
		);
		focusDay = dayOf(next);
		if (next.getMonth() !== shown.month || next.getFullYear() !== shown.year) {
			shown = { year: next.getFullYear(), month: next.getMonth() };
		}
		await tick();
		focusCurrent();
	}

	function gridKeys(e: KeyboardEvent) {
		const moves: Record<string, { days?: number; months?: number }> = {
			ArrowLeft: { days: -1 },
			ArrowRight: { days: 1 },
			ArrowUp: { days: -7 },
			ArrowDown: { days: 7 },
			PageUp: { months: -1 },
			PageDown: { months: 1 }
		};
		const d = parseDay(focusDay) ?? new Date();
		const weekday = (d.getDay() + 6) % 7;
		if (e.key === 'Home') moves.Home = { days: -weekday };
		if (e.key === 'End') moves.End = { days: 6 - weekday };
		const m = moves[e.key];
		if (!m) return;
		e.preventDefault();
		void moveFocus(m);
	}

	function pickMonth(month: number) {
		shown = { year: shown.year, month };
		view = 'days';
		const d = parseDay(focusDay);
		const last = new Date(shown.year, month + 1, 0).getDate();
		focusDay = dayOf(new Date(shown.year, month, Math.min(d?.getDate() ?? 1, last), 12));
		void tick().then(focusCurrent);
	}

	/** Whether any day of a month can be chosen, for the month chooser. */
	function monthAllowed(year: number, month: number) {
		const first = dayOf(new Date(year, month, 1, 12));
		const last = dayOf(new Date(year, month + 1, 0, 12));
		return (!min || last >= min) && (!max || first <= max);
	}

	/** Hour and minute: digits only, arrows step them. */
	function timeKeys(e: KeyboardEvent, part: 'hour' | 'minute') {
		const top = part === 'hour' ? 24 : 60;
		const by = e.key === 'ArrowUp' ? 1 : e.key === 'ArrowDown' ? -1 : 0;
		if (!by) return;
		e.preventDefault();
		const now = Number(part === 'hour' ? hour : minute) || 0;
		const next = String((now + by + top) % top).padStart(2, '0');
		if (part === 'hour') hour = next;
		else minute = next;
	}
</script>

<svelte:window
	onpointerdown={(e) => {
		const t = e.target as Node;
		if (open && !trigger?.contains(t) && !layer?.contains(t) && !inPopup(t)) close(false);
	}}
/>

<button
	bind:this={trigger}
	type="button"
	class={inline ? 'date-inline' : 'input date-field'}
	class:empty={!value}
	aria-haspopup="dialog"
	aria-expanded={open}
	aria-label={value ? `${label}, ${words}` : label}
	onclick={toggle}
>
	{#if children}
		{@render children()}
	{:else}
		<span class="words">{value ? words : placeholder}</span>
		<Icon name="calendar" size={16} />
	{/if}
</button>

{#if open}
	<!-- Out on <body>: a pane or a dialog clips what overflows it. -->
	<div class="layer" data-popup bind:this={layer} use:portal>
		<div class="scrim" aria-hidden="true" onpointerdown={() => close()}></div>
		<div
			class="panel"
			role="dialog"
			aria-label={label}
			tabindex="-1"
			use:anchorTo={trigger}
			onkeydown={(e) => {
				if (e.key === 'Escape') {
					// Only the picker: a dialog under it keeps its place.
					e.stopPropagation();
					e.preventDefault();
					close();
				}
			}}
		>
			<div class="head">
				<button
					type="button"
					class="nav"
					aria-label={view === 'days' ? 'Previous month' : 'Previous year'}
					onclick={() => (view === 'days' ? step(-1) : step(-12))}
				>
					<Icon name="chevron-left" size={16} />
				</button>
				<button
					type="button"
					class="title"
					aria-label={view === 'days'
						? `${heading}, choose a month`
						: `${shown.year}, back to days`}
					onclick={() => (view = view === 'days' ? 'months' : 'days')}
				>
					{view === 'days' ? heading : shown.year}
					<Icon name={view === 'days' ? 'chevron-down' : 'chevron-up'} size={14} />
				</button>
				<button
					type="button"
					class="nav"
					aria-label={view === 'days' ? 'Next month' : 'Next year'}
					onclick={() => (view === 'days' ? step(1) : step(12))}
				>
					<Icon name="chevron-right" size={16} />
				</button>
			</div>

			{#if view === 'days'}
				<div class="weekdays" aria-hidden="true">
					{#each WEEKDAYS as name, i (i)}<span>{name}</span>{/each}
				</div>
				<div class="days" role="grid" aria-label={heading} bind:this={grid} tabindex="-1">
					{#each days as d (d.getTime())}
						{@const day = dayOf(d)}
						<button
							type="button"
							class="day"
							class:out={d.getMonth() !== shown.month}
							class:today={day === today}
							class:on={day === (time ? draft : shownDay)}
							data-day={day}
							tabindex={day === focusDay ? 0 : -1}
							disabled={!allowed(day)}
							aria-label={d.toLocaleDateString(undefined, {
								weekday: 'long',
								day: 'numeric',
								month: 'long',
								year: 'numeric'
							})}
							aria-pressed={day === (time ? draft : shownDay)}
							aria-current={day === today ? 'date' : undefined}
							onkeydown={gridKeys}
							onfocus={() => (focusDay = day)}
							onclick={() => choose(day)}
						>
							{d.getDate()}
						</button>
					{/each}
				</div>
			{:else}
				<div class="months">
					{#each MONTHS as name, i (i)}
						<button
							type="button"
							class="month"
							class:on={i === shown.month}
							disabled={!monthAllowed(shown.year, i)}
							onclick={() => pickMonth(i)}
						>
							{name}
						</button>
					{/each}
				</div>
			{/if}

			{#if time}
				<div class="time">
					<span class="faint">Time</span>
					<span class="clock">
						<input
							class="input part"
							aria-label="Hour"
							inputmode="numeric"
							maxlength="2"
							bind:value={hour}
							onkeydown={(e) => timeKeys(e, 'hour')}
							onfocus={(e) => e.currentTarget.select()}
						/>
						<span aria-hidden="true">:</span>
						<input
							class="input part"
							aria-label="Minute"
							inputmode="numeric"
							maxlength="2"
							bind:value={minute}
							onkeydown={(e) => timeKeys(e, 'minute')}
							onfocus={(e) => e.currentTarget.select()}
						/>
					</span>
				</div>
			{/if}

			<div class="foot">
				{#if clearable && value}
					<button type="button" class="btn ghost small" onclick={() => commit('')}>Clear</button>
				{/if}
				{#if allowed(today)}
					<button
						type="button"
						class="btn ghost small"
						onclick={() => {
							if (time) {
								const n = new Date();
								shown = { year: n.getFullYear(), month: n.getMonth() };
							}
							choose(today);
						}}
					>
						Today
					</button>
				{/if}
				{#if time}
					<button type="button" class="btn primary small done" disabled={!draft} onclick={done}>
						Done
					</button>
				{/if}
			</div>
		</div>
	</div>
{/if}

<style>
	.date-field {
		display: inline-flex;
		align-items: center;
		justify-content: space-between;
		gap: 10px;
		text-align: left;
		color: var(--text);
		cursor: pointer;
	}

	.date-field.empty .words {
		color: var(--text-faint);
	}

	.date-field :global(.icon) {
		flex: none;
		color: var(--text-dim);
	}

	.date-field:focus-visible {
		border-color: var(--accent);
		outline: none;
	}

	.date-inline {
		display: inline-flex;
		align-items: baseline;
		gap: 4px;
		padding: 0;
		border: 0;
		border-radius: 6px;
		background: none;
		color: inherit;
		font: inherit;
		cursor: pointer;
	}

	.date-inline:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	.panel {
		position: fixed;
		z-index: var(--layer-popup);
		width: 292px;
		display: flex;
		flex-direction: column;
		gap: 10px;
		padding: 14px;
		border-radius: var(--radius);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-3);
		animation: pop 180ms var(--spring) backwards;
		overflow-y: auto;
	}

	.panel:focus {
		outline: none;
	}

	.head {
		display: flex;
		align-items: center;
		gap: 4px;
	}

	.nav,
	.title {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 6px;
		height: 32px;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text);
		cursor: pointer;
		transition: background var(--fast) var(--ease);
	}

	.nav {
		flex: none;
		width: 32px;
		padding: 0;
		color: var(--text-dim);
	}

	.title {
		flex: 1;
		padding: 0 10px;
		font-weight: 650;
		font-size: 0.95rem;
	}

	.title :global(.icon) {
		color: var(--text-dim);
	}

	.nav:hover,
	.title:hover {
		background: var(--bg-elev-2);
		color: var(--text);
	}

	.weekdays,
	.days {
		display: grid;
		grid-template-columns: repeat(7, 1fr);
		gap: 2px;
	}

	.weekdays span {
		padding-bottom: 4px;
		text-align: center;
		font-size: 0.72rem;
		font-weight: 600;
		color: var(--text-faint);
	}

	.days:focus {
		outline: none;
	}

	.day {
		aspect-ratio: 1;
		display: grid;
		place-items: center;
		padding: 0;
		border: 0;
		border-radius: 50%;
		background: none;
		color: var(--text);
		font-size: 0.86rem;
		font-variant-numeric: tabular-nums;
		cursor: pointer;
		transition:
			background var(--fast) var(--ease),
			color var(--fast) var(--ease);
	}

	.day:hover:not(:disabled) {
		background: var(--bg-elev-2);
	}

	.day.out {
		color: var(--text-faint);
	}

	.day.today {
		box-shadow: inset 0 0 0 1.5px var(--accent);
		font-weight: 650;
	}

	.day.on,
	.day.on:hover {
		background: var(--accent);
		color: var(--accent-ink, #fff);
		box-shadow: none;
		font-weight: 650;
	}

	.day:disabled {
		color: var(--text-faint);
		opacity: 0.4;
		cursor: default;
	}

	.day:focus-visible,
	.month:focus-visible,
	.nav:focus-visible,
	.title:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}

	.months {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: 6px;
	}

	.month {
		height: 44px;
		border: 0;
		border-radius: var(--radius-sm);
		background: none;
		color: var(--text);
		cursor: pointer;
	}

	.month:hover:not(:disabled) {
		background: var(--bg-elev-2);
	}

	.month.on {
		background: var(--accent);
		color: var(--accent-ink, #fff);
		font-weight: 650;
	}

	.month:disabled {
		opacity: 0.4;
		cursor: default;
	}

	.time {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 10px;
		padding-top: 10px;
		border-top: 1px solid var(--line);
	}

	.clock {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		font-weight: 650;
	}

	.part {
		width: 48px;
		padding: 7px 0;
		text-align: center;
		font-variant-numeric: tabular-nums;
	}

	.foot {
		display: flex;
		align-items: center;
		gap: 6px;
	}

	.foot .done {
		margin-left: auto;
	}

	.scrim {
		display: none;
	}

	/* A phone: a sheet from the bottom, with room for a thumb. */
	@media (max-width: 600px) {
		.scrim {
			display: block;
			position: fixed;
			inset: 0;
			z-index: var(--layer-popup-scrim);
			background: rgb(0 0 0 / 0.45);
		}

		.panel {
			top: auto;
			left: 10px;
			right: 10px;
			bottom: calc(10px + env(safe-area-inset-bottom));
			width: auto;
			max-height: calc(100dvh - 20px - env(safe-area-inset-bottom));
			padding: 16px;
			border-radius: 18px;
			animation: sheet-up 220ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
		}

		.day {
			aspect-ratio: auto;
			height: 44px;
			border-radius: 12px;
			font-size: 0.95rem;
		}

		.foot :global(.btn) {
			min-height: 40px;
		}
	}

	@keyframes sheet-up {
		from {
			transform: translateY(24px);
			opacity: 0;
		}
	}
</style>
