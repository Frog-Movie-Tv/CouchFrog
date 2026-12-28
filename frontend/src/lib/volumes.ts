import type { Volume, VolumeAt } from './types';

/** "3", "3 and 4", "3–6" or "1–11, 13": the volumes a day's reading finished. */
function numbers(volumes: number[]): string {
	if (volumes.length === 2) return volumes.join(' and ');
	const runs: [number, number][] = [];
	for (const n of volumes) {
		const run = runs.at(-1);
		if (run && n === run[1] + 1) run[1] = n;
		else runs.push([n, n]);
	}
	return runs.map(([a, b]) => (a === b ? `${a}` : `${a}–${b}`)).join(', ');
}

/**
 * A printing without the manga's name before it, which the page already
 * says: "Naruto (3-in-1 Edition)" is the 3-in-1 Edition.
 */
export function editionNamed(name: string, manga: string): string {
	if (!name.toLowerCase().startsWith(manga.toLowerCase())) return name;
	const rest = name
		.slice(manga.length)
		.replace(/^[\s:,–-]+/, '')
		.replace(/^\((.*)\)$/, '$1');
	return rest || name;
}

/** "Volume 3", "Volumes 3 and 4". */
export function volumesNamed(volumes: number[]): string {
	return `${volumes.length > 1 ? 'Volumes' : 'Volume'} ${numbers(volumes)}`;
}

/** Whether a book is a volume that can be ticked: one of the count (never a
 *  volume 0, or one between two), its chapters known or its set by hand. */
export function tickable(book: Volume, byHand = false): boolean {
	const place = book.position;
	return place !== null && Number.isInteger(place) && place > 0 && (byHand || !!book.chapters);
}

/** Where a reader is in a manga: its chapter, its volume, or all of it. */
export interface ReadTo {
	chapter: number;
	volume?: VolumeAt;
	completed: boolean;
}

/**
 * Whether a volume is read: the whole manga is, or its last chapter, or,
 * ticked by hand, it is no further than the furthest one ticked.
 */
export function volumeRead(book: Volume, at: ReadTo, byHand = false): boolean {
	if (!tickable(book, byHand)) return false;
	if (at.completed) return true;
	if (byHand) return !!at.volume?.by_hand && (book.position ?? 0) <= at.volume.number;
	return !!book.chapters && at.chapter >= book.chapters[1];
}

/** Where someone is in a printing they follow: "Perfect Edition", 3 of 9. */
export interface PrintingPlace {
	name: string;
	read: number;
	of: number;
	/** The volume that comes next, and what marks it read. */
	next: number | null;
	press: (() => Promise<void>) | null;
}
