// Premieres and finales. Run with `npm test`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { episodeMark } from '../src/lib/episode-mark.ts';

test('a season opens on its first episode and ends where TMDB says', () => {
	assert.equal(episodeMark(1, 1), 'Series premiere');
	assert.equal(episodeMark(3, 1), 'Season premiere');
	assert.equal(episodeMark(3, 10, 'finale'), 'Season finale');
	assert.equal(episodeMark(3, 5, 'mid_season'), 'Mid-season finale');
	assert.equal(episodeMark(3, 5, 'standard'), null);
	// Specials, and a film, wear nothing.
	assert.equal(episodeMark(0, 1), null);
	assert.equal(episodeMark(null, null), null);
});
