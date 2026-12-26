// What Administration's log says. Run with `npm test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { logSentence } from '../src/lib/admin-log.ts';

const said = (line) => {
	const s = logSentence({ id: 1, at: '', by: 'boss', about: null, detail: null, ...line });
	return (
		[s.by, s.did, s.about, s.after].filter(Boolean).join(' ') + (s.quote ? `: ${s.quote}` : '')
	);
};

test('a line says who did what, and to whom', () => {
	assert.equal(
		said({ action: 'role', about: 'zjef', detail: 'moderator' }),
		'boss made zjef a moderator'
	);
	assert.equal(
		said({ action: 'warned', about: 'zjef', detail: 'Mind it' }),
		'boss warned zjef: Mind it'
	);
	assert.equal(said({ action: 'deleted', detail: 'zjef' }), 'boss deleted zjef');
	assert.equal(
		said({ action: 'sign_ups_blocked', detail: 'spam.test' }),
		'boss blocked sign-ups from spam.test'
	);
});

test('a line still reads once either account is gone', () => {
	assert.equal(
		said({ action: 'switched_off', by: null }),
		'A deleted account switched off a deleted account'
	);
	assert.equal(
		said({ action: 'badge_given', detail: 'Pioneer' }),
		'boss gave Pioneer to a deleted account'
	);
});

test('a word this version does not know is still readable', () => {
	assert.equal(said({ action: 'something_new' }), 'boss something new');
});
