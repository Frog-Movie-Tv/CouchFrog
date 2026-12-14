<script lang="ts">
	import { titleHref } from '#lib/titles';
	import Icon from './Icon.svelte';
	import { img } from '#lib/api';
	import { airTime, episodeCode, plural, prettyDate, relativeDate } from '#lib/format';
	import { contextMenu, type MenuSource } from '#lib/menu.svelte';
	import { withLine } from '#lib/together';
	import { isReading, type UpNextEntry } from '#lib/types';

	interface Props {
		entry: UpNextEntry;
		/** What a right-click, or a hold, offers. */
		menu?: MenuSource;
		/** Marks the next episode watched, or the next chapter read. */
		ontick?: () => Promise<unknown> | unknown;
	}

	let { entry, menu, ontick }: Props = $props();

	let ticking = $state(false);
	async function tick() {
		if (!ontick || ticking) return;
		ticking = true;
		try {
			await ontick();
		} finally {
			ticking = false;
		}
	}

	const item = $derived(entry.item);
	/** A manga goes on by the chapter, and may not know how many there are. */
	const manga = $derived(isReading(item.kind));
	const next = $derived(entry.next);
	const backdrop = $derived(img(item.backdrop_path ?? item.poster_path, 'w780'));
	const progress = $derived(
		item.total_episodes > 0 ? (item.watched_episodes / item.total_episodes) * 100 : 0
	);
	/** Out and not yet watched: what is left of a show. */
	const left = $derived(Math.max(0, item.total_episodes - item.watched_episodes));
	/** "3 episodes left · last watched 2 days ago". */
	const since = $derived(
		manga || item.kind !== 'tv'
			? ''
			: [
					left > 0 ? `${plural(left, 'episode')} left` : '',
					item.last_watched_at ? `last watched ${relativeDate(item.last_watched_at)}` : ''
				]
					.filter(Boolean)
					.join(' · ')
	);
	const canTick = $derived(!!ontick && (manga || next?.aired === true));
	const tickLabel = $derived(
		manga
			? `Mark chapter ${item.watched_episodes + 1} read`
			: next
				? `Mark ${episodeCode(next.season_number, next.episode_number)} watched`
				: ''
	);
</script>

