// Writes the stylesheets the first page needs into index.html itself.
//
// The built page linked them: Home waited for five files before it could
// draw anything, and on a phone each file is a round trip (Lighthouse put
// it at 600 ms before the first paint). SvelteKit can inline styles
// (`inlineStyleThreshold`), but not into the fallback page of a
// single-page app, which is the only page this app has.
//
// Each <link> stays, switched off, exactly as SvelteKit does it for a
// rendered page: Vite looks for it by its address before loading a
// stylesheet, so nothing is fetched or applied twice.
//
// Run by `npm run build`, after `vite build`.
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

/** Where the hashed files are served from, as the built CSS has to say it. */
const ASSETS = '/_app/immutable/assets/';
const LINK = /<link href="(\/_app\/immutable\/assets\/[^"]+\.css)" rel="stylesheet">/g;

/**
 * A stylesheet's text as it reads from the page instead of from its own
 * file: a font it names beside itself (`url(./inter.woff2)`) would be
 * looked for beside the page.
 */
export function rebased(css) {
	const out = css.replace(/url\((['"]?)\.\//g, `url($1${ASSETS}`);
	const stray = out.match(/url\((?!['"]?(?:\/|data:|#|https?:))[^)]*\)/);
	if (stray) throw new Error(`inline-css: an address that would break in the page: ${stray[0]}`);
	if (/<\/style/i.test(out)) throw new Error('inline-css: a stylesheet closes a style element');
	return out;
}

/** `html` with each linked stylesheet written in; `read` gives a file's text. */
export function inlined(html, read) {
	const styles = [];
	const out = html.replace(LINK, (_, href) => {
		styles.push(rebased(read(href)));
		return `<link href="${href}" rel="stylesheet" disabled media="(max-width: 0)">`;
	});
	if (!styles.length) return { html, count: 0 };
	const first = out.indexOf('<link href="/_app/immutable/assets/');
	const block = `<style data-inlined>${styles.join('\n')}</style>\n\t\t`;
	return { html: out.slice(0, first) + block + out.slice(first), count: styles.length };
}

/**
 * `html` with one more face in its inlined styles: the text face under the
 * name `Front`, held back instead of swapped in. The heading a visitor's
 * front page arrives with (`seo.rs`, `#splash.front` in app.html) is set
 * in it, so its first drawing is already in the face the app will use.
 * Drawn first in a stand-in face, it was a different size, and the browser
 * counted the app's heading as a new, larger thing drawn seconds later.
 * Everything else keeps `swap`: only this one heading waits for its face.
 */
export function withFrontFace(html) {
	const at = html.indexOf('<style data-inlined>');
	if (at < 0) return html;
	const css = html.slice(at, html.indexOf('</style>', at));
	const families = (css.match(/--font-display:([^;}]+)/)?.[1] ?? '')
		.split(',')
		.map((name) => name.trim().replace(/^["']|["']$/g, ''));
	const faces = css.match(/@font-face\{[^}]+\}/g) ?? [];
	for (const family of families) {
		const latin = faces.find(
			(face) =>
				new RegExp(`font-family:["']?${family}["']?;`).test(face) && /-latin-(?!ext-)/.test(face)
		);
		if (!latin) continue;
		const front = latin
			.replace(/font-family:[^;]+;/, 'font-family:Front;')
			.replace(/font-display:[^;]+;/, 'font-display:block;');
		const start = at + '<style data-inlined>'.length;
		return html.slice(0, start) + front + html.slice(start);
	}
	return html;
}

/** The waiting mark as the page names it. */
const MARK = '<img src="/icon.svg" width="64" height="64" alt="" />';

/**
 * `html` with the waiting mark's picture written into it. The mark is the
 * first thing drawn, and as a file of its own it was a request the first
 * paint waited for. `svg` is the icon's text.
 */
export function marked(html, svg) {
	if (!html.includes(MARK)) return html;
	const data = `data:image/svg+xml;base64,${Buffer.from(svg).toString('base64')}`;
	return html.replace(MARK, MARK.replace('/icon.svg', data));
}

/**
 * `html` with its script preloads asked for at low priority. They are
 * still fetched while the page is read, but nothing waits for them to
 * draw the mark: at the browser's own priority they counted as holding
 * the first paint back (Lighthouse's phone profile put it at 2.7 s, and
 * 1.2 s for a page without them).
 */
export function lowered(html) {
	return html.replace(
		/<link href="([^"]+)" rel="modulepreload">/g,
		'<link href="$1" rel="modulepreload" fetchpriority="low">'
	);
}

/** How the built page starts the app: its first import. */
const START = /(\n[ \t]*)(import\("[^"]+\/entry\/start\.[^"]+"\)\.then\()/;

/** What starts the app once the mark has been drawn; `boot` is the import above it. */
const AFTER_PAINT = `
					// The mark is drawn first, then the app starts. A tab opened
					// in the background draws nothing, so it starts at once.
					if (document.hidden) boot();
					else {
						let begun = false;
						const begin = () => {
							if (begun) return;
							begun = true;
							boot();
						};
						// A front page that already shows its heading waits until
						// the browser says it is on screen, a few frames later.
						const said =
							document.querySelector('#splash.front') &&
							window.PerformanceObserver?.supportedEntryTypes?.includes('paint');
						if (said) {
							new PerformanceObserver((_, seen) => {
								seen.disconnect();
								begin();
							}).observe({ type: 'paint', buffered: true });
						} else requestAnimationFrame(() => setTimeout(begin));
						document.addEventListener('visibilitychange', begin, { once: true });
						setTimeout(begin, 3000);
					}`;

/** A script's text as the page's content security policy names it. */
const hashOf = (script) => `'sha256-${createHash('sha256').update(script).digest('base64')}'`;

/**
 * `html` with the app started after the first frame instead of beside
 * it. With its scripts already there (a second visit, a fast line) the
 * app used to start before anything was drawn, and the first paint
 * waited for all of it.
 *
 * The page allows its one inline script by hash (`csp` in
 * vite.config.ts), so the hash is written again for the changed script:
 * with the old one the browser refuses to run it and the page stays on
 * its mark.
 */
export function paintFirst(html) {
	const at = html.search(START);
	if (at < 0) return html;
	const open = html.lastIndexOf('<script>', at) + '<script>'.length;
	const end = html.indexOf('</script>', at);
	const close = html.lastIndexOf('});', end);
	if (open < '<script>'.length || end < 0 || close < at) return html;
	const upTo = close + '});'.length;
	const before = html.slice(open, end);
	const after =
		html.slice(open, upTo).replace(START, '$1const boot = () =>$1\t$2') +
		AFTER_PAINT +
		html.slice(upTo, end);
	const head = html.slice(0, open);
	if (/'sha256-/.test(head) && !head.includes(hashOf(before))) {
		throw new Error('inline-css: the page allows a script by a hash that is not its own');
	}
	return head.replace(hashOf(before), hashOf(after)) + after + html.slice(end);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
	const build = new URL('../build/', import.meta.url);
	const page = new URL('index.html', build);
	const before = readFileSync(page, 'utf8');
	const { html, count } = inlined(before, (href) =>
		readFileSync(new URL(href.slice(1), build), 'utf8')
	);
	if (!count) throw new Error('inline-css: index.html links no stylesheet');
	const withMark = marked(withFrontFace(html), readFileSync(new URL('icon.svg', build), 'utf8'));
	if (withMark === html) throw new Error('inline-css: index.html has no waiting mark');
	const quiet = lowered(withMark);
	if (quiet === withMark) throw new Error('inline-css: index.html preloads no script');
	const whole = paintFirst(quiet);
	if (whole === quiet) throw new Error('inline-css: index.html does not start the app as expected');
	writeFileSync(page, whole);
	console.log(
		`inline-css: ${count} stylesheets in index.html (${Math.round(before.length / 1024)} → ${Math.round(html.length / 1024)} kB)`
	);
}
