/**
 * The wordmark as outlines, read from the bundled font brand.json names, so
 * the logo files and the share picture need no font where they are shown.
 *
 * opentype.js trips over some of these fonts' contextual substitutions, and
 * a wordmark needs none, so glyphs are placed one by one: advance, kerning
 * and the brand's tracking.
 */
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import opentype from 'opentype.js';

const here = dirname(fileURLToPath(import.meta.url));
const require = createRequire(import.meta.url);

export const BRAND = JSON.parse(readFileSync(join(here, '..', '..', 'brand.json'), 'utf8'));

/** One face of one of brand.json's fonts, at a weight its package ships. */
export function loadFont(id = BRAND.wordmark, weight = BRAND.fonts[id].weight) {
	const pkg = BRAND.fonts[id].package;
	const base = pkg.split('/').pop();
	const file = join(
		dirname(require.resolve(`${pkg}/package.json`)),
		'files',
		`${base}-latin-${weight}-normal.woff`
	);
	const bytes = readFileSync(file);
	return opentype.parse(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength));
}

/**
 * `text` set at `size`, its baseline at (x, y). Returns the path commands
 * and the advance, so a caller can place the next run after it.
 */
export function setText(font, text, { x = 0, y = 0, size, tracking = 0 }) {
	const scale = size / font.unitsPerEm;
	const commands = [];
	let pen = x;
	let prev = null;
	for (const ch of text) {
		const glyph = font.charToGlyph(ch);
		if (prev) pen += font.getKerningValue(prev, glyph) * scale;
		commands.push(...glyph.getPath(pen, y, size).commands);
		pen += glyph.advanceWidth * scale + tracking * size;
		prev = glyph;
	}
	// The last letter carries no tracking after it.
	return { commands, width: pen - x - (text ? tracking * size : 0) };
}

/** SVG path data, rounded to a hundredth. */
export function pathData(commands) {
	const n = (v) => Math.round(v * 100) / 100;
	return commands
		.map((c) => {
			switch (c.type) {
				case 'M':
				case 'L':
					return `${c.type}${n(c.x)} ${n(c.y)}`;
				case 'Q':
					return `Q${n(c.x1)} ${n(c.y1)} ${n(c.x)} ${n(c.y)}`;
				case 'C':
					return `C${n(c.x1)} ${n(c.y1)} ${n(c.x2)} ${n(c.y2)} ${n(c.x)} ${n(c.y)}`;
				default:
					return 'Z';
			}
		})
		.join('');
}

/** Closed polygons from path commands, curves cut into short lines. */
export function polygons(commands, steps = 12) {
	const out = [];
	let poly = null;
	let at = [0, 0];
	for (const c of commands) {
		if (c.type === 'M') {
			if (poly && poly.length > 2) out.push(poly);
			poly = [[c.x, c.y]];
		} else if (c.type === 'L') {
			poly.push([c.x, c.y]);
		} else if (c.type === 'Q') {
			for (let i = 1; i <= steps; i++) {
				const t = i / steps;
				const u = 1 - t;
				poly.push([
					u * u * at[0] + 2 * u * t * c.x1 + t * t * c.x,
					u * u * at[1] + 2 * u * t * c.y1 + t * t * c.y
				]);
			}
		} else if (c.type === 'C') {
			for (let i = 1; i <= steps; i++) {
				const t = i / steps;
				const u = 1 - t;
				poly.push([
					u * u * u * at[0] + 3 * u * u * t * c.x1 + 3 * u * t * t * c.x2 + t * t * t * c.x,
					u * u * u * at[1] + 3 * u * u * t * c.y1 + 3 * u * t * t * c.y2 + t * t * t * c.y
				]);
			}
		}
		if (c.type !== 'Z') at = [c.x, c.y];
	}
	if (poly && poly.length > 2) out.push(poly);
	return out;
}

/** The name split where it changes case: "Couch" + "Frog". */
export function wordParts(name = BRAND.name) {
	const at = name.slice(1).search(/[A-Z]/);
	return at < 0 ? [name, ''] : [name.slice(0, at + 1), name.slice(at + 1)];
}

/** Words broken into lines no wider than `width`. */
export function wrap(font, text, { size, tracking = 0, width }) {
	const lines = [];
	let line = '';
	for (const word of text.split(' ')) {
		const next = line ? `${line} ${word}` : word;
		if (line && setText(font, next, { size, tracking }).width > width) {
			lines.push(line);
			line = word;
		} else {
			line = next;
		}
	}
	if (line) lines.push(line);
	return lines;
}
