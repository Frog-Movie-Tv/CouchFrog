/**
 * Where the cards of Home's carousel stand: straight, side by side on one
 * line, the middle one a little larger. Pure numbers, for the drawing
 * (`carousel-gl.ts`), the pointer and the test (`tests/carousel.test.mjs`).
 */

/** A card is a poster: this much taller than it is wide. */
export const TALL = 1.5;
/** From one card's middle to the next, in cards. */
export const GAP = 1.13;
/** How much of the hero's room a card may take: the middle one is larger. */
const ROOM = 1.12;

export type Point = [number, number];

const clamp = (v: number, low: number, high: number) => Math.min(high, Math.max(low, v));

/** The middle card is a tenth larger, and its neighbours a little. */
const grow = (d: number) => 1 + 0.1 * Math.exp(-(d * d * 1.7));

/**
 * A point of a card, from the middle of the strip. `d` is how many cards the
 * card is from the middle, `sx` and `sy` run from -0.5 to 0.5 over it (its
 * width and its height), and `card` is its width.
 */
export function cardPoint(d: number, sx: number, sy: number, card: number): Point {
	const size = card * grow(d);
	return [d * card * GAP + sx * size, sy * size * TALL];
}

/** How wide a card is in a hero this wide, with this much height for it. */
export const cardWidth = (wide: number, room: number) =>
	Math.max(1, Math.min(clamp(wide * 0.2, 180, 380), room / ROOM / TALL));

/** A place on the strip, which is a ring of `count` cards. */
export const wrap = (at: number, count: number) => ((at % count) + count) % count;

/** From the place in the middle to a card, the shortest way round. */
export const away = (card: number, at: number, count: number) =>
	wrap(card - at + count / 2, count) - count / 2;

/**
 * The cards in view: which one, and how far from the middle. A wide screen
 * holds more places than there are titles, so the ring goes round again,
 * except for a title that is alone.
 */
export function inView(at: number, count: number, card: number, wide: number): [number, number][] {
	if (count === 1) return [[0, -at]];
	const half = wide / 2;
	const out: [number, number][] = [];
	for (let k = -8; k <= 8; k++) {
		const place = Math.round(at) + k;
		const d = place - at;
		if (Math.abs(d) * card * GAP < half + card) out.push([wrap(place, count), d]);
	}
	return out;
}

/** Whether a point, from the middle of the strip, lies on the card at `d`. */
export function onCard(x: number, y: number, d: number, card: number): boolean {
	const [right, foot] = cardPoint(d, 0.5, 0.5, card);
	return Math.abs(x - d * card * GAP) <= right - d * card * GAP && Math.abs(y) <= foot;
}

/** How fast the strip drifts by itself, in cards a second: about eight
 *  seconds a title, slowest with a title in the middle. */
export const drift = (at: number) => 0.144 * (0.5 + Math.sin(Math.PI * (at - Math.floor(at))) ** 2);

// --- the opening -----------------------------------------------------------

/** The opening's parts, in seconds: the covers rise in an arch, wait, and
 *  swing down into the strip. */
export const OPENING = { rise: 1.25, wait: 0.35, land: 1.15 };
export const OPENING_S = OPENING.rise + OPENING.wait + OPENING.land;

/** The arch's radius, and the height of its middle, on a screen this size. */
export const archRadius = (wide: number, tall: number) => Math.min(wide * 0.4, tall * 0.52);

/** The same point of a card while it stands on the arch, from the hero's
 *  top left corner, `t` seconds into the opening. */
export function archPoint(
	d: number,
	sx: number,
	sy: number,
	t: number,
	wide: number,
	tall: number
): Point {
	const r = archRadius(wide, tall);
	const size = Math.min(r * 0.32, 140);
	const turn = (1 - clamp(t / OPENING.rise, 0, 1)) ** 3;
	const a = (((d + 0.5) * 23 - turn * 60) * Math.PI) / 180;
	const pop = clamp((t - (d + 4) * 0.09) / 0.45, 0, 1);
	const k = size * (1 - (1 - pop) ** 3);
	return [
		wide / 2 + Math.sin(a) * r + (sx * Math.cos(a) - sy * TALL * Math.sin(a)) * k,
		tall * 0.5 + r * 0.45 - Math.cos(a) * r + (sx * Math.sin(a) + sy * TALL * Math.cos(a)) * k
	];
}

/** How far a card has come down from the arch, 0 to 1. */
export function landed(d: number, t: number): number {
	const start = OPENING.rise + OPENING.wait + Math.abs(d) * 0.05;
	const p = clamp((t - start) / (OPENING.land - 0.2), 0, 1);
	return p < 0.5 ? 4 * p ** 3 : 1 - (2 - 2 * p) ** 3 / 2;
}
