/*
 * The label an episode wears on the title page and in the Calendar: the
 * first of a season is its premiere, and TMDB says which one ends it
 * (`episode_type`, kept with the episode). Specials wear none.
 */

export type EpisodeMark =
	'Series premiere' | 'Season premiere' | 'Season finale' | 'Mid-season finale';

export function episodeMark(
	season: number | null | undefined,
	episode: number | null | undefined,
	type?: string | null
): EpisodeMark | null {
	if (!season || !episode) return null;
	if (type === 'finale') return 'Season finale';
	if (type === 'mid_season') return 'Mid-season finale';
	if (episode === 1) return season === 1 ? 'Series premiere' : 'Season premiere';
	return null;
}
