<script lang="ts">
	import { titleHref } from '#lib/titles';
	import Icon from './Icon.svelte';
	import { img } from '#lib/api';
	import { airTime, episodeCode, plural, prettyDate, relativeDate, runtime } from '#lib/format';
	import { contextMenu, type MenuSource } from '#lib/menu.svelte';
	import { nextVolume } from '#lib/menus';
	import { settings } from '#lib/settings.svelte';
	import { withLine } from '#lib/together';
	import { byPage, isReading, type UpNextEntry, StepWord, stepWord } from '#lib/types';

	interface Props {
		entry: UpNextEntry;
		/** The one to go on with first: a wider card with the episode's picture
		 *  and a button that says what its tick does. */
		lead?: boolean;
		/** What a right-click, or a hold, offers. */
		menu?: MenuSource;
		/** Marks the next episode watched, or the next chapter read. */
		ontick?: () => Promise<unknown> | unknown;
	}

	let { entry, lead = false, menu, ontick }: Props = $props();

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
	/** The episode's own picture leads, unless it would give the episode away. */
	const still = $derived(
		img(
			(settings.current.spoilerProtection ? null : next?.still_path) ??
				item.backdrop_path ??
				item.poster_path,
			'w300'
		)
	);
	const poster = $derived(img(item.poster_path ?? item.backdrop_path, 'w92'));
	/** Out and not yet watched: what is left of a show. */
	const left = $derived(Math.max(0, item.total_episodes - item.watched_episodes));
	/** "S2 · E4", as the Library says it. */
	const code = $derived(next ? `S${next.season_number} · E${next.episode_number}` : '');

	/** A book read by the page says where it is, not what is next. */
	const pages = $derived(byPage(item));
	const at = $derived(
		item.watched_episodes === 0
			? 'Not started'
			: `Page ${item.watched_episodes}${item.total_episodes > 0 ? ` of ${item.total_episodes}` : ''}`
	);

	/** A manga whose chapters nobody has listed goes on by the volume. */
	const byVolume = $derived(!!item.volume?.by_hand);
	const volume = $derived(nextVolume(item));
	const volumeLine = $derived(volume ? `Volume ${volume} next` : 'All volumes read');

	const canTick = $derived(
		!!ontick && ((manga && (!byVolume || !!volume)) || next?.aired === true)
	);

	/** Where you are, in a few words: "S3 · E7 next". */
	const line = $derived.by(() => {
		if (pages) return at;
		if (byVolume) return volumeLine;
		if (manga) return `${StepWord(item.kind)} ${item.watched_episodes + 1} next`;
		if (next?.aired) return item.watched_episodes === 0 ? `Start · ${code}` : `${code} next`;
		if (next)
			return next.air_date ? `${code} · ${prettyDate(next.air_date)}` : `${code} · date to come`;
		return item.watched_episodes >= item.total_episodes ? 'Finished' : 'Caught up';
	});
	/** The lead card has room for more: how long it runs and what is left. */
	const facts = $derived.by(() => {
		if (pages) return at;
		if (byVolume) return volumeLine;
		if (manga)
			return `${StepWord(item.kind)} ${item.watched_episodes + 1} · ${
				item.volume ? `volume ${item.volume.number} finished` : `${item.watched_episodes} read`
			}`;
		if (next?.aired)
			return [
				code,
				item.kind === 'tv' ? runtime(item.runtime) : '',
				left > 0 ? `${plural(left, 'episode')} left` : ''
			]
				.filter(Boolean)
				.join(' · ');
		if (next)
			return next.air_date
				? `${code} · ${prettyDate(next.air_date)} · ${airTime(next.air_at)}`
				: `${code} · date to come`;
		return line;
	});
	/** Everything the card knows, for a pointer that rests on it. */
	const more = $derived(
		[
			next?.aired && next.name
				? `${episodeCode(next.season_number, next.episode_number)} ${next.name}`
				: '',
			item.total_episodes > 0 && !byVolume
				? `${item.watched_episodes} of ${item.total_episodes} ${manga ? `${stepWord(item.kind, pages)}s` : 'episodes'}`
				: '',
			item.volume ? `volume ${item.volume.number} finished` : '',
			item.last_watched_at
				? `last ${manga ? 'read' : 'watched'} ${relativeDate(item.last_watched_at)}`
				: '',
			item.watched_with?.length ? withLine(item.watched_with) : ''
		]
			.filter(Boolean)
			.join(' · ')
	);
	const tickLabel = $derived(
		pages
			? `Update your page in ${item.name}`
			: manga
				? volume
					? `Mark volume ${volume} read`
					: `Mark ${stepWord(item.kind)} ${item.watched_episodes + 1} read`
				: next
					? `Mark ${episodeCode(next.season_number, next.episode_number)} watched`
					: ''
	);