<div class="card" style:--tint={item.accent.shade} use:contextMenu={menu}>
	<a class="link" href={titleHref(item)}>
		<div class="art">
			{#if backdrop}
				<img src={backdrop} alt="" loading="lazy" decoding="async" />
			{/if}
			<div class="veil" aria-hidden="true"></div>

			{#if item.logo_path}
				<img class="logo" src={img(item.logo_path, 'w300')} alt={item.name} loading="lazy" />
			{:else}
				<span class="name">{item.name}</span>
			{/if}

			{#if next?.aired === false}
				<span class="waiting"><Icon name="clock" size={13} /> Caught up</span>
			{:else if !canTick}
				<span class="play" aria-hidden="true"><Icon name="play" size={13} filled /></span>
			{/if}
		</div>

		<div class="meta">
			{#if manga}
				<span class="next">
					<strong>Chapter {item.watched_episodes + 1}</strong>
					<span class="ep">{item.watched_episodes} read</span>
				</span>
			{:else if next && next.aired && item.watched_episodes === 0}
				<span class="next">
					<strong>Start</strong>
					<span class="ep"
						>{episodeCode(next.season_number, next.episode_number)}{next.name
							? ` · ${next.name}`
							: ''}</span
					>
				</span>
			{:else if next && next.aired}
				<span class="next">
					<strong>{episodeCode(next.season_number, next.episode_number)}</strong>
					{#if next.name}<span class="ep">{next.name}</span>{/if}
				</span>
			{:else if next}
				<span class="next muted">
					Next episode {next.air_date ? prettyDate(next.air_date) : 'to be announced'}
					{#if next.air_date}· {airTime(next.air_at)}{/if}
				</span>
			{:else if item.watched_episodes >= item.total_episodes}
				<span class="next muted">Finished</span>
			{:else}
				<span class="next muted">Caught up</span>
			{/if}

			{#if since}
				<span class="since faint">{since}</span>
			{/if}

			{#if item.watched_with?.length}
				<span class="with"><Icon name="users" size={12} />{withLine(item.watched_with)}</span>
			{/if}

			{#if item.total_episodes > 0}
				{@const unit = manga ? 'chapters' : 'episodes'}
				<div class="bar" aria-label="{item.watched_episodes} of {item.total_episodes} {unit}">
					<i style:width="{progress}%"></i>
				</div>
				<span class="faint small">{item.watched_episodes} / {item.total_episodes} {unit}</span>
			{/if}
		</div>
	</a>
	{#if canTick}
		<button
			class="tick"
			class:busy={ticking}
			aria-label={tickLabel}
			title={tickLabel}
			disabled={ticking}
			onclick={tick}
		>
			<Icon name="check" size={17} />
		</button>
	{/if}
</div>

<style>
	.card {
		position: relative;
		container-type: inline-size;
		display: flex;
		flex-direction: column;
		min-width: 0;
		border-radius: var(--radius);
		overflow: hidden;
		background: var(--bg-elev);
		background-image: var(--grain);
		border: 1px solid var(--line);
		transition:
			transform var(--slow) var(--ease),
			border-color var(--fast) var(--ease);
	}

	.card:hover,
	.card:focus-within {
		transform: translateY(-3px);
		border-color: var(--line-strong);
	}

	.link {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 0;
		color: inherit;
		text-decoration: none;
	}

	/* The round tick sits where the play mark was, on the picture's corner:
	   one press marks the next episode watched, with Undo in its toast. */
	.tick {
		position: absolute;
		top: calc((100cqw / 16) * 9 - 46px);
		right: 12px;
		display: grid;
		place-items: center;
		width: 34px;
		height: 34px;
		padding: 0;
		border: 1.5px solid rgb(255 255 255 / 0.55);
		border-radius: 50%;
		background: rgb(10 12 11 / 0.55);
		backdrop-filter: blur(8px);
		color: #fff;
		cursor: pointer;
		box-shadow: var(--shadow-2);
		transition:
			background var(--fast) var(--ease),
			border-color var(--fast) var(--ease),
			transform var(--fast) var(--ease);
	}

	.tick:hover,
	.tick:focus-visible {
		background: var(--good);
		border-color: var(--good);
		color: var(--bg);
		transform: scale(1.06);
	}

	.tick.busy {
		opacity: 0.6;
	}

	.since {
		font-size: 0.76rem;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}

	/* 16:9, the shape a streaming app uses for something you are mid-way
	   through -- a full-width portrait poster is a thousand pixels tall. */
	.art {
		position: relative;
		aspect-ratio: 16 / 9;
		background: var(--tint, var(--bg-elev-2));
		overflow: hidden;
	}

	.art > img:first-child {
		width: 100%;
		height: 100%;
		object-fit: cover;
		display: block;
	}

	.veil {
		position: absolute;
		inset: 0;
		background: linear-gradient(to top, rgba(0, 0, 0, 0.82), rgba(0, 0, 0, 0.1) 60%);
	}

	.logo {
		position: absolute;
		left: 14px;
		bottom: 12px;
		max-width: 58%;
		max-height: 42px;
		object-fit: contain;
		object-position: left bottom;
		filter: drop-shadow(0 2px 10px rgba(0, 0, 0, 0.7));
	}

	.name {
		position: absolute;
		left: 14px;
		bottom: 12px;
		right: 50px;
		font-weight: 650;
		font-size: 1rem;
		color: #fff;
		text-shadow: 0 2px 10px rgba(0, 0, 0, 0.7);
		line-height: 1.2;
	}

	.waiting {
		position: absolute;
		right: 12px;
		bottom: 12px;
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 5px 11px;
		border-radius: var(--radius-pill);
		background: rgba(10, 12, 11, 0.74);
		border: 1px solid rgba(255, 255, 255, 0.16);
		color: #fff;
		font-size: 0.72rem;
		font-weight: 600;
	}

	.play {
		position: absolute;
		right: 12px;
		bottom: 12px;
		width: 34px;
		height: 34px;
		display: grid;
		place-items: center;
		border-radius: 50%;
		background: var(--accent);
		color: var(--accent-ink);
		box-shadow: var(--shadow-2);
	}

	.meta {
		display: flex;
		flex-direction: column;
		gap: 6px;
		padding: 12px 14px 14px;
	}

	.next {
		display: flex;
		align-items: baseline;
		gap: 8px;
		min-width: 0;
		font-size: 0.86rem;
	}

	.next strong {
		font-variant-numeric: tabular-nums;
		color: var(--accent);
		flex: none;
	}

	.with {
		display: flex;
		align-items: center;
		gap: 5px;
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		font-size: 0.78rem;
		color: var(--text-dim);
	}

	.ep {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.bar {
		height: 4px;
		border-radius: var(--radius-pill);
		background: var(--line-strong);
		overflow: hidden;
	}

	.bar i {
		display: block;
		height: 100%;
		background: var(--accent);
	}

	.small {
		font-size: 0.72rem;
	}
</style>
