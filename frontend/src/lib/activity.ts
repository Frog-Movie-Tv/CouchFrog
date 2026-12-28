import type { ActivityItem } from './types';
import { volumesNamed } from './volumes';

/**
 * What someone did, after their name: "watched 6 episodes of Dark", or for a
 * manga, whose chapters come as episodes with no season, "read chapter 12 of
 * Berserk".
 */
export function activityLine(item: ActivityItem): string {
	const name = item.title.name;
	// All of a manga, told apart from the volumes finished on the way there.
	const manga = item.title.kind === 'manga' || item.title.kind === 'comic';
	if (item.did === 'finished' && manga) {
		const what = item.title.light_novel ? 'light novel' : item.title.kind;
		return `completed the ${what} ${name}`;
	}
	if (item.did === 'finished') return `finished ${name}`;
	if (item.finished_season != null) return `completed season ${item.finished_season} of ${name}`;
	if (item.did === 'started') return `started reading ${name}`;
	if (item.did === 'planned') return `wants to read ${name}`;
	// Manga and books are read. Not `isReading`: types.ts reads settings,
	// which the node tests cannot load.
	if (item.title.kind === 'manga' || item.title.kind === 'book' || item.title.kind === 'comic') {
		if (item.volumes?.length) {
			return `finished ${volumesNamed(item.volumes).toLowerCase()} of ${item.edition ?? name}`;
		}
		const did = item.did === 'rewatched' ? 'reread' : 'read';
		const part = item.by_page ? 'page' : item.title.kind === 'comic' ? 'issue' : 'chapter';
		if (item.range) return `${did} ${part}s ${item.range[0]}–${item.range[1]} of ${name}`;
		if (item.episodes > 1) return `${did} ${item.episodes} ${part}s of ${name}`;
		if (item.episode !== null && !item.by_page) {
			return `${did} ${part} ${item.episode} of ${name}`;
		}
		return `${did} ${name}`;
	}
	if (item.episodes > 1) return `${item.did} ${item.episodes} episodes of ${name}`;
	if (item.episodes === 1 && item.episode !== null) {
		return `${item.did} S${item.season} E${item.episode} of ${name}`;
	}
	return `${item.did} ${name}`;
}

/**
 * How much it was, as a card shows it beside the name: "6 episodes",
 * "S2 E3", "Season 2", "12 chapters", "Film". Nothing for a book only put
 * on the list.
 */
export function activityAmount(item: ActivityItem): string | null {
	const kind = item.title.kind;
	const reading = kind === 'manga' || kind === 'book' || kind === 'comic';
	if (item.did === 'planned') return null;
	if (item.did === 'started') return 'Started';
	if (item.did === 'finished') return reading && kind !== 'book' ? 'Completed' : 'Finished';
	if (item.finished_season != null) return `Season ${item.finished_season}`;
	if (reading) {
		if (item.volumes?.length) return volumesNamed(item.volumes);
		const part = item.by_page ? 'Page' : kind === 'comic' ? 'Issue' : 'Chapter';
		if (item.range) return `${part}s ${item.range[0]}–${item.range[1]}`;
		if (item.episodes > 1) return `${item.episodes} ${part.toLowerCase()}s`;
		if (item.episode !== null) return `${part} ${item.episode}`;
		return kind === 'book' ? 'Book' : kind === 'comic' ? 'Comic' : 'Manga';
	}
	if (item.episodes > 1) return `${item.episodes} episodes`;
	if (item.episodes === 1 && item.episode !== null) return `S${item.season} E${item.episode}`;
	return item.title.kind === 'movie' ? 'Film' : null;
}
