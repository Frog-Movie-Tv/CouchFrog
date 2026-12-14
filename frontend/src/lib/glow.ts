/*
 * The light behind the page. Every theme has three glows of its own
 * (`--room-1` to `-3` in app.css); a glow chosen in Appearance puts three of
 * one colour family there instead, on any theme, so the page can be tinted
 * without a theme of its own. Pure, so it is tested with node --test.
 */

export type Glow =
	| 'theme'
	| 'blue'
	| 'violet'
	| 'pink'
	| 'red'
	| 'orange'
	| 'gold'
	| 'green'
	| 'teal'
	| 'off'
	/** One colour chosen in Appearance (`glowColour`), and two beside it. */
	| 'custom';

type Rgb = [number, number, number];

/** Each glow as three related colours: the main light, and one to each side. */
export const GLOWS: { id: Glow; label: string; colours: [Rgb, Rgb, Rgb] | null }[] = [
	{ id: 'theme', label: 'The theme’s own', colours: null },
	{
		id: 'blue',
		label: 'Blue',
		colours: [
			[64, 120, 255],
			[90, 170, 255],
			[110, 90, 255]
		]
	},
	{
		id: 'violet',
		label: 'Violet',
		colours: [
			[140, 90, 255],
			[190, 100, 255],
			[90, 110, 255]
		]
	},
	{
		id: 'pink',
		label: 'Pink',
		colours: [
			[255, 90, 180],
			[220, 110, 255],
			[255, 140, 160]
		]
	},
	{
		id: 'red',
		label: 'Red',
		colours: [
			[255, 70, 80],
			[255, 120, 70],
			[220, 60, 140]
		]
	},
	{
		id: 'orange',
		label: 'Orange',
		colours: [
			[255, 140, 50],
			[255, 190, 70],
			[255, 90, 80]
		]
	},
	{
		id: 'gold',
		label: 'Gold',
		colours: [
			[255, 200, 60],
			[240, 230, 110],
			[255, 150, 60]
		]
	},
	{
		id: 'green',
		label: 'Green',
		colours: [
			[80, 210, 110],
			[150, 220, 90],
			[40, 190, 160]
		]
	},
	{
		id: 'teal',
		label: 'Teal',
		colours: [
			[40, 200, 190],
			[60, 170, 255],
			[80, 220, 140]
		]
	},
	{ id: 'off', label: 'No glow', colours: null }
];

/** How strongly each of the three shows: a light page needs more to show at all. */
const STRENGTH = { dark: [0.4, 0.3, 0.22], light: [0.5, 0.42, 0.36] } as const;

export function isGlow(value: unknown): value is Glow {
	return value === 'custom' || GLOWS.some((g) => g.id === value);
}

/** A colour as `#rrggbb`, or null. */
export function hex(value: unknown): string | null {
	return typeof value === 'string' && /^#[0-9a-f]{6}$/i.test(value) ? value.toLowerCase() : null;
}

/**
 * A chosen colour as a glow's three: itself, and its hue turned a little
 * each way, as the ready-made glows are drawn.
 */
export function family(colour: string): [Rgb, Rgb, Rgb] | null {
	const value = hex(colour);
	if (!value) return null;
	const [r, g, b] = [1, 3, 5].map((i) => parseInt(value.slice(i, i + 2), 16) / 255);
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
	const turned = (by: number): Rgb => {
		const h = (((hue + by) % 360) + 360) % 360;
		const c = (1 - Math.abs(2 * light - 1)) * sat;
		const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
		const m = light - c / 2;
		const [r1, g1, b1] =
			h < 60
				? [c, x, 0]
				: h < 120
					? [x, c, 0]
					: h < 180
						? [0, c, x]
						: h < 240
							? [0, x, c]
							: h < 300
								? [x, 0, c]
								: [c, 0, x];
		return [r1, g1, b1].map((v) => Math.round((v + m) * 255)) as Rgb;
	};
	return [turned(0), turned(28), turned(-28)];
}

