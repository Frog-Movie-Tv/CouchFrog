<script lang="ts">
	import { BRAND } from '#lib/brand';
	import { backCloses } from '#lib/layers.svelte';
	import { fade, fly } from 'svelte/transition';
	import Icon from './Icon.svelte';
	import Spinner from './Spinner.svelte';
	import Select from './Select.svelte';
	import { api, img } from '#lib/api';
	import { longRuntime, plural } from '#lib/format';
	import { renderReview, toBlob } from '#lib/review';
	import { titleHref } from '#lib/titles';
	import { toasts } from '#lib/toast.svelte';
	import type { FullStats, Rewind } from '#lib/types';

	/*
	 * Rewind: a year looked back on, month by month, with the picture of it
	 * to save or share. A month picked from the bars narrows the figures and
	 * Most watched to it; the picture is always the whole year.
	 */
	interface Props {
		year: number;
		/** Every year with something watched, newest first. */
		years?: number[];
		/** Already-loaded stats for this year, to skip a request. */
		stats?: FullStats | null;
		onclose: () => void;
	}

	let { year: first, years = [], stats = null, onclose }: Props = $props();

	// svelte-ignore state_referenced_locally
	let year = $state(first);
	let month = $state<number | null>(null);
	let found = $state<Rewind | null>(null);
	let wholeYear = $state<Rewind | null>(null);

	const MONTHS = Array.from({ length: 12 }, (_, i) =>
		new Date(2026, i, 15).toLocaleDateString(undefined, { month: 'short' })
	);
	const monthName = (m: number) =>
		new Date(2026, m - 1, 15).toLocaleDateString(undefined, { month: 'long' });

	const yearOptions = $derived(
		[...new Set([first, ...years])]
			.sort((a, b) => b - a)
			.map((y) => ({ value: String(y), label: String(y) }))
	);

	$effect(() => {
		const y = year;
		const m = month;
		let current = true;
		api
			.rewind(y, m ?? undefined)
			.then((r) => {
				if (!current) return;
				found = r;
				if (m === null) wholeYear = r;
			})
			.catch(() => {});
		return () => {
			current = false;
		};
	});

	const bars = $derived(wholeYear?.year === year ? (wholeYear.months ?? []) : []);
	const most = $derived(Math.max(1, ...bars.map((b) => b.minutes)));
	const topMost = $derived(Math.max(1, ...(found?.top ?? []).map((t) => t.minutes)));
	const spanName = $derived(month ? `${monthName(month)} ${year}` : String(year));

	function pickMonth(m: number) {
		month = month === m ? null : m;
	}

	function pickYear(value: string) {
		const y = Number(value);
		if (!y || y === year) return;
		month = null;
		wholeYear = null;
		year = y;
	}

	let preview = $state<string | null>(null);
	let blob = $state<Blob | null>(null);
	let error = $state<string | null>(null);
	let busy = $state(false);

	const fileName = $derived(`${BRAND.slug}-${year}-in-review.png`);
	const canShare = $derived(
		!!blob &&
			typeof navigator !== 'undefined' &&
			!!navigator.canShare?.({ files: [new File([blob], fileName, { type: 'image/png' })] })
	);

	$effect(() => {
		void year;
		let cancelled = false;
		let url: string | null = null;
		preview = null;
		blob = null;
		error = null;
		(async () => {
			try {
				const data = stats?.year === year ? stats : await api.fullStats(year);
				if (cancelled) return;
				const canvas = await renderReview(data, year);
				const b = await toBlob(canvas);
				if (cancelled) return;
				blob = b;
				url = URL.createObjectURL(b);
				preview = url;
			} catch (e) {
				if (!cancelled) error = e instanceof Error ? e.message : 'Could not create the image.';
			}
		})();
		return () => {
			cancelled = true;
			if (url) URL.revokeObjectURL(url);
		};
	});

	async function share() {
		if (!blob) return;
		busy = true;
		try {
			const file = new File([blob], fileName, { type: 'image/png' });
			await navigator.share({ files: [file], title: `${year} in review` });
		} catch (e) {
			// Closing the share sheet is not an error worth showing.
			if (!(e instanceof DOMException && e.name === 'AbortError')) save();
		} finally {
			busy = false;
		}
	}

	function save() {
		if (!preview) return;
		const a = document.createElement('a');
		a.href = preview;
		a.download = fileName;
		a.click();
		toasts.push('Image saved');
	}

	// Open for as long as it is shown; Back closes it.
	backCloses(
		() => true,
		() => onclose()
	);

	function onKey(event: KeyboardEvent) {
		if (event.key === 'Escape') {
			event.preventDefault();
			onclose();
		}
	}
