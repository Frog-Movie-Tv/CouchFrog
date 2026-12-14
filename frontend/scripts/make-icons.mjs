/**
 * Generates every piece of the brand's identity from the shared mascot
 * geometry and brand.json: SVG logos (mark, and mark with wordmark), the
 * favicons, PNG PWA icons, the Apple touch icon, the share picture and a
 * per-variant web manifest.
 *
 * Run with `npm run icons` after changing anything in mascots.mjs. Nothing is
 * hand-drawn and no binary is committed that cannot be rebuilt.
 *
 * The PNG writer is deliberately dependency-free: a small analytic rasteriser
 * with 4x4 supersampling, then a hand-rolled PNG encoder.
 */
import { deflateSync } from 'node:zlib';
import { mkdirSync, readFileSync, writeFileSync, rmSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { POND, VARIANTS, VARIANT_IDS, toSvg } from './mascots.mjs';
import { BRAND, loadFont, pathData, polygons, setText, wordParts, wrap } from './wordmark.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const staticDir = join(here, '..', 'static');
const mascotDir = join(staticDir, 'mascots');

/** Pond background, matching --bg of the Pond theme. */
const POND_BG = BRAND.colours.pond;
const GRID = 64;

// ---------------------------------------------------------------- raster ---

const SS = 4; // supersampling factor per axis

function inEllipse(x, y, s) {
	const dx = (x - s.cx) / s.rx;
	const dy = (y - s.cy) / s.ry;
	return dx * dx + dy * dy <= 1;
}

function inCircle(x, y, s) {
	const dx = x - s.cx;
	const dy = y - s.cy;
	return dx * dx + dy * dy <= s.r * s.r;
}

function inRoundedRect(x, y, s) {
	const r = Math.min(s.r ?? 0, s.w / 2, s.h / 2);
	if (x < s.x || x > s.x + s.w || y < s.y || y > s.y + s.h) return false;
	const cx = Math.min(Math.max(x, s.x + r), s.x + s.w - r);
	const cy = Math.min(Math.max(y, s.y + r), s.y + s.h - r);
	const dx = x - cx;
	const dy = y - cy;
	return dx * dx + dy * dy <= r * r;
}

function distanceToSegment(px, py, [x0, y0], [x1, y1]) {
	const dx = x1 - x0;
	const dy = y1 - y0;
	const lenSq = dx * dx + dy * dy;
	const t = lenSq === 0 ? 0 : Math.max(0, Math.min(1, ((px - x0) * dx + (py - y0) * dy) / lenSq));
	const qx = x0 + t * dx;
	const qy = y0 + t * dy;
	return Math.hypot(px - qx, py - qy);
}

function inStroke(x, y, s) {
	const half = s.width / 2;
	for (let i = 0; i < s.points.length - 1; i++) {
		if (distanceToSegment(x, y, s.points[i], s.points[i + 1]) <= half) return true;
	}
	return false;
}

function hits(x, y, shape) {
	switch (shape.type) {
		case 'ellipse':
			return inEllipse(x, y, shape);
		case 'circle':
			return inCircle(x, y, shape);
		case 'rect':
			return inRoundedRect(x, y, shape);
		case 'stroke':
			return inStroke(x, y, shape);
		case 'path':
			return inPath(x, y, shape);
		default:
			return false;
	}
}

function bounds(shape) {
	switch (shape.type) {
		case 'ellipse':
			return [shape.cx - shape.rx, shape.cy - shape.ry, shape.cx + shape.rx, shape.cy + shape.ry];
		case 'circle':
			return [shape.cx - shape.r, shape.cy - shape.r, shape.cx + shape.r, shape.cy + shape.r];
		case 'rect':
			return [shape.x, shape.y, shape.x + shape.w, shape.y + shape.h];
		case 'path': {
			const pts = pathPolys(shape).flat();
			const xs = pts.map((p) => p[0]);
			const ys = pts.map((p) => p[1]);
			return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
		}
		case 'stroke': {
			const xs = shape.points.map((p) => p[0]);
			const ys = shape.points.map((p) => p[1]);
			const pad = shape.width / 2 + 1;
			return [
				Math.min(...xs) - pad,
				Math.min(...ys) - pad,
				Math.max(...xs) + pad,
				Math.max(...ys) + pad
			];
		}
		default:
			return [0, 0, 0, 0];
	}
}

/** A path's outline as polygons on the grid, worked out once per shape. */
const POLYS = new WeakMap();
function pathPolys(shape) {
	if (!POLYS.has(shape)) {
		const commands = shape.d.map(([type, ...n]) =>
			type === 'C'
				? { type, x1: n[0], y1: n[1], x2: n[2], y2: n[3], x: n[4], y: n[5] }
				: type === 'Z'
					? { type }
					: { type, x: n[0], y: n[1] }
		);
		POLYS.set(shape, polygons(commands, 24));
	}
	return POLYS.get(shape);
}

/** Inside by the nonzero rule. */
function inPath(x, y, shape) {
	let winding = 0;
	for (const poly of pathPolys(shape)) {
		for (let i = 0; i < poly.length; i++) {
			const [x0, y0] = poly[i];
			const [x1, y1] = poly[(i + 1) % poly.length];
			if (y0 <= y ? y1 > y : y1 <= y) {
				const at = x0 + ((y - y0) / (y1 - y0)) * (x1 - x0);
				if (at > x) winding += y1 > y0 ? 1 : -1;
			}
		}
	}
	return winding !== 0;
}

/** A fill's colour and opacity at a point on the grid: flat or a gradient. */
function colourAt(fill, gx, gy) {
	if (typeof fill === 'string') return [...parseHex(fill), 1];
	let t;
	if (fill.type === 'linear') {
		const dx = fill.x2 - fill.x1;
		const dy = fill.y2 - fill.y1;
		t = ((gx - fill.x1) * dx + (gy - fill.y1) * dy) / (dx * dx + dy * dy);
	} else {
		t = Math.hypot(gx - fill.cx, gy - fill.cy) / fill.r;
	}
	t = Math.min(1, Math.max(0, t));
	const stops = fill.stops;
	let i = 0;
	while (i < stops.length - 2 && t > stops[i + 1][0]) i++;
	const [o0, c0, a0 = 1] = stops[i];
	const [o1, c1, a1 = 1] = stops[i + 1];
	const k = o1 === o0 ? 0 : Math.min(1, Math.max(0, (t - o0) / (o1 - o0)));
	const p0 = parseHex(c0);
	const p1 = parseHex(c1);
	return [...p0.map((v, ch) => v + (p1[ch] - v) * k), a0 + (a1 - a0) * k];
}

function parseHex(hex) {
	const v = hex.replace('#', '');
	return [parseInt(v.slice(0, 2), 16), parseInt(v.slice(2, 4), 16), parseInt(v.slice(4, 6), 16)];
}

/**
 * Paint shapes onto an RGBA buffer.
 * `scale` maps the 64-unit grid onto pixels; `offset` shifts it.
 */
function paint(buf, size, shapes, scale, offsetX, offsetY, height = size) {
	for (const shape of shapes) {
		if (shape.type === 'path') {
			// A sample-by-sample test of a long outline is far too slow at
			// 512px, so outlines are filled a scanline at a time.
			const polys = pathPolys(shape).map((poly) =>
				poly.map(([x, y]) => [x * scale + offsetX, y * scale + offsetY])
			);
			const at = (px, py) =>
				colourAt(shape.fill, (px + 0.5 - offsetX) / scale, (py + 0.5 - offsetY) / scale);
			fillPolys(buf, size, height, polys, at, shape.opacity ?? 1);
			continue;
		}
		const [bx0, by0, bx1, by1] = bounds(shape);
		const px0 = Math.max(0, Math.floor(bx0 * scale + offsetX) - 1);
		const py0 = Math.max(0, Math.floor(by0 * scale + offsetY) - 1);
		const px1 = Math.min(size - 1, Math.ceil(bx1 * scale + offsetX) + 1);
		const py1 = Math.min(height - 1, Math.ceil(by1 * scale + offsetY) + 1);

		const fill = shape.fill ?? shape.color ?? '#000000';
		const alpha = shape.opacity ?? 1;

		for (let py = py0; py <= py1; py++) {
			for (let px = px0; px <= px1; px++) {
				let covered = 0;
				for (let sy = 0; sy < SS; sy++) {
					for (let sx = 0; sx < SS; sx++) {
						const gx = (px + (sx + 0.5) / SS - offsetX) / scale;
						const gy = (py + (sy + 0.5) / SS - offsetY) / scale;
						if (hits(gx, gy, shape)) covered++;
					}
				}
				if (!covered) continue;

				const [cr, cg, cb, ca] = colourAt(
					fill,
					(px + 0.5 - offsetX) / scale,
					(py + 0.5 - offsetY) / scale
				);
				const colour = [cr, cg, cb];
				const a = (covered / (SS * SS)) * alpha * ca;
				const i = (py * size + px) * 4;
				const dstA = buf[i + 3] / 255;
				const outA = a + dstA * (1 - a);
				for (let ch = 0; ch < 3; ch++) {
					const src = colour[ch];
					const dst = buf[i + ch];
					buf[i + ch] = Math.round((src * a + dst * dstA * (1 - a)) / (outA || 1));
				}
				buf[i + 3] = Math.round(outA * 255);
			}
		}
	}
}

function fillRounded(buf, size, hex, radius) {
	const [r, g, b] = parseHex(hex);
	for (let y = 0; y < size; y++) {
		for (let x = 0; x < size; x++) {
			let covered = 0;
			for (let sy = 0; sy < SS; sy++) {
				for (let sx = 0; sx < SS; sx++) {
					const px = x + (sx + 0.5) / SS;
					const py = y + (sy + 0.5) / SS;
					if (inRoundedRect(px, py, { x: 0, y: 0, w: size, h: size, r: radius })) covered++;
				}
			}
			if (!covered) continue;
			const i = (y * size + x) * 4;
			buf[i] = r;
			buf[i + 1] = g;
			buf[i + 2] = b;
			buf[i + 3] = Math.round((covered / (SS * SS)) * 255);
		}
	}
}

// ------------------------------------------------------------------ png ---

const CRC_TABLE = (() => {
	const table = new Int32Array(256);
	for (let n = 0; n < 256; n++) {
		let c = n;
		for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
		table[n] = c;
	}
	return table;
})();

function crc32(buf) {
	let c = -1;
	for (const byte of buf) c = CRC_TABLE[(c ^ byte) & 0xff] ^ (c >>> 8);
	return (c ^ -1) >>> 0;
}

function chunk(type, data) {
	const head = Buffer.alloc(8);
	head.writeUInt32BE(data.length, 0);
	head.write(type, 4, 'ascii');
	const crc = Buffer.alloc(4);
	crc.writeUInt32BE(crc32(Buffer.concat([head.subarray(4), data])), 0);
	return Buffer.concat([head, data, crc]);
}

function png(size, rgba, height = size) {
	const ihdr = Buffer.alloc(13);
	ihdr.writeUInt32BE(size, 0);
	ihdr.writeUInt32BE(height, 4);
	ihdr[8] = 8; // bit depth
	ihdr[9] = 6; // truecolour with alpha

	const stride = size * 4;
	const raw = Buffer.alloc((stride + 1) * height);
	for (let y = 0; y < height; y++) {
		raw[y * (stride + 1)] = 0; // filter: none
		rgba.copy(raw, y * (stride + 1) + 1, y * stride, (y + 1) * stride);
	}

	return Buffer.concat([
		Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
		chunk('IHDR', ihdr),
		chunk('IDAT', deflateSync(raw, { level: 9 })),
		chunk('IEND', Buffer.alloc(0))
	]);
}

/**
 * `maskable` fills the canvas edge to edge and shrinks the frog into Android's
 * safe zone, so any mask shape crops background rather than the face.
 */
function renderIcon(shapes, size, { maskable = false, bleed = false } = {}) {
	const buf = Buffer.alloc(size * size * 4);
	fillRounded(buf, size, POND_BG, maskable || bleed ? 0 : size * 0.22);

	// A bleed icon (Apple's) is square and gets its corners from the system.
	const inset = maskable ? 0.58 : bleed ? 0.76 : 0.84;
	const scale = (size / GRID) * inset;
	const offset = (size - GRID * scale) / 2;
	paint(buf, size, shapes, scale, offset, offset);

	return png(size, buf);
}

/**
 * Android's status-bar badge: white on transparent, nothing else. The frog's
 * dark details (pupils, mouth) become holes so it still reads as a face at
 * 24dp.
 */
function renderBadge(shapes, size) {
	const buf = Buffer.alloc(size * size * 4);
	const scale = (size / GRID) * 0.92;
	const offset = (size - GRID * scale) / 2;
	paint(buf, size, shapes, scale, offset, offset);
	for (let i = 0; i < buf.length; i += 4) {
		const lum = (0.2126 * buf[i] + 0.7152 * buf[i + 1] + 0.0722 * buf[i + 2]) / 255;
		const keep = Math.min(1, Math.max(0, (lum - 0.12) / 0.15));
		buf[i + 3] = Math.round(buf[i + 3] * keep);
		buf[i] = buf[i + 1] = buf[i + 2] = 255;
	}
	return png(size, buf);
}

// ------------------------------------------------------------- outlines ---

/**
 * Fill polygons (pixel coordinates) by the nonzero rule, one scanline per
 * sample row, with the same 4x4 supersampling as the shapes above.
 */
function fillPolys(buf, width, height, polys, hex, alpha = 1) {
	// A colour, or a function giving [r, g, b, a] for a pixel.
	const at = typeof hex === 'function' ? hex : () => [...parseHex(hex), 1];
	const edges = [];
	for (const poly of polys) {
		for (let i = 0; i < poly.length; i++) {
			const [x0, y0] = poly[i];
			const [x1, y1] = poly[(i + 1) % poly.length];
			if (y0 !== y1) edges.push(y0 < y1 ? [x0, y0, x1, y1, 1] : [x1, y1, x0, y0, -1]);
		}
	}
	if (!edges.length) return;
	const top = Math.max(0, Math.floor(Math.min(...edges.map((e) => e[1]))));
	const bottom = Math.min(height - 1, Math.ceil(Math.max(...edges.map((e) => e[3]))));
	const cover = new Float32Array(width);
	for (let py = top; py <= bottom; py++) {
		cover.fill(0);
		for (let sy = 0; sy < SS; sy++) {
			const y = py + (sy + 0.5) / SS;
			const hits = [];
			for (const [x0, y0, x1, y1, dir] of edges) {
				if (y < y0 || y >= y1) continue;
				hits.push([x0 + ((y - y0) / (y1 - y0)) * (x1 - x0), dir]);
			}
			hits.sort((a, b) => a[0] - b[0]);
			let winding = 0;
			for (let i = 0; i < hits.length - 1; i++) {
				winding += hits[i][1];
				if (!winding) continue;
				const from = hits[i][0];
				const to = hits[i + 1][0];
				const first = Math.max(0, Math.ceil(from * SS - 0.5));
				const last = Math.min(width * SS - 1, Math.floor(to * SS - 0.5));
				for (let k = first; k <= last; k++) cover[(k / SS) | 0] += 1;
			}
		}
		for (let px = 0; px < width; px++) {
			if (!cover[px]) continue;
			const [r, g, b, a] = at(px, py);
			blend(buf, (py * width + px) * 4, [r, g, b], (cover[px] / (SS * SS)) * alpha * a);
		}
	}
}

function blend(buf, i, [r, g, b], a) {
	const dstA = buf[i + 3] / 255;
	const outA = a + dstA * (1 - a);
	const src = [r, g, b];
	for (let ch = 0; ch < 3; ch++) {
		buf[i + ch] = Math.round((src[ch] * a + buf[i + ch] * dstA * (1 - a)) / (outA || 1));
	}
	buf[i + 3] = Math.round(outA * 255);
}

/** A soft round light, strongest at its centre. */
function glow(buf, width, height, { cx, cy, r, hex, alpha }) {
	const colour = parseHex(hex);
	for (let y = Math.max(0, cy - r); y < Math.min(height, cy + r); y++) {
		for (let x = Math.max(0, cx - r); x < Math.min(width, cx + r); x++) {
			const d = Math.hypot(x - cx, y - cy) / r;
			if (d < 1) blend(buf, (y * width + x) * 4, colour, alpha * (1 - d) * (1 - d));
		}
	}
}

/** The two colours of the wordmark on a dark or a light ground. */
function inks(ground) {
	const c = BRAND.colours;
	const text = ground === 'dark' ? c.cream : '#10231a';
	const frog = ground === 'dark' ? c.frog : c.frogDeep;
	return BRAND.wordmarkTone === 'one' ? [text, text] : [text, frog];
}

/** The wordmark as two runs of outlines, set from `x` on `baseline`. */
function wordRuns(size, x, baseline) {
	const spec = BRAND.fonts[BRAND.wordmark];
	const font = loadFont();
	const [first, second] = wordParts();
	const a = setText(font, first, { x, y: baseline, size, tracking: spec.tracking });
	const b = setText(font, second, {
		x: x + a.width + spec.tracking * size,
		y: baseline,
		size,
		tracking: spec.tracking
	});
	return {
		runs: [a.commands, b.commands],
		width: a.width + (second ? spec.tracking * size + b.width : 0)
	};
}

/**
 * The share picture shown when a link is posted: 1200x630, the mark, the
 * wordmark and the tagline, all from outlines.
 */
function renderShare() {
	const W = 1200;
	const H = 630;
	const buf = Buffer.alloc(W * H * 4);
	const [r, g, b] = parseHex(POND_BG);
	for (let i = 0; i < buf.length; i += 4) {
		buf[i] = r;
		buf[i + 1] = g;
		buf[i + 2] = b;
		buf[i + 3] = 255;
	}
	glow(buf, W, H, { cx: 160, cy: 60, r: 620, hex: '#2c8a83', alpha: 0.45 });
	glow(buf, W, H, { cx: 1120, cy: 600, r: 560, hex: BRAND.colours.frog, alpha: 0.22 });

	const mark = VARIANTS.classic.build(POND);
	const markSize = 250;
	paint(buf, W, mark, markSize / GRID, 96, (H - markSize) / 2 - 6, H);

	const x = 400;
	const word = wordRuns(112, x, 300);
	const [ink, frog] = inks('dark');
	fillPolys(buf, W, H, polygons(word.runs[0]), ink);
	fillPolys(buf, W, H, polygons(word.runs[1]), frog);

	const body = loadFont(BRAND.wordmark, 500);
	const lines = wrap(body, BRAND.tagline, { size: 38, width: W - x - 80 });
	lines.forEach((line, i) => {
		const run = setText(body, line, { x: x + 4, y: 382 + i * 52, size: 38 });
		fillPolys(buf, W, H, polygons(run.commands), '#c9d8cd');
	});
	return png(W, buf, H);
}

/** PNGs packed into one .ico, which every browser still asks for. */
function ico(images) {
	const head = Buffer.alloc(6 + images.length * 16);
	head.writeUInt16LE(0, 0);
	head.writeUInt16LE(1, 2);
	head.writeUInt16LE(images.length, 4);
	let offset = head.length;
	images.forEach(({ size, data }, i) => {
		const at = 6 + i * 16;
		head[at] = size >= 256 ? 0 : size;
		head[at + 1] = size >= 256 ? 0 : size;
		head.writeUInt16LE(1, at + 4);
		head.writeUInt16LE(32, at + 6);
		head.writeUInt32LE(data.length, at + 8);
		head.writeUInt32LE(offset, at + 12);
		offset += data.length;
	});
	return Buffer.concat([head, ...images.map((i) => i.data)]);
}

// ----------------------------------------------------------------- emit ---

rmSync(mascotDir, { recursive: true, force: true });
mkdirSync(mascotDir, { recursive: true });
mkdirSync(staticDir, { recursive: true });

const written = [];
function emit(path, data) {
	writeFileSync(path, data);
	written.push(path.replace(staticDir, 'static'));
}

for (const id of VARIANT_IDS) {
	const shapes = VARIANTS[id].build(POND);

	// Transparent SVG for the in-app logo and the favicon.
	emit(join(mascotDir, `${id}.svg`), toSvg(shapes));
	// Badged SVG, for anywhere that needs its own backdrop.
	emit(join(mascotDir, `${id}-badge.svg`), toSvg(shapes, { background: POND_BG }));

	emit(join(mascotDir, `${id}-192.png`), renderIcon(shapes, 192));
	emit(join(mascotDir, `${id}-512.png`), renderIcon(shapes, 512));
	emit(join(mascotDir, `${id}-maskable-512.png`), renderIcon(shapes, 512, { maskable: true }));

	emit(
		join(staticDir, `manifest-${id}.webmanifest`),
		Buffer.from(JSON.stringify(manifest(id), null, '\t') + '\n')
	);
}

// The defaults the app ships with, so nothing depends on a chosen variant.
const classic = VARIANTS.classic.build(POND);
emit(join(staticDir, 'icon.svg'), toSvg(classic));
emit(join(staticDir, 'icon-192.png'), renderIcon(classic, 192));
emit(join(staticDir, 'icon-512.png'), renderIcon(classic, 512));
emit(join(staticDir, 'icon-maskable-512.png'), renderIcon(classic, 512, { maskable: true }));
emit(join(staticDir, 'icon-mono.svg'), toSvg(classic, { monochrome: 'currentColor' }));
emit(join(staticDir, 'badge-96.png'), renderBadge(classic, 96));
emit(
	join(staticDir, 'manifest.webmanifest'),
	Buffer.from(JSON.stringify(manifest('classic'), null, '\t') + '\n')
);
emit(join(staticDir, 'logo.svg'), Buffer.from(logo('dark')));
emit(join(staticDir, 'logo-light.svg'), Buffer.from(logo('light')));
emit(join(staticDir, 'logo-mark.svg'), toSvg(classic));

// The status page and the API guide, which Caddy serves on names of their
// own, wear the same mark and logo.
const sitesDir = join(here, '..', '..', 'deploy', 'sites');
for (const [name, data] of [
	['icon.svg', toSvg(classic)],
	['logo.svg', Buffer.from(logo('dark'))]
]) {
	writeFileSync(join(sitesDir, name), data);
	written.push(`deploy/sites/${name}`);
}

// Favicons: the SVG above for browsers that take one, these for the rest.
const fav16 = renderIcon(classic, 16);
const fav32 = renderIcon(classic, 32);
emit(join(staticDir, 'favicon-16.png'), fav16);
emit(join(staticDir, 'favicon-32.png'), fav32);
emit(
	join(staticDir, 'favicon.ico'),
	ico([
		{ size: 16, data: fav16 },
		{ size: 32, data: fav32 }
	])
);
emit(join(staticDir, 'apple-touch-icon.png'), renderIcon(classic, 180, { bleed: true }));
emit(join(staticDir, 'og.png'), renderShare());

// The browser extension's toolbar and store icons, the same mark.
const extensionIcons = join(here, '..', '..', 'extension', 'public', 'icon');
for (const size of [16, 32, 48, 96, 128]) {
	writeFileSync(join(extensionIcons, `${size}.png`), renderIcon(classic, size));
	written.push(`extension/public/icon/${size}.png`);
}

// And the logo its popup and settings open with, the wordmark's letters as
// outlines, for dark and light screens (extension/src/lib/Logo.svelte), and
// the mascot alone (Pip.svelte).
const extensionPublic = join(here, '..', '..', 'extension', 'public');
for (const [name, data] of [
	['logo.svg', Buffer.from(logo('dark'))],
	['logo-light.svg', Buffer.from(logo('light'))],
	['mark.svg', toSvg(classic)]
]) {
	writeFileSync(join(extensionPublic, name), data);
	written.push(`extension/public/${name}`);
}

// The mark inside the server's emails, sent with each one so it shows
// without loading anything (backend/src/mail.rs).
const backendAssets = join(here, '..', '..', 'backend', 'assets');
mkdirSync(backendAssets, { recursive: true });
writeFileSync(join(backendAssets, 'mail-mark.png'), renderIcon(classic, 96));
written.push('backend/assets/mail-mark.png');

function manifest(id) {
	const prefix = id === 'classic' ? '' : `mascots/${id}-`;
	const icon = (file) => `/${prefix}${id === 'classic' ? '' : ''}${file}`;
	const base = id === 'classic' ? '/icon-' : `/mascots/${id}-`;
	void icon;
	void prefix;

	return {
		name: BRAND.name,
		short_name: BRAND.name,
		description: BRAND.description,
		id: '/',
		start_url: '/',
		scope: '/',
		display: 'standalone',
		orientation: 'portrait-primary',
		background_color: POND_BG,
		theme_color: POND_BG,
		categories: ['entertainment', 'utilities'],
		icons: [
			{ src: `${base}192.png`, sizes: '192x192', type: 'image/png' },
			{ src: `${base}512.png`, sizes: '512x512', type: 'image/png' },
			{ src: `${base}maskable-512.png`, sizes: '512x512', type: 'image/png', purpose: 'maskable' }
		],
		shortcuts: [
			{ name: 'Search', url: '/search' },
			{ name: 'Library', url: '/library' }
		]
	};
}

/**
 * The logo: the mark and the wordmark, the letters as outlines so the file
 * looks the same wherever it is opened. `ground` is what it sits on.
 */
function logo(ground) {
	const mark = toSvg(VARIANTS.classic.build(POND))
		.replace(/^<svg[^>]*>\n?/, '')
		.replace(/<\/svg>\n?$/, '')
		.trim();
	const word = wordRuns(44, 74, 47);
	const [ink, frog] = inks(ground);
	const width = Math.ceil(74 + word.width + 4);
	return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} 64" width="${width}" height="64" role="img" aria-label="${BRAND.name}">
  <g transform="translate(2 2) scale(0.94)">
    ${mark}
  </g>
  <path fill="${ink}" d="${pathData(word.runs[0])}"/>
  <path fill="${frog}" d="${pathData(word.runs[1])}"/>
</svg>
`;
}

writeAppHtml();
writeSites();

/**
 * The brand.json name in the status page, the API guide and the closed page: the
 * `application-name` their scripts read, each title's last part, the logo's
 * alt text and every `<span data-brand>`.
 */
function writeSites() {
	const esc = (v) => v.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');
	const name = esc(BRAND.name);
	for (const page of ['status', 'api', 'closed']) {
		const file = join(here, '..', '..', 'deploy', 'sites', page, 'index.html');
		const html = readFileSync(file, 'utf8');
		const next = html
			.replace(/(<meta name="application-name" content=")[^"]*(")/, `$1${name}$2`)
			.replace(/(<title>[^<]*? · )[^<]*(<\/title>)/, `$1${name}$2`)
			.replace(/(<img src="\/logo\.svg" alt=")[^"]*(")/g, `$1${name}$2`)
			.replace(/(<span data-brand>)[^<]*(<\/span>)/g, `$1${name}$2`);
		if (next !== html) {
			writeFileSync(file, next);
			written.push(`deploy/sites/${page}/index.html`);
		}
	}
}

/**
 * The page's own name, description and share card, between the brand
 * markers in app.html, so a link shared anywhere reads the brand.json name.
 */
function writeAppHtml() {
	const file = join(here, '..', 'src', 'app.html');
	const html = readFileSync(file, 'utf8');
	const esc = (v) => v.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');
	const lines = [
		`<meta name="application-name" content="${esc(BRAND.name)}" />`,
		`<meta name="apple-mobile-web-app-title" content="${esc(BRAND.name)}" />`,
		`<meta name="description" content="${esc(BRAND.description)}" />`,
		`<meta property="og:site_name" content="${esc(BRAND.name)}" />`,
		`<meta property="og:type" content="website" />`,
		`<meta property="og:title" content="${esc(BRAND.name)}" />`,
		`<meta property="og:description" content="${esc(BRAND.tagline)}" />`,
		`<meta property="og:image" content="/og.png" />`,
		`<meta property="og:image:width" content="1200" />`,
		`<meta property="og:image:height" content="630" />`,
		`<meta name="twitter:card" content="summary_large_image" />`,
		`<title>${esc(BRAND.name)}</title>`
	];
	const block = /(<!-- brand:[^>]*-->\r?\n)[\s\S]*?(\t*<!-- \/brand -->)/;
	// Keep the file's own line endings (a Windows checkout has CRLF).
	const eol = html.includes('\r\n') ? '\r\n' : '\n';
	if (!block.test(html)) throw new Error('app.html has lost its brand markers');
	const next = html.replace(
		block,
		(_, open, close) => open + lines.map((l) => `\t\t${l}${eol}`).join('') + close
	);
	if (next !== html) {
		writeFileSync(file, next);
		written.push('src/app.html');
	}
}

console.log(`wrote ${written.length} files:`);
for (const f of written) console.log('  ' + f);
