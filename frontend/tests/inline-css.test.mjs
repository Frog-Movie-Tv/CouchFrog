// The build writes the first page's stylesheets into index.html
// (scripts/inline-css.mjs). These hold what would break the page quietly:
// a font looked for beside the page, a stylesheet loaded a second time.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { inlined, rebased } from '../scripts/inline-css.mjs';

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

test('a page that links no stylesheet is left as it is', () => {
	const html = '<head><title>x</title></head>';
	assert.deepEqual(
		inlined(html, () => ''),
		{ html, count: 0 }
	);
});
