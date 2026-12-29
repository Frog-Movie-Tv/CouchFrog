/**
 * What Home's carousel holds, and in which order. Pure, for the test
 * (`tests/home-slides.test.mjs`).
 */
import type {
	AiringEntry,
	EventSummary,
	FeaturedTitle,
	HomeRecommendation,
	LibraryItem,
	UpNextEntry
} from './types';

export type Slide = { key: string; item: LibraryItem } & (
	| { kind: 'event'; event: EventSummary }
	| { kind: 'next'; entry: UpNextEntry }
	| { kind: 'soon'; entry: AiringEntry }
	| { kind: 'rec'; rec: HomeRecommendation }
	| { kind: 'featured'; rank: number }
);

/** The picture on a slide's card. */
export const posterPath = (s: Slide) => s.item.poster_path ?? s.item.backdrop_path;

/** At most this many titles go round. */
export const MAX_SLIDES = 8;

export interface Sources {
	events: EventSummary[];
	/** Films and shows you are in the middle of. */
	next: UpNextEntry[];
	/** Still to come this week, from what you follow. */
	soon: AiringEntry[];
	recommended: HomeRecommendation[];
	featured: FeaturedTitle[];
}

/**
 * One of each kind in turn, so a long list of one never pushes the others
 * out, and each title once.
 */
export function slidesOf(from: Sources): Slide[] {
	const queues: Slide[][] = [
		from.events.map((event) => ({
			kind: 'event',
			key: `event:${event.slug}`,
			item: event.title,
			event
		})),
		from.next.map((entry) => ({
			kind: 'next',
			key: `next:${entry.item.id}`,
			item: entry.item,
			entry
		})),
		from.soon.map((entry) => ({
			kind: 'soon',
			key: `soon:${entry.item.id}`,
			item: entry.item,
			entry
		})),
		from.recommended.map((rec) => ({ kind: 'rec', key: `rec:${rec.id}`, item: rec.item, rec })),
		from.featured.map((f) => ({
			kind: 'featured',
			key: `featured:${f.item.id}`,
			item: f.item,
			rank: f.rank
		}))
	];
	const seen = new Set<number>();
	const slides: Slide[] = [];
	while (slides.length < MAX_SLIDES && queues.some((q) => q.length)) {
		for (const queue of queues) {
			let slide = queue.shift();
			while (slide && seen.has(slide.item.id)) slide = queue.shift();
			if (!slide || slides.length >= MAX_SLIDES) continue;
			seen.add(slide.item.id);
			slides.push(slide);
		}
	}
	return slides;
}

/**
 * The slides after Home read itself again, in the order they already go
 * round in: a tick or an answer changes one title, and the others stay where
 * they are on screen. A new one takes the place of one that left.
 */
export function keepOrder(before: Slide[], now: Slide[]): Slide[] {
	const left = new Map(now.map((s) => [s.key, s]));
	const kept = before.map((s) => {
		const same = left.get(s.key);
		left.delete(s.key);
		return same ?? null;
	});
	const fresh = [...left.values()];
	return [...kept.map((s) => s ?? fresh.shift() ?? null), ...fresh].filter((s) => s !== null);
}
