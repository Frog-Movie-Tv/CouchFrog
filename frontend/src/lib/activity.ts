import type { ActivityItem } from './types';
import { volumesNamed } from './volumes';

/**
 * What someone did, after their name: "watched 6 episodes of Dark", or for a
 * manga, whose chapters come as episodes with no season, "read chapter 12 of
 * Berserk".
 */
export function activityLine(item: ActivityItem): string {
	const name = item.title.name;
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
