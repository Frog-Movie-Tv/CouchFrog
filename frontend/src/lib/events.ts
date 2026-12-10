/**
 * The words and numbers of an event: the countdown, the label over the
 * title, the line on the Events list, and whether the confetti should play.
 * Pure, so the hero, the pages and the tests agree (`tests/events.test.mjs`).
 */

import type { EventSummary } from './types';

export interface ClockParts {
	days: number;
	hours: number;
	minutes: number;
	seconds: number;
}

/** What is left until a moment, never below zero. */
export function clockParts(ms: number): ClockParts {
	const total = Math.max(0, Math.floor(ms / 1000));
	return {
		days: Math.floor(total / 86_400),
		hours: Math.floor((total % 86_400) / 3600),
		minutes: Math.floor((total % 3600) / 60),
		seconds: total % 60
	};
}

export const pad = (n: number) => String(n).padStart(2, '0');

/** "16 December", from the day itself, whatever the zone. */
export function eventDay(day: string): string {
	const [y, m, d] = day.split('-').map(Number);
	if (!y || !m || !d) return day;
	return new Date(y, m - 1, d).toLocaleDateString('en-GB', { day: 'numeric', month: 'long' });
}

const OPENS = { cinemas: 'In cinemas', streaming: 'Streaming', season: 'New season' } as const;

/** Where and when it opens: "In cinemas 16 December". */
export function opening(e: Pick<EventSummary, 'opens' | 'day'>): string {
	return `${OPENS[e.opens] ?? OPENS.cinemas} ${eventDay(e.day)}`;
}

/** The small line over the title. */
export function label(e: Pick<EventSummary, 'opens' | 'day'>, out: boolean): string {
	const where = OPENS[e.opens] ?? OPENS.cinemas;
	return out ? `Out now · ${where}` : `Event · ${opening(e)}`;
}

/** Whether the moment has come for this account. */
export const isOut = (e: Pick<EventSummary, 'zero'>, now: number) => now >= Date.parse(e.zero);

/** The confetti plays once per account: out, not seen, not hidden, not over. */
export function shouldCelebrate(
	e: Pick<EventSummary, 'zero' | 'seen' | 'hidden' | 'ends_at'>,
	now: number
): boolean {
	return !e.seen && !e.hidden && isOut(e, now) && now < Date.parse(e.ends_at);
}

/**
 * Which event Home shows: the one this account chose, while it is still on
 * Home, else the nearest. Events come nearest first.
 */
export function chosen<T extends Pick<EventSummary, 'slug'>>(
	events: T[],
	choice: string | null
): T | undefined {
	return events.find((e) => e.slug === choice) ?? events[0];
}

/** Days until a moment, counted the way people say it: "In 3 days". */
export function inDays(zero: string, now: number): string {
	const days = Math.ceil((Date.parse(zero) - now) / 86_400_000);
	if (days <= 0) return 'Today';
	if (days === 1) return 'Tomorrow';
	return `In ${days} days`;
}

/** The line under an event on the Events list. */
export function listLine(e: EventSummary, now: number): string {
	if (e.phase === 'scheduled')
		return `Shows on Home from ${new Date(e.shows_from).toLocaleDateString('en-GB', { day: 'numeric', month: 'long' })}`;
	if (e.phase === 'live') return `${inDays(e.zero, now)} · ${opening(e)}`;
	return `${e.phase === 'past' ? 'Opened' : 'Out since'} ${eventDay(e.day)}`;
}
