<script lang="ts">
	import { titleHref } from '#lib/titles';
	import HomeCard from './HomeCard.svelte';
	import { img } from '#lib/api';
	import { episodeCode, relativeDate } from '#lib/format';
	import type { MenuSource } from '#lib/menu.svelte';
	import { nextVolume } from '#lib/menus';
	import { settings } from '#lib/settings.svelte';
	import { withLine } from '#lib/together';
	import { byPage, isReading, type UpNextEntry, StepWord, stepWord } from '#lib/types';

	interface Props {
		entry: UpNextEntry;
		/** With the episode's own picture, lying down; otherwise its cover. */
		wide?: boolean;
		/** What a right-click, or a hold, offers. */
		menu?: MenuSource;
		/** Marks the next episode watched, or the next chapter read. */
		ontick?: () => Promise<unknown> | unknown;
	}

	let { entry, wide = false, menu, ontick }: Props = $props();

	const item = $derived(entry.item);
	/** A manga goes on by the chapter, and may not know how many there are. */
	const manga = $derived(isReading(item.kind));
	const next = $derived(entry.next);
	/** The episode's own picture leads, unless it would give the episode away. */
	const still = $derived(
		(settings.current.spoilerProtection ? null : next?.still_path) ??
			item.backdrop_path ??
			item.poster_path
	);
	const src = $derived(
		wide ? img(still, 'w500') : img(item.poster_path ?? item.backdrop_path, 'w342')
	);
	/** "S2 E4", as every card on Home says it. */
	const code = $derived(next ? `S${next.season_number} E${next.episode_number}` : '');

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

	/** Where you are, in a few words: "S3 E7". */
	const line = $derived.by(() => {
		if (pages) return at;
		if (byVolume) return volumeLine;
		if (manga) return `${StepWord(item.kind)} ${item.watched_episodes + 1}`;
		if (next?.aired) return code;
		if (next) return `${code}, ${next.air_date ? relativeDate(next.air_date) : 'date to come'}`;
		return item.watched_episodes >= item.total_episodes ? 'Finished' : 'Caught up';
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

<HomeCard
	href={titleHref(item)}
	{src}
	name={item.name}
	book={manga}
	{line}
	{wide}
	tint={item.accent.shade}
	title={more || undefined}
	progress={item.total_episodes > 0
		? Math.min(1, item.watched_episodes / item.total_episodes)
		: undefined}
	{menu}
	tick={canTick && ontick ? { label: tickLabel, run: ontick } : undefined}
/>
