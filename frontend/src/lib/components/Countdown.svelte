<script lang="ts">
	import { clockParts, pad } from '#lib/events';

	interface Props {
		/** The moment it counts down to. */
		zero: string;
		/** Smaller, for a page header beside other things. */
		compact?: boolean;
		/** Reached while this was on screen. */
		onzero?: () => void;
	}

	let { zero, compact = false, onzero }: Props = $props();

	const target = $derived(Date.parse(zero));
	let now = $state(Date.now());
	let told = false;

	// One tick a second, lined up with the clock's own second so the digits
	// turn together with the system clock beside them.
	$effect(() => {
		let timer: ReturnType<typeof setTimeout>;
		const tick = () => {
			now = Date.now();
			if (now >= target && !told) {
				told = true;
				onzero?.();
			}
			timer = setTimeout(tick, 1000 - (now % 1000) + 5);
		};
		tick();
		return () => clearTimeout(timer);
	});

	const parts = $derived(clockParts(target - now));
	const tiles = $derived([
		{ n: parts.days, unit: parts.days === 1 ? 'day' : 'days' },
		{ n: parts.hours, unit: 'hours' },
		{ n: parts.minutes, unit: 'min' },
		{ n: parts.seconds, unit: 'sec' }
	]);
	/** Read out to the minute: a voice reading every second is noise. */
	const spoken = $derived(
		`${parts.days} ${parts.days === 1 ? 'day' : 'days'}, ${parts.hours} hours and ${parts.minutes} minutes to go`
	);
</script>

<div class="countdown" class:compact role="timer" aria-label={spoken}>
	{#each tiles as t, i (t.unit)}
		{#if i > 0}<span class="sep" aria-hidden="true"></span>{/if}
		<div class="part" aria-hidden="true">
			<span class="n">{i === 0 ? t.n : pad(t.n)}</span>
			<span class="unit">{t.unit}</span>
		</div>
	{/each}
</div>

<style>
	/* One strip of glass with the four figures in a row: a clock, not four cards. */
	.countdown {
		display: inline-flex;
		align-items: center;
		gap: 18px;
		padding: 12px 24px 11px;
		border: 1px solid color-mix(in srgb, var(--text) 12%, transparent);
		border-radius: 20px;
		background: color-mix(in srgb, var(--bg) 34%, transparent);
		backdrop-filter: var(--frost);
		box-shadow:
			inset 0 1px 0 color-mix(in srgb, var(--text) 8%, transparent),
			0 18px 40px -24px rgb(0 0 0 / 0.7);
		overflow-wrap: normal;
	}

	.part {
		display: flex;
		flex-direction: column;
		align-items: center;
		min-width: 2.6ch;
	}

	.sep {
		align-self: stretch;
		width: 1px;
		margin: 4px 0;
		background: color-mix(in srgb, var(--text) 14%, transparent);
	}

	.n {
		font-size: 2.1rem;
		font-weight: 700;
		line-height: 1;
		letter-spacing: -0.035em;
		font-variant-numeric: tabular-nums;
		color: var(--text);
	}

	.unit {
		margin-top: 5px;
		font-size: 0.62rem;
		font-weight: 600;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-dim);
	}

	.compact {
		gap: 14px;
		padding: 9px 18px 8px;
		border-radius: 16px;
	}

	.compact .n {
		font-size: 1.6rem;
	}

	@media (max-width: 480px) {
		.countdown {
			gap: 12px;
			padding: 10px 16px 9px;
		}

		.n {
			font-size: 1.75rem;
		}
	}
</style>
