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
			// Not read back from `now`: the effect would run itself again.
			const time = Date.now();
			now = time;
			if (time >= target && !told) {
				told = true;
				onzero?.();
			}
			timer = setTimeout(tick, 1000 - (time % 1000) + 5);
		};
		tick();
		return () => clearTimeout(timer);
	});

	const parts = $derived(clockParts(target - now));
	const tiles = $derived([
		{ n: parts.days, unit: parts.days === 1 ? 'day' : 'days' },
		{ n: parts.hours, unit: 'hours' },
		{ n: parts.minutes, unit: 'minutes' },
		{ n: parts.seconds, unit: 'seconds' }
	]);
	/** Read out to the minute: a voice reading every second is noise. */
	const spoken = $derived(
		`${parts.days} ${parts.days === 1 ? 'day' : 'days'}, ${parts.hours} hours and ${parts.minutes} minutes to go`
	);
</script>

<div class="countdown" class:compact role="timer" aria-label={spoken}>
	{#each tiles as t, i (i)}
		<div class="part" aria-hidden="true">
			<span class="n">{i === 0 ? t.n : pad(t.n)}</span>
			<span class="unit">{t.unit}</span>
		</div>
	{/each}
</div>

<style>
	/* Four tiles of dark glass, a figure each: the picture behind them may be
	   anything, so they bring their own ground. A page sizes them with
	   `--tile-w`, `--tile-h` and `--tile-n`. */
	.countdown {
		display: flex;
		gap: 10px;
		max-width: 100%;
		overflow-wrap: normal;
	}

	.part {
		/* A width, not a flex basis: a row that is only as wide as its
		   content measures its tiles by their width. */
		flex: 0 1 auto;
		width: var(--tile-w, 92px);
		min-width: 0;
		height: var(--tile-h, 70px);
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 1px;
		border: 1px solid var(--line-strong);
		border-radius: 16px;
		/* The page's own colour, half clear: dark on a dark theme, pale on a
		   light one, so the figures in `--text` always read. */
		background: color-mix(in srgb, var(--bg) 50%, transparent);
	}

	.n {
		font-size: var(--tile-n, 1.75rem);
		font-weight: 700;
		line-height: 1.2;
		font-variant-numeric: tabular-nums;
		color: var(--text);
	}

	.unit {
		font-size: 0.625rem;
		font-weight: 500;
		line-height: 1.2;
		color: var(--text-dim);
	}

	.compact {
		--tile-w: 80px;
		--tile-h: 62px;
		--tile-n: 1.5rem;
	}

	/* A phone: the four share the row. */
	@media (max-width: 760px) {
		.countdown {
			--tile-h: 62px;
			--tile-n: 1.5rem;
		}

		.part {
			flex: 1 1 0;
			width: auto;
		}
	}
</style>
