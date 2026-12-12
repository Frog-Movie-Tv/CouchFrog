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

if (process.argv[1] === fileURLToPath(import.meta.url)) {
	const build = new URL('../build/', import.meta.url);
	const page = new URL('index.html', build);
	const before = readFileSync(page, 'utf8');
	const { html, count } = inlined(before, (href) =>
		readFileSync(new URL(href.slice(1), build), 'utf8')
	);
	if (!count) throw new Error('inline-css: index.html links no stylesheet');
	writeFileSync(page, html);
	console.log(
		`inline-css: ${count} stylesheets in index.html (${Math.round(before.length / 1024)} → ${Math.round(html.length / 1024)} kB)`
	);
}
