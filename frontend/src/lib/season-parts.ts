/*
 * What the parts of a season AniList splits are called: Frieren's one TMDB
 * season is AniList's first two.
 */

const fold = (t: string) =>
	t
		.toLowerCase()
		.normalize('NFKD')
		.replace(/[\u0300-\u036f]/g, '')
		.replace(/[’'`]/g, "'");

/**
 * A part's name without the show's own: "Frieren: Beyond Journey's End
 * Season 2" under Frieren is "Season 2". The first part, which is only the
 * show's name, is the season's.
 */
export function partLabel(
	name: string | undefined,
	showName: string,
	seasonName: string,
	index: number
): string {
	if (!name) return `Part ${index + 1}`;
	const a = fold(name);
	const b = fold(showName);
	let n = 0;
	while (n < a.length && n < b.length && a[n] === b[n]) n++;
	// Back to a word's edge, so "Season" is never cut to "eason".
	while (n > 0 && n < name.length && /\w/.test(name[n]) && /\w/.test(name[n - 1])) n--;
	const rest = name
		.slice(n)
		.replace(/^[\s:–—-]+/, '')
		.trim();
	if (n === 0) return name;
	return rest || (index === 0 ? seasonName : `Part ${index + 1}`);
}

/** The longest name a part's tab carries; the heading under it has it whole. */
const TAB_FITS = 24;

/**
 * What a part's tab says. A long name filled a phone's whole row, so
 * "Season 3: The Culling Game" is "Season 3", and an arc's name with no
 * season in it goes by its place among the tabs, unless another has that.
 */
export function tabLabel(name: string, place: number, others: string[]): string {
	if (name.length <= TAB_FITS) return name;
	const said = /^(?:(?:final )?season|part)(?: \d+)?(?=[:\s])/i.exec(name)?.[0];
	const short = said ?? `Season ${place}`;
	return others.includes(short) ? name : short;
}

/** TMDB's stand-in name, "Episode 25", by the number its tab gives it. */
export function episodeNamed(name: string, episode: number, number: number): string {
	return name === `Episode ${episode}` ? `Episode ${number}` : name;
}

interface Part {
	season: number;
	first_episode: number;
	last_episode: number;
}

interface Row<C> {
	season: number;
	episodes: C[];
	aired: number;
	watched: number;
	average: number | null;
}

/** A row of the episode ratings: a season, or one part of a split one. */
export type SplitRow<C> = Row<C> & { key: string; label: string; short: string };

/**
 * Season rows with each split season as its parts, numbered as the tabs
 * are: a show TMDB keeps as one season reads S1, S2, S3; one with seasons
 * of its own as well reads S2.1, S2.2.
 */
export function splitRows<
	C extends { episode: number; score: number | null; aired: boolean; watched: boolean }
>(seasons: Row<C>[], parts: Part[]): SplitRow<C>[] {
	return seasons.flatMap((s): SplitRow<C>[] => {
		const own = parts
			.filter((p) => p.season === s.season)
			.sort((a, b) => a.first_episode - b.first_episode);
		if (own.length < 2) {
			return [{ ...s, key: `${s.season}`, label: `Season ${s.season}`, short: `S${s.season}` }];
		}
		return own.map((p, i) => {
			const episodes = s.episodes.filter(
				(e) => e.episode >= p.first_episode && e.episode <= p.last_episode
			);
			const scores = episodes.flatMap((e) => (e.score === null ? [] : [e.score]));
			const number = seasons.length === 1 ? `${i + 1}` : `${s.season}.${i + 1}`;
			return {
				season: s.season,
				episodes,
				aired: episodes.filter((e) => e.aired).length,
				watched: episodes.filter((e) => e.watched).length,
				average: scores.length ? scores.reduce((n, x) => n + x, 0) / scores.length : null,
				key: `${s.season}:${p.first_episode}`,
				label: `Season ${number}`,
				short: `S${number}`
			};
		});
	});
}
