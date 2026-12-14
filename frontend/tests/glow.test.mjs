// The glow behind the page, and the themes Frog no longer has. Run with `npm test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { GLOWS, isGlow, moveTheme, rooms, swatch } from '../src/lib/glow.ts';

test('a glow of its own is three colours, stronger on a light page', () => {
	assert.equal(rooms('theme', 'dark'), null);
	assert.equal(rooms(undefined, 'light'), null);
	const dark = rooms('green', 'dark');
	const light = rooms('green', 'light');
	assert.equal(dark?.length, 3);
	const alpha = (c) => Number(c.match(/, ([\d.]+)\)$/)[1]);
	for (let i = 0; i < 3; i++) assert.ok(alpha(light[i]) > alpha(dark[i]));
	assert.deepEqual(rooms('off', 'dark'), ['transparent', 'transparent', 'transparent']);
});

test('every glow but the theme’s own and none has a swatch', () => {
	for (const g of GLOWS) {
		if (g.id === 'theme' || g.id === 'off') assert.equal(swatch(g.id), null);
		else assert.match(swatch(g.id) ?? '', /radial-gradient/);
	}
	assert.ok(isGlow('teal'));
	assert.ok(!isGlow('pond'));
});

test('a retired theme moves to its nearest, and AMOLED stays dark', () => {
	assert.deepEqual(moveTheme({ theme: 'dark' }), { theme: 'glass' });
	assert.deepEqual(moveTheme({ theme: 'light' }), { theme: 'glass-light' });
	assert.deepEqual(moveTheme({ theme: 'pond-light' }), { theme: 'glass-light' });
	assert.deepEqual(moveTheme({ theme: 'amoled' }), { theme: 'glass', glow: 'off' });
	// A glow already chosen is kept.
	assert.deepEqual(moveTheme({ theme: 'amoled', glow: 'red' }), { theme: 'glass', glow: 'red' });
	// Pond is a theme of its own again, and stays.
	const kept = { theme: 'pond', glow: 'gold' };
	assert.equal(moveTheme(kept), kept);
	assert.deepEqual(moveTheme({}), {});
});

test('a colour of your own is a glow of three around it', () => {
	assert.ok(isGlow('custom'));
	assert.equal(rooms('custom', 'dark'), null);
	assert.equal(rooms('custom', 'dark', 'not a colour'), null);
	const three = rooms('custom', 'dark', '#ff0000');
	assert.equal(three?.length, 3);
	assert.match(three[0], /^rgba\(255, 0, 0, /);
	// Turned a little each way: one towards orange, one towards pink.
	assert.match(three[1], /^rgba\(255, \d+, 0, /);
	assert.match(three[2], /^rgba\(255, 0, \d+, /);
	assert.match(swatch('custom', '#3893fa') ?? '', /radial-gradient/);
});

test('acrylic is a grain, and a pane can be made clearer than its theme', async () => {
	const { acrylic, clearer } = await import('../src/lib/glow.ts');
	const grain = acrylic('dark');
	assert.match(grain, /^url\("data:image\/svg\+xml,/);
	// Never a quote or a hash loose in the address.
	assert.doesNotMatch(grain.slice(5, -2), /['#]/);
	assert.notEqual(acrylic('light'), grain);
	// 0 leaves the theme alone; 100 keeps a quarter of the pane.
	assert.equal(clearer('rgba(40, 42, 54, 0.4)', 0), null);
	assert.equal(
		clearer(' rgba(40, 42, 54, 0.4) ', 100),
		'color-mix(in srgb, rgba(40, 42, 54, 0.4) 25%, transparent)'
	);
	assert.match(clearer('#fff', 40) ?? '', / 70%, transparent\)$/);
	assert.equal(clearer('', 50), null);
});
