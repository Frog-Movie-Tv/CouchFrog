/*
 * What a title's page says about the title itself, as lines of a label and
 * what it says: when it came out, the name it was made under, where and in
 * what language, who shows it, what it cost. A line exists only when there
 * is something to say, so a page never shows an empty label.
 *
 * Plain functions over what the server sent (`tmdb::facts`), so the tests
 * run them without a page.
 */

import { prettyDate } from './day';
import type { LibraryItem, TitleFacts } from './types';

export type FactRow = [label: string, value: string];

/** A code as its English name, or the code when the browser knows none. */
export function codeName(type: 'language' | 'region', code: string): string {
	try {
		return new Intl.DisplayNames(['en'], { type }).of(code) ?? code;
	} catch {
		return code;
	}
}

/** Dollars as people say them: $165M, not 165,000,000. */
export function money(amount: number): string {
	return new Intl.NumberFormat('en', {
		style: 'currency',
		currency: 'USD',
		notation: 'compact',
		// Said outright: a currency asks for two decimals unless told, and an
		// older engine then meets the one allowed halfway and writes $165.0M.
		minimumFractionDigits: 0,
		maximumFractionDigits: 1
	}).format(amount);
}

/**
 * An ISBN-13 as it is printed on a book: 978-0593135204. Only the prefix is
 * set apart, because where the other hyphens fall depends on the publisher's
 * range, which nothing here knows.
 */
export function isbnWritten(isbn: string): string {
	return /^\d{13}$/.test(isbn) ? `${isbn.slice(0, 3)}-${isbn.slice(3)}` : isbn;
}

/** A show that will air nothing more, in TMDB's words. */
const OVER = new Set(['Ended', 'Canceled']);

type Dated = Pick<LibraryItem, 'kind' | 'release_date' | 'last_air_date' | 'tmdb_status'>;

/** When it came out, in the words its kind uses. */
export function released(item: Dated): FactRow | null {
	const first = prettyDate(item.release_date);
	if (!first) return null;
	if (item.kind === 'movie') return ['Released', first];
	// Only the year a book first came out is known, never its day.
	if (item.kind === 'book') return ['Published', (item.release_date ?? '').slice(0, 4)];
	if (item.kind === 'manga') return ['Published', first];
	// A comic runs from its first issue's year to its last.
	if (item.kind === 'comic') {
		const from = (item.release_date ?? '').slice(0, 4);
		const to = (item.last_air_date ?? '').slice(0, 4);
		return ['Published', to && to !== from ? `${from} to ${to}` : from];
	}
	const last = prettyDate(item.last_air_date);
	if (last && last !== first && OVER.has(item.tmdb_status ?? '')) {
		return ['Aired', `${first} to ${last}`];
	}
	return ['First aired', first];
}

/** How long after its release a film with nowhere to stream it reads as in cinemas. */
const CINEMA_DAYS = 120;

function daysBetween(from: string, to: string): number {
	return Math.round((Date.parse(to) - Date.parse(from)) / 86_400_000);
}

/**
 * The small chip in a title's hero: where it stands now. A film in its first
 * months with nowhere to stream it is in cinemas; a show is airing while an
 * episode is coming or one came out lately, and ended once TMDB says so.
 */
export function releaseChip(
	item: Dated,
	today: string,
	streaming: boolean,
	coming: boolean
): string | null {
	const day = item.release_date?.slice(0, 10) ?? null;
	if (item.kind === 'movie') {
		if (!day || day > today) return 'Coming soon';
		if (!streaming && daysBetween(day, today) <= CINEMA_DAYS) return 'In cinemas';
		return null;
	}
	if (item.kind !== 'tv') return null;
	if (OVER.has(item.tmdb_status ?? '')) return 'Ended';
	if (!day || day > today) return 'Coming soon';
	const last = item.last_air_date?.slice(0, 10);
	if (coming || (last && daysBetween(last, today) <= 14)) return 'Airing';
	return null;
}

/** What Where to watch says when no service has the title where you are. */
export function nowhereLine(item: Dated, today: string): string {
	const day = item.release_date?.slice(0, 10) ?? null;
	if (item.kind === 'movie' && day && day <= today && daysBetween(day, today) <= CINEMA_DAYS) {
		return 'In cinemas';
	}
	return 'Not streaming yet';
}

/**
 * The page's Information, in the order it is read. `next` is the coming
 * episode already in words ("S02E05 · in 3 days"), since saying a moment
 * needs the reader's zone and clock, which live in settings.
 */
export function factRows(
	item: Dated,
	facts: TitleFacts | null | undefined,
	next: string | null = null
): FactRow[] {
	const out: FactRow[] = [];
	if (next) out.push(['Next episode', next]);
	if (facts?.original_name) out.push(['Original title', facts.original_name]);
	const out_on = released(item);
	if (out_on) out.push(out_on);
	if (!facts) return out;
	if (facts.season) out.push(['Premiered', facts.season]);
	if (facts.format) out.push(['Format', facts.format]);
	if (facts.source) out.push(['Source', facts.source]);
	if (facts.networks.length) {
		out.push([
			facts.networks.length === 1 ? 'Network' : 'Networks',
			facts.networks.map((n) => n.name).join(', ')
		]);
	}
	if (facts.original_language) {
		out.push(['Language', codeName('language', facts.original_language)]);
	}
	if (facts.countries.length) {
		out.push([
			facts.countries.length === 1 ? 'Country' : 'Countries',
			facts.countries.map((c) => codeName('region', c)).join(', ')
		]);
	}
	if (facts.budget) out.push(['Budget', money(facts.budget)]);
	if (facts.revenue) out.push(['Box office', money(facts.revenue)]);
	if (facts.series) {
		const at = facts.series.position;
		out.push(['Series', at ? `${facts.series.name}, book ${at}` : facts.series.name]);
	}
	if (facts.publisher) out.push(['Publisher', facts.publisher]);
	if (facts.editions) out.push(['Editions', String(facts.editions)]);
	if (facts.isbn) out.push(['ISBN', isbnWritten(facts.isbn)]);
	return out;
}

/**
 * A title's studios without its networks: TMDB often lists the channel or
 * streamer that made a show (Netflix) among its production companies too,
 * and Information already names it.
 */
export function studiosBesides<S extends { name: string }>(
	studios: S[],
	networks: { name: string }[]
): S[] {
	const plain = (name: string) => name.toLowerCase().replace(/[^a-z0-9]+/g, '');
	const nets = new Set(networks.map((n) => plain(n.name)));
	return studios.filter((s) => !nets.has(plain(s.name)));
}
