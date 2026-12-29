/**
 * What a shelf says of the titles on it, whatever they are: where you are in
 * one, and how long it is. A film goes by its minutes, a show by its
 * episodes, something read by its volumes, chapters, issues or pages.
 */
import { notOut } from './add';
import { timeLeft } from './books';
import { plural, runtime } from './format';
import { nextVolume } from './menus';
import { byPage, isReading, StepWord, stepWord, type Length, type LibraryItem } from './types';

/** How long a title is, as one figure: "2h 44m", "31h", "162 chapters". */
export function lengthOn(item: LibraryItem, length: Length | undefined): string {
	if (item.kind === 'movie') return runtime(item.runtime || length?.total);
	if (!isReading(item.kind)) {
		if (length?.total) return timeLeft(length.total);
		return item.total_episodes > 0 ? plural(item.total_episodes, 'episode') : '';
	}
	if (byPage(item) && item.pages) return plural(item.pages, 'page');
	return item.total_episodes > 0
		? plural(item.total_episodes, stepWord(item.kind, byPage(item)))
		: '';
}

/** Where you are in a title: what comes next of it, or how long it is before
 *  you start. */
export function whereOn(item: LibraryItem, length: Length | undefined, seen: boolean): string {
	if (seen) return isReading(item.kind) ? 'Completed' : 'Watched';
	if (notOut(item.release_date)) return 'Not out yet';
	if (item.kind === 'movie') return lengthOn(item, length) || 'Not watched';
	if (isReading(item.kind)) {
		const volume = nextVolume(item) ?? (item.volume ? item.volume.number + 1 : null);
		if (volume && !(item.volume?.of && volume > item.volume.of)) return `Volume ${volume} next`;
		if (item.watched_episodes > 0) {
			return byPage(item)
				? `Page ${item.watched_episodes}`
				: `${StepWord(item.kind)} ${item.watched_episodes + 1} next`;
		}
		return lengthOn(item, length) || 'Not started';
	}
	const at = item.next_episode;
	if (at)
		return at.season === 1 ? `Episode ${at.episode} next` : `S${at.season} · E${at.episode} next`;
	return lengthOn(item, length) || 'Not started';
}
