/*
 * Colours picked by someone, made to read. A glow chosen in Appearance
 * also colours the app's accent (filled buttons, rings, chips, the place
 * you are), and a status can be given any colour; either may be too dark
 * for a dark page or too light for a light one. These keep the colour's hue
 * and move only its lightness, the least they must, until the words on it
 * and the colour as words on the page both read at 4.5:1. Pure, so it is
 * tested with node --test (tests/accent.test.mjs).
 */

export type Tone = 'light' | 'dark';
type Rgb = [number, number, number];

/** What sits on a colour: near-black on a light one, white on a dark one. */
export const DARK_INK = '#0b0b10';
export const LIGHT_INK = '#ffffff';

/** The bar every pair here is held to, WCAG's for ordinary text. */
export const READS = 4.5;

const toRgb = (hex: string): Rgb =>
	[1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255) as Rgb;

const toHex = (rgb: Rgb): string =>
	'#' +
	rgb
		.map((v) =>
			Math.round(Math.min(1, Math.max(0, v)) * 255)
				.toString(16)
				.padStart(2, '0')
		)
		.join('');

export function luminance(hex: string): number {
	const [r, g, b] = toRgb(hex).map((v) =>
		v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4
	);
	return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrast(a: string, b: string): number {
	const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
	return (x + 0.05) / (y + 0.05);
}

/** The ink that reads best on a colour. */
export function inkFor(colour: string): string {
	return contrast(colour, DARK_INK) >= contrast(colour, LIGHT_INK) ? DARK_INK : LIGHT_INK;
}

function toHsl(hex: string): [number, number, number] {
	const [r, g, b] = toRgb(hex);
	const max = Math.max(r, g, b);
	const min = Math.min(r, g, b);
	const light = (max + min) / 2;
	const chroma = max - min;
	const sat = chroma === 0 ? 0 : chroma / (1 - Math.abs(2 * light - 1));
	let hue = 0;
	if (chroma) {
		if (max === r) hue = 60 * (((g - b) / chroma) % 6);
		else if (max === g) hue = 60 * ((b - r) / chroma + 2);
		else hue = 60 * ((r - g) / chroma + 4);
	}
	return [(hue + 360) % 360, sat, light];
}

function fromHsl(hue: number, sat: number, light: number): string {
	const c = (1 - Math.abs(2 * light - 1)) * sat;
	const x = c * (1 - Math.abs(((hue / 60) % 2) - 1));
	const m = light - c / 2;
	const [r, g, b] =
		hue < 60
			? [c, x, 0]
			: hue < 120
				? [x, c, 0]
				: hue < 180
					? [0, c, x]
					: hue < 240
						? [0, x, c]
						: hue < 300
							? [x, 0, c]
							: [c, 0, x];
	return toHex([r + m, g + m, b + m]);
}

/**
 * A colour picked by someone as the app's accent on a page of `bg`. On a
 * dark page it is lightened until it reads on the page and near-black reads
 * on it; on a light page darkened until it reads there and white reads on
 * it. A colour that already does is kept as it is.
 */
export function accentFrom(colour: string, tone: Tone, bg: string) {
	const ink = tone === 'dark' ? DARK_INK : LIGHT_INK;
	const fits = (c: string) => contrast(c, bg) >= READS && contrast(c, ink) >= READS;
	const [hue, sat] = toHsl(colour);
	let [, , light] = toHsl(colour);
	let accent = colour.toLowerCase();
	// Steps of half a percent: far finer than an eye tells apart.
	const step = tone === 'dark' ? 0.005 : -0.005;
	for (let i = 0; i < 200 && !fits(accent); i++) {
		light = Math.min(1, Math.max(0, light + step));
		accent = fromHsl(hue, sat, light);
	}
	return {
		accent,
		ink,
		soft: `color-mix(in srgb, ${accent} ${tone === 'light' ? 14 : 18}%, transparent)`
	};
}

export const isHex = (v: unknown): v is string =>
	typeof v === 'string' && /^#[0-9a-f]{6}$/i.test(v);
