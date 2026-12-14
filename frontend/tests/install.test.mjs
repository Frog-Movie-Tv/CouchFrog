// When and how the app offers to be installed. Run with `npm test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { comesItself, due, installWay } from '../src/lib/install-way.ts';

const base = {
	standalone: false,
	hasPrompt: false,
	userAgent: '',
	platform: '',
	maxTouchPoints: 0
};
const ua = (userAgent, platform = '') => installWay({ ...base, userAgent, platform });

test('a browser that offers installing gets the button, wherever it runs', () => {
	assert.equal(installWay({ ...base, hasPrompt: true }), 'prompt');
	assert.equal(
		installWay({
			...base,
			hasPrompt: true,
			userAgent: 'Mozilla/5.0 (Linux; Android 15) Chrome/140'
		}),
		'prompt'
	);
});

test('every other browser that can install is told where', () => {
	assert.equal(ua('Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Safari'), 'ios');
	// Chrome on an iPhone installs the same way Safari does.
	assert.equal(ua('Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) CriOS/140'), 'ios');
	// An iPad names itself a Mac; its touch screen gives it away.
	assert.equal(installWay({ ...base, platform: 'MacIntel', maxTouchPoints: 5 }), 'ios');
	assert.equal(
		ua('Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0) Version/18.0 Safari/605.1.15', 'MacIntel'),
		'mac'
	);
	assert.equal(ua('Mozilla/5.0 (Android 15; Mobile; rv:140.0) Gecko Firefox/140.0'), 'android');
	assert.equal(
		ua('Mozilla/5.0 (Windows NT 10.0) Chrome/140 Safari/537.36 Edg/140', 'Win32'),
		'menu'
	);
	assert.equal(ua('Mozilla/5.0 (Macintosh) Chrome/140 Safari/537.36', 'MacIntel'), 'menu');
});

test('nothing for an app already installed, or a browser that cannot', () => {
	assert.equal(installWay({ ...base, hasPrompt: true, standalone: true }), null);
	assert.equal(ua('Mozilla/5.0 (Windows NT 10.0; rv:140.0) Gecko Firefox/140.0', 'Win32'), null);
	assert.equal(ua('Mozilla/5.0 (Macintosh; rv:140.0) Gecko Firefox/140.0', 'MacIntel'), null);
});

test('it waits for the third visit and never comes back once dismissed', () => {
	assert.equal(due(1, false), false);
	assert.equal(due(3, false), true);
	assert.equal(due(9, true), false);
});

test('by itself it comes only on Home, and never as the menu steps', () => {
	assert.equal(comesItself('prompt', '/'), true);
	assert.equal(comesItself('ios', '/'), true);
	assert.equal(comesItself('prompt', '/library'), false);
	assert.equal(comesItself('menu', '/'), false);
	assert.equal(comesItself(null, '/'), false);
});
