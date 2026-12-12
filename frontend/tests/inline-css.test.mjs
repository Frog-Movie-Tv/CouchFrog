// The build writes the first page's stylesheets into index.html
// (scripts/inline-css.mjs). These hold what would break the page quietly:
// a font looked for beside the page, a stylesheet loaded a second time.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import {
	inlined,
	lowered,
	marked,
	paintFirst,
	rebased,
	withFrontFace
} from '../scripts/inline-css.mjs';

test('a font named beside its stylesheet is named from the root', () => {
	assert.equal(
		rebased('@font-face{src:url(./inter.woff2) format("woff2"),url("./inter.woff")}'),
		'@font-face{src:url(/_app/immutable/assets/inter.woff2) format("woff2"),url("/_app/immutable/assets/inter.woff")}'
	);
	// What already says where it is stays as written.
	const plain =
		'a{background:url(/tmdb.svg)}b{mask:url(#m)}c{background:url(data:image/png;base64,AA==)}';
	assert.equal(rebased(plain), plain);
});

test('an address that would be read from the page is refused', () => {
	assert.throws(() => rebased('a{background:url(../img/x.png)}'), /would break/);
	assert.throws(() => rebased('a{background:url(x.png)}'), /would break/);
});

test('each stylesheet is written in once and its link is switched off', () => {
	const html = [
		'<head>',
		'<link href="/_app/immutable/assets/a.css" rel="stylesheet">',
		'<link href="/_app/immutable/assets/b.css" rel="stylesheet">',
		'<link rel="modulepreload" href="/_app/immutable/entry/start.js">',
		'</head>'
	].join('\n');
	const files = {
		'/_app/immutable/assets/a.css': 'a{color:red}',
		'/_app/immutable/assets/b.css': 'b{src:url(./f.woff2)}'
	};
	const out = inlined(html, (href) => files[href]);
	assert.equal(out.count, 2);
	// In the order they were linked: a later rule still wins.
	assert.match(
		out.html,
		/<style data-inlined>a\{color:red\}\nb\{src:url\(\/_app\/immutable\/assets\/f\.woff2\)\}<\/style>/
	);
	// Vite finds a stylesheet by its link before loading it: the link stays,
	// and loads nothing.
	for (const name of ['a', 'b']) {
		assert.ok(
			out.html.includes(
				`<link href="/_app/immutable/assets/${name}.css" rel="stylesheet" disabled media="(max-width: 0)">`
			)
		);
	}
	assert.ok(out.html.indexOf('<style data-inlined>') < out.html.indexOf('a.css'));
	assert.ok(out.html.includes('modulepreload'));
});

test('the front heading gets the text face under a name of its own, held back', () => {
	const face = (family, file) =>
		`@font-face{font-family:${family};font-style:normal;font-display:swap;font-weight:100 900;src:url(/_app/immutable/assets/${file}.woff2)format("woff2-variations");unicode-range:U+??}`;
	const css =
		face('Inter Variable', 'inter-latin-ext-wght-normal.a') +
		face('Inter Variable', 'inter-latin-wght-normal.b') +
		face('Outfit Variable', 'outfit-latin-wght-normal.c') +
		':root{--font-display:-apple-system, "Inter Variable", sans-serif}';
	const out = withFrontFace(`<style data-inlined>${css}</style>`);
	assert.ok(
		out.startsWith(
			'<style data-inlined>@font-face{font-family:Front;font-style:normal;font-display:block;font-weight:100 900;src:url(/_app/immutable/assets/inter-latin-wght-normal.b.woff2)'
		),
		out.slice(0, 200)
	);
	// The faces it was read from are as they were.
	assert.ok(out.endsWith(`${css}</style>`));
	// A page whose headings are in a face of the device has nothing to add.
	const plain = '<style data-inlined>:root{--font-display:system-ui}</style>';
	assert.equal(withFrontFace(plain), plain);
});

test('the waiting mark is written into the page', () => {
	const html = '<div id="splash"><img src="/icon.svg" width="64" height="64" alt="" /></div>';
	const out = marked(html, '<svg/>');
	assert.ok(out.includes('src="data:image/svg+xml;base64,PHN2Zy8+"'));
	assert.ok(!out.includes('/icon.svg'));
	assert.equal(marked('<p>no mark</p>', '<svg/>'), '<p>no mark</p>');
});

test('script preloads are asked for at low priority, and only those', () => {
	const html =
		'<link href="/_app/immutable/entry/start.a.js" rel="modulepreload">' +
		'<link rel="preload" href="/api/auth/status" as="fetch" crossorigin="anonymous" />';
	assert.equal(
		lowered(html),
		'<link href="/_app/immutable/entry/start.a.js" rel="modulepreload" fetchpriority="low">' +
			'<link rel="preload" href="/api/auth/status" as="fetch" crossorigin="anonymous" />'
	);
});

test('the app starts after the first frame, with the same code', () => {
	const html = [
		'<script>',
		'\t{',
		'\t\tconst element = document.currentScript.parentElement;',
		'',
		'\t\timport("/_app/immutable/entry/start.a.js").then(async (kit) => {',
		'\t\t\tkit.start(await import("/_app/immutable/entry/app.b.js"), element);',
		'\t\t});',
		'\t}',
		'</script>'
	].join('\n');
	const out = paintFirst(html);
	// The script still parses, and nothing runs until `boot` is called.
	const body = out.slice(out.indexOf('<script>') + 8, out.indexOf('</script>'));
	assert.doesNotThrow(() => new Function(body));
	assert.match(out, /const boot = \(\) =>\s+import\("\/_app\/immutable\/entry\/start\.a\.js"\)/);
	assert.ok(out.indexOf('requestAnimationFrame') > out.indexOf('kit.start'));
	// `element` is read while the script runs: later there is no current script.
	assert.ok(out.indexOf('document.currentScript') < out.indexOf('const boot'));
	// A page that starts another way is left alone, and the build stops on that.
	assert.equal(paintFirst('<script>start()</script>'), '<script>start()</script>');

	// A page that allows its script by hash allows the changed one.
	const hash = (text) => `'sha256-${createHash('sha256').update(text).digest('base64')}'`;
	const inner = (page) => page.slice(page.indexOf('<script>') + 8, page.indexOf('</script>'));
	const meta = (allowed) =>
		`<meta http-equiv="content-security-policy" content="script-src 'self' ${allowed}">`;
	const guarded = paintFirst(meta(hash(inner(html))) + html);
	assert.ok(guarded.includes(hash(inner(guarded))), 'the new script is the one allowed');
	assert.ok(!guarded.includes(hash(inner(html))), 'the old one is not');
	assert.throws(() => paintFirst(meta("'sha256-someoneelses'") + html), /hash/);
});

test('a page that links no stylesheet is left as it is', () => {
	const html = '<head><title>x</title></head>';
	assert.deepEqual(
		inlined(html, () => ''),
		{ html, count: 0 }
	);
});