</script>

<div class="keep" class:lead use:contextMenu={menu}>
	<a class="link" href={titleHref(item)} title={more || undefined}>
		<span class="art" style:--tint={item.accent.shade}>
			{#if lead ? still : poster}
				<img src={lead ? still : poster} alt="" loading="lazy" decoding="async" />
			{/if}
		</span>
		<span class="words">
			{#if lead}<span class="eyebrow">Up next</span>{/if}
			<strong class="name">{item.name}</strong>
			<span class="sub">{lead ? facts : line}</span>
		</span>
	</a>
	{#if canTick}
		<button
			class="tick hit"
			class:busy={ticking}
			aria-label={tickLabel}
			title={tickLabel}
			disabled={ticking}
			onclick={tick}
		>
			<Icon name="check" size={lead ? 20 : 18} />
			{#if lead}<span class="word">{pages ? 'Update page' : manga ? 'Read' : 'Watched'}</span>{/if}
		</button>
	{/if}
</div>

<style>
	/* One thing you are part-way through: its cover, its name, where you
	   are, and a tick that marks the next one. One press, Undo in its toast. */
	.keep {
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
		height: 80px;
		padding: 8px 10px;
		border-radius: 18px;
		border: 1px solid var(--line);
		background: var(--bg-elev);
		transition: border-color var(--fast) var(--ease);
		box-shadow: var(--lift);
	}

	.keep:hover,
	.keep:focus-within {
		border-color: var(--line-strong);
	}

	.link {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 10px;
		color: inherit;
		text-decoration: none;
	}

	.art {
		flex: none;
		width: 44px;
		height: 62px;
		border-radius: 9px;
		background: var(--tint, var(--bg-elev-2));
		overflow: hidden;
	}

	.art img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.words {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.name,
	.sub {
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}

	.name {
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 1.2;
	}

	.sub {
		font-size: 0.75rem;
		line-height: 1.25;
		color: var(--text-faint);
	}

	.tick {
		flex: none;
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 8px;
		width: 38px;
		height: 38px;
		padding: 0;
		border: 1px solid var(--ring);
		border-radius: var(--radius-btn);
		background: transparent;
		color: var(--text);
		font: inherit;
		cursor: pointer;
		transition:
			background var(--fast) var(--ease),
			border-color var(--fast) var(--ease),
			transform var(--fast) var(--ease);
	}

	.tick:hover,
	.tick:focus-visible {
		background: var(--fill);
		border-color: transparent;
		color: var(--accent-ink);
	}

	.tick:active {
		transform: scale(0.96);
	}

	.tick.busy {
		opacity: 0.6;
	}

	/* The lead: the episode's picture, a line saying it is next, and the
	   tick as the page's one filled button. */
	.lead {
		height: auto;
		min-height: 106px;
		gap: 16px;
		padding: 14px;
		border-radius: 22px;
	}

	.lead .link {
		gap: 16px;
	}

	.lead .art {
		width: 144px;
		height: 76px;
		border-radius: 12px;
	}

	.eyebrow {
		font-size: 0.6875rem;
		font-weight: 600;
		line-height: 1.2;
		letter-spacing: 0.07em;
		text-transform: uppercase;
		color: var(--text-faint);
	}

	.lead .name {
		font-size: 1.25rem;
	}

	.lead .sub {
		font-size: 0.8125rem;
		color: var(--text-dim);
	}

	.lead .tick {
		width: auto;
		height: 48px;
		padding: 0 22px;
		border-color: transparent;
		background: var(--fill);
		color: var(--accent-ink);
		font-size: 0.9375rem;
		font-weight: 600;
	}

	.lead .tick:hover,
	.lead .tick:focus-visible {
		filter: brightness(1.08);
	}

	/* A phone: the cards stand in a sideways row, a little smaller, and the
	   lead's tick is a square a thumb can hit. */
	@media (max-width: 760px) {
		.keep {
			height: 72px;
			padding: 8px 10px 8px 8px;
		}

		.art {
			width: 40px;
			height: 56px;
		}

		.name {
			font-size: 0.875rem;
		}

		.tick {
			border: 0;
			border-radius: 13px;
			background: color-mix(in srgb, var(--text) 10%, transparent);
		}

		.lead {
			min-height: 86px;
			gap: 12px;
			padding: 10px 12px 10px 10px;
			border-radius: 20px;
		}

		.lead .link {
			gap: 12px;
		}

		.lead .art {
			width: 104px;
			height: 66px;
		}

		.lead .name {
			font-size: 1rem;
		}

		.lead .sub {
			font-size: 0.75rem;
		}

		.lead .tick {
			width: 48px;
			padding: 0;
			border-radius: 15px;
		}

		.word {
			display: none;
		}
	}
</style>