function coloursOf(glow: Glow | undefined, custom?: string): [Rgb, Rgb, Rgb] | null {
	if (glow === 'custom') return custom ? family(custom) : null;
	return GLOWS.find((g) => g.id === glow)?.colours ?? null;
}

/**
 * The three glows to draw, or null for the theme's own. "No glow" is three
 * transparent ones: the page's own colour, as AMOLED had it.
 */
export function rooms(
	glow: Glow | undefined,
	tone: 'dark' | 'light',
	custom?: string
): string[] | null {
	if (glow === 'off') return ['transparent', 'transparent', 'transparent'];
	const colours = coloursOf(glow, custom);
	if (!colours) return null;
	return colours.map(([r, g, b], i) => `rgba(${r}, ${g}, ${b}, ${STRENGTH[tone][i]})`);
}

/** A swatch for a glow: its three colours as they lie on the page. */
export function swatch(glow: Glow, custom?: string): string | null {
	const colours = coloursOf(glow, custom);
	if (!colours) return null;
	const [a, b, c] = colours.map(([r, g, bl]) => `rgb(${r} ${g} ${bl})`);
	return `radial-gradient(circle at 25% 20%, ${a}, transparent 70%), radial-gradient(circle at 85% 30%, ${b}, transparent 65%), radial-gradient(circle at 60% 100%, ${c}, transparent 70%), #111`;
}

/**
 * Themes Frog no longer has, and where each one's people go: Dark (charcoal)
 * to Glass and Light (paper) to Glass Light, their nearest; AMOLED to Glass
 * with its glow off, so it stays as dark as it was. Pond is a theme again,
 * of its own.
 */
const MOVED: Record<string, { theme: string; glow?: Glow }> = {
	dark: { theme: 'glass' },
	light: { theme: 'glass-light' },
	'pond-light': { theme: 'glass-light' },
	amoled: { theme: 'glass', glow: 'off' }
};

/** Saved settings with a retired theme moved to its nearest; anything else as it was. */
export function moveTheme<T extends { theme?: unknown; glow?: unknown }>(saved: T): T {
	const moved = typeof saved.theme === 'string' ? MOVED[saved.theme] : undefined;
	if (!moved) return saved;
	const out = { ...saved, theme: moved.theme };
	if (moved.glow && !isGlow(saved.glow)) out.glow = moved.glow;
	return out;
}

/** The default frost, 0 to 100 (Settings → Appearance → Frost). */
/** How see-through a pane is, 0 (the theme's own glass) to 100. */
export const CLEAR = 0;

/** The fine grain that makes a pane or bar acrylic. A light page takes dark
 *  specks and a little less of them. */
export function acrylic(tone: 'dark' | 'light'): string {
	const alpha = tone === 'dark' ? '0.124' : '0.090';
	const ink = tone === 'dark' ? 1 : 0;
	const svg =
		`<svg xmlns='http://www.w3.org/2000/svg' width='160' height='160'>` +
		`<filter id='g'><feTurbulence type='fractalNoise' baseFrequency='.85' numOctaves='3' stitchTiles='stitch'/>` +
		`<feColorMatrix values='0 0 0 0 ${ink} 0 0 0 0 ${ink} 0 0 0 0 ${ink} 0 0 0 ${alpha} 0'/></filter>` +
		`<rect width='100%' height='100%' filter='url(#g)'/></svg>`;
	return `url("data:image/svg+xml,${encodeURIComponent(svg).replace(/'/g, '%27')}")`;
}

/**
 * A pane's colour made clearer: at 0 the theme's own, at 100 a quarter as
 * opaque, mixed with nothing so only its alpha falls. Null leaves the
 * theme's colour alone.
 */
export function clearer(base: string, clear: number): string | null {
	const t = Math.min(100, Math.max(0, Number.isFinite(clear) ? clear : CLEAR)) / 100;
	if (t === 0 || !base.trim()) return null;
	return `color-mix(in srgb, ${base.trim()} ${Math.round(100 - 75 * t)}%, transparent)`;
}
