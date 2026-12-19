// A colour someone picks always reads. Run with `npm test`.
//
// A glow's colour becomes the accent: on every theme's page it must read
// as words (4.5:1) and carry words of its own (its ink, 4.5:1). A status
// label is its colour with `--status-on` on it, on every theme.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { accentFrom, contrast, inkFor, READS } from '../src/lib/accent.ts';
import { GLOWS, glowColour } from '../src/lib/glow.ts';

const here = new URL('..', import.meta.url);
const css = readFileSync(new URL('src/app.css', here), 'utf8');
const settings = readFileSync(new URL('src/lib/settings.svelte.ts', here), 'utf8');

const themes = [...settings.matchAll(/id: '([\w-]+)',[^}]*?tone: '(light|dark)'/g)].map(
	([, id, tone]) => {
		const block =
			id === 'glass'
				? css.slice(css.indexOf(':root {'))
				: css.slice(css.indexOf(`:root[data-theme='${id}']`));
		const own = (name) => block.match(new RegExp(`--${name}: (#[0-9a-f]{6})`, 'i'))?.[1];
		const root = (name) => css.match(new RegExp(`--${name}: (#[0-9a-f]{6})`, 'i'))?.[1];
		return { id, tone, bg: own('bg'), token: (name) => own(name) ?? root(name) };
	}
);

// Every hue at three lightnesses, and the far ends.
const picked = ['#000000', '#ffffff', '#808080', '#ffff00', '#00ffff', '#0000ff', '#ff0000'];
for (let hue = 0; hue < 360; hue += 30) {
	for (const light of [25, 50, 75]) {
		const c = (1 - Math.abs((2 * light) / 100 - 1)) * 0.9;
		const x = c * (1 - Math.abs(((hue / 60) % 2) - 1));
		const m = light / 100 - c / 2;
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
		picked.push(
			'#' +
				[r, g, b]
					.map((v) =>
						Math.round((v + m) * 255)
							.toString(16)
							.padStart(2, '0')
					)
					.join('')
		);
	}
}
const glows = GLOWS.map((g) => glowColour(g.id)).filter(Boolean);

test('themes are read', () => {
	assert.ok(themes.length >= 5);
	for (const t of themes) assert.match(t.bg ?? '', /^#/, `${t.id} has a page colour`);
});

test('a glow or any picked colour reads as the accent on every theme', () => {
	for (const t of themes) {
		for (const colour of [...glows, ...picked]) {
			const { accent, ink } = accentFrom(colour, t.tone, t.bg);
			assert.ok(contrast(accent, t.bg) >= READS, `${colour} on ${t.id}: ${accent} as words`);
			assert.ok(contrast(accent, ink) >= READS, `${colour} on ${t.id}: words on ${accent}`);
		}
	}
});

test('a colour that already reads is kept', () => {
	const { accent } = accentFrom('#cbc1ff', 'dark', '#05060b');
	assert.equal(accent, '#cbc1ff');
});

test('every status label reads on every theme', () => {
	for (const t of themes) {
		const on = t.token('status-on');
		for (const s of ['watching', 'completed', 'planned', 'paused', 'dropped']) {
			const colour = t.token(`status-${s}`);
			assert.ok(contrast(colour, on) >= READS, `${s} on ${t.id}: ${on} on ${colour}`);
		}
	}
});

test('a recoloured status gets the ink that reads best', () => {
	for (const colour of picked) {
		const ink = inkFor(colour);
		const other = ink === '#ffffff' ? '#0b0b10' : '#ffffff';
		assert.ok(contrast(colour, ink) >= contrast(colour, other));
	}
});