</script>

<svelte:window onkeydown={onKey} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" transition:fade={{ duration: 120 }} onclick={onclose}></div>

<div
	class="dialog"
	role="dialog"
	aria-modal="true"
	aria-labelledby="review-title"
	transition:fly={{ y: 16, duration: 180 }}
>
	<div class="head">
		<h2 id="review-title">Rewind</h2>
		<div class="head-tools">
			{#if yearOptions.length > 1}
				<Select label="Year" value={String(year)} options={yearOptions} onchange={pickYear} />
			{/if}
			<button class="btn ghost icon-only" aria-label="Close" onclick={onclose}>
				<Icon name="x" />
			</button>
		</div>
	</div>

	<div class="body">
		<div class="numbers">
			{#if bars.length}
				<div class="months" role="group" aria-label="Months of {year}">
					{#each bars as b (b.month)}
						<button
							class="month"
							class:on={month === b.month}
							class:empty={!b.minutes}
							aria-pressed={month === b.month}
							title="{monthName(b.month)}: {longRuntime(b.minutes)}"
							onclick={() => pickMonth(b.month)}
						>
							<span class="bar"><i style:height="{(b.minutes / most) * 100}%"></i></span>
							<span class="label">{MONTHS[b.month - 1]}</span>
						</button>
					{/each}
				</div>
			{/if}

			{#if found}
				<div class="time">
					<span class="eyebrow">{spanName}</span>
					<strong>{longRuntime(found.minutes)}</strong>
					{#if month}
						<button class="link" onclick={() => (month = null)}>Whole year</button>
					{/if}
				</div>
				<ul class="counts">
					<li>
						<b>{found.episodes.toLocaleString()}</b>
						{found.episodes === 1 ? 'episode' : 'episodes'}
					</li>
					<li><b>{found.films.toLocaleString()}</b> {found.films === 1 ? 'film' : 'films'}</li>
					<li><b>{found.days.toLocaleString()}</b> {found.days === 1 ? 'day' : 'days'}</li>
				</ul>

				<span class="eyebrow">Most watched</span>
				{#if found.top.length}
					<ol class="top">
						{#each found.top as t (t.id)}
							<li>
								<a href={titleHref(t)} onclick={onclose}>
									{#if t.poster_path}
										<img src={img(t.poster_path, 'w92')} alt="" loading="lazy" />
									{:else}
										<span class="noart"></span>
									{/if}
									<span class="what">
										<span class="row">
											<strong>{t.name}</strong>
											<span class="faint">{longRuntime(t.minutes)}</span>
										</span>
										<span class="meter"><i style:width="{(t.minutes / topMost) * 100}%"></i></span>
										<span class="faint small"
											>{t.kind === 'movie'
												? plural(t.watches, 'watch', 'watches')
												: plural(t.watches, 'episode')}</span
										>
									</span>
								</a>
							</li>
						{/each}
					</ol>
				{:else}
					<p class="faint">Nothing watched in {spanName}.</p>
				{/if}
			{:else}
				<Spinner label="Counting" />
			{/if}
		</div>

		<div class="picture">
			<div class="frame">
				{#if error}
					<p class="muted">{error}</p>
				{:else if preview}
					<img src={preview} alt="Your {year} in film and TV" />
				{:else}
					<Spinner label="Drawing your year" />
				{/if}
			</div>

			<div class="actions">
				{#if canShare}
					<button class="btn primary" disabled={busy} onclick={share}>
						<Icon name="share" size={17} /> Share
					</button>
					<button class="btn" disabled={!preview} onclick={save}>
						<Icon name="download" size={17} /> Save
					</button>
				{:else}
					<button class="btn primary" disabled={!preview} onclick={save}>
						<Icon name="download" size={17} /> Save image
					</button>
				{/if}
			</div>
		</div>
	</div>
</div>

<style>
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 95;
		background: rgba(0, 0, 0, 0.6);
	}

	.dialog {
		position: fixed;
		z-index: 96;
		left: 50%;
		top: 50%;
		transform: translate(-50%, -50%);
		width: min(900px, calc(100vw - 28px));
		max-height: calc(100dvh - 32px);
		display: flex;
		flex-direction: column;
		gap: 14px;
		padding: 18px;
		border-radius: var(--radius-lg);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-3);
	}

	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
	}

	h2 {
		font-size: 1.15rem;
	}

	.head-tools {
		display: flex;
		align-items: center;
		gap: 8px;
	}

	/* Figures beside the picture; under one another on a phone. */
	.body {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 300px;
		gap: 22px;
		min-height: 0;
		overflow-y: auto;
	}

	.numbers {
		display: flex;
		flex-direction: column;
		gap: 12px;
		min-width: 0;
	}

	.months {
		display: grid;
		grid-template-columns: repeat(12, minmax(0, 1fr));
		gap: 4px;
		height: 120px;
	}

	.month {
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 0;
		border: 0;
		background: none;
		color: var(--text-faint);
		cursor: pointer;
		font: inherit;
	}

	.month .bar {
		flex: 1;
		display: flex;
		align-items: flex-end;
		border-radius: 6px;
		background: var(--bg-elev-2);
		overflow: hidden;
	}

	.month .bar i {
		display: block;
		width: 100%;
		min-height: 3px;
		border-radius: 6px;
		background: color-mix(in srgb, var(--accent) 65%, transparent);
		transition: background var(--fast) var(--ease);
	}

	.month:hover .bar i,
	.month.on .bar i {
		background: var(--accent);
	}

	.month.empty .bar i {
		background: transparent;
	}

	.month .label {
		font-size: 0.68rem;
		font-weight: 600;
		text-align: center;
	}

	.month.on .label {
		color: var(--text);
	}

	.time {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 2px;
		padding: 14px 16px;
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--accent) 12%, var(--bg-elev-2));
	}

	.time strong {
		font-family: var(--font-display);
		font-size: 2.2rem;
		letter-spacing: -0.02em;
		line-height: 1.1;
		font-variant-numeric: tabular-nums;
	}

	.link {
		padding: 0;
		border: 0;
		background: none;
		color: var(--accent);
		font: inherit;
		font-size: 0.8rem;
		font-weight: 600;
		cursor: pointer;
	}

	.eyebrow {
		font-size: 0.72rem;
		font-weight: 700;
		color: var(--text-faint);
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}

	.counts {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 8px;
	}

	.counts li {
		display: flex;
		flex-direction: column;
		padding: 10px 12px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev-2);
		font-size: 0.76rem;
		color: var(--text-dim);
	}

	.counts b {
		font-size: 1.25rem;
		color: var(--text);
		font-variant-numeric: tabular-nums;
	}

	.top {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.top a {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 6px;
		border-radius: var(--radius-sm);
	}

	.top a:hover {
		background: var(--bg-hover);
	}

	.top img,
	.noart {
		flex: none;
		width: 32px;
		aspect-ratio: 2 / 3;
		border-radius: 5px;
		object-fit: cover;
		background: var(--bg-elev-2);
	}

	.what {
		display: flex;
		flex-direction: column;
		gap: 4px;
		flex: 1;
		min-width: 0;
	}

	.row {
		display: flex;
		justify-content: space-between;
		gap: 10px;
		font-size: 0.85rem;
	}

	.row strong {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-weight: 600;
	}

	.row .faint {
		flex: none;
	}

	.meter {
		height: 5px;
		border-radius: var(--radius-pill);
		background: var(--line-strong);
		overflow: hidden;
	}

	.meter i {
		display: block;
		height: 100%;
		background: var(--accent);
	}

	.small {
		font-size: 0.7rem;
	}

	.picture {
		display: flex;
		flex-direction: column;
		gap: 12px;
	}

	@media (max-width: 760px) {
		.body {
			grid-template-columns: minmax(0, 1fr);
		}
	}

	.icon-only {
		padding: 8px;
	}

	.frame {
		flex: 1;
		min-height: 0;
		display: grid;
		place-items: center;
		aspect-ratio: 9 / 16;
		max-height: calc(100dvh - 220px);
		margin: 0 auto;
		width: 100%;
		border-radius: var(--radius);
		background: var(--bg-elev-2);
		overflow: hidden;
	}

	.frame img {
		width: 100%;
		height: 100%;
		object-fit: contain;
	}

	.actions {
		display: flex;
		gap: 10px;
		justify-content: flex-end;
	}

	.actions .btn {
		flex: 1;
	}
</style>
