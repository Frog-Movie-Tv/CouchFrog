import { settings } from './settings.svelte';

export type Kind = 'movie' | 'tv' | 'manga' | 'book' | 'comic';

/** Whether a kind of title is read, by the chapter or the issue, rather than watched. */
export function isReading(kind: Kind | null | undefined): boolean {
	return kind === 'manga' || kind === 'book' || kind === 'comic';
}

/** Whether a book is read by the page: nobody has counted its chapters. */
export function byPage(t: { kind?: Kind | null; episode_count?: number | null }): boolean {
	return t.kind === 'book' && !t.episode_count;
}

/** What one step of something read is called: a comic goes by the issue, a
 *  book by the page until its chapters are counted. */
export function stepWord(
	kind: Kind | null | undefined,
	pages = false
): 'issue' | 'chapter' | 'page' {
	return pages ? 'page' : kind === 'comic' ? 'issue' : 'chapter';
}

/** `stepWord` with a capital, to start a line. */
export function StepWord(
	kind: Kind | null | undefined,
	pages = false
): 'Issue' | 'Chapter' | 'Page' {
	return pages ? 'Page' : kind === 'comic' ? 'Issue' : 'Chapter';
}

export type Status = 'watching' | 'completed' | 'planned' | 'paused' | 'dropped';

export const STATUSES: Status[] = ['watching', 'completed', 'planned', 'paused', 'dropped'];

export const STATUS_LABEL: Record<Status, string> = {
	watching: 'Watching',
	completed: 'Completed',
	planned: 'Watchlist',
	paused: 'On hold',
	dropped: 'Dropped'
};

/** Manga and books are read: the same statuses, in a reader's words, the
 * same for both so the Bookshelf reads as one. */
const READING_LABEL: Partial<Record<Status, string>> = {
	watching: 'Reading',
	planned: 'Plan to read'
};

/**
 * A status as a title of this kind says it: the person's own name for it if
 * they chose one in Settings, a reader's word for a manga, else Frog's.
 */
export function statusLabel(status: Status, kind?: Kind | null): string {
	const own = settings.current.statusNames?.[status]?.trim();
	if (own) return own;
	return (isReading(kind) && READING_LABEL[status]) || STATUS_LABEL[status];
}

/**
 * The icon each status is drawn with: one outline per status in the text's
 * own colour, so a list of them reads as words, not a row of coloured dots.
 */
export const STATUS_ICON: Record<
	Status,
	'play-circle' | 'check-circle' | 'bookmark' | 'pause-circle' | 'x-circle'
> = {
	watching: 'play-circle',
	completed: 'check-circle',
	planned: 'bookmark',
	paused: 'pause-circle',
	dropped: 'x-circle'
};

/** What each kind of title is called, one of them. */
export const KIND_LABEL: Record<Kind, string> = {
	movie: 'Film',
	tv: 'Show',
	manga: 'Manga',
	book: 'Book',
	comic: 'Comic'
};

/** What a title is called: a light novel is AniList's, of kind manga, and
 *  goes by its own name. */
export function kindLabel(t: {
	kind: Kind;
	light_novel?: boolean;
	format?: string | null;
}): string {
	return isLightNovel(t) ? 'Light novel' : KIND_LABEL[t.kind];
}

/** Whether a title, kept or as a list has it, is a light novel. */
export function isLightNovel(t: { light_novel?: boolean; format?: string | null }): boolean {
	return t.light_novel === true || t.format === 'NOVEL';
}

/** The icon that stands for each kind of title. */
export const KIND_ICON: Record<Kind, 'film' | 'tv' | 'book-open' | 'books'> = {
	movie: 'film',
	tv: 'tv',
	manga: 'book-open',
	book: 'books',
	comic: 'book-open'
};

export interface Palette {
	accent: string;
	shade: string;
	tint: string;
}

export interface LibraryEntry {
	status: Status;
	rating: number | null;
	favourite: boolean;
	notes: string | null;
	started_at: string | null;
	finished_at: string | null;
	rewatch_count: number;
	added_at: string;
	updated_at: string;
	/** New-episode notifications for this show. */
	notify: boolean;
	/** Kept out of everything anyone else sees. */
	private?: boolean;
}

/** A title plus my state: what the grid, the rows and the hero all draw. */
export interface LibraryItem {
	/** Frog's id for the title. */
	id: number;
	kind: Kind;
	/** A light novel: of kind manga, and shown with books. */
	light_novel?: boolean;
	name: string;
	overview: string | null;
	poster_path: string | null;
	backdrop_path: string | null;
	logo_path: string | null;
	release_date: string | null;
	last_air_date: string | null;
	tmdb_status: string | null;
	runtime: number | null;
	episode_count: number | null;
	season_count: number | null;
	/** A book's length, from its English edition. */
	pages?: number | null;
	tmdb_vote: number | null;
	collection_id: number | null;
	genres: string[];
	accent: Palette;
	entry: LibraryEntry | null;
	watched_episodes: number;
	total_episodes: number;
	last_watched_at: string | null;
	/** Watched again this many times. */
	rewatches: number;
	/** Who it was watched with, most recent first. Only on your own library. */
	watched_with?: Mate[];
	/** The name and original name, folded, for the library's own filter. */
	search_name?: string;
	/** Out in the last week and not watched yet. Only on your own library. */
	new_episodes?: number;
	/** The episode after the furthest one watched, when it is out. */
	next_episode?: { season: number; episode: number } | null;
	/** The furthest volume of a manga read whole, where its volumes are known;
	 *  `edition` names the printing when it is not the plain volumes. */
	volume?: VolumeAt;
}

/** How far into a manga's volumes a reader is. */
export interface VolumeAt {
	number: number;
	/** How many it has; 0 when that is not known. */
	of: number;
	edition?: string;
	/** Ticked by hand: the count of chapters says nothing of it. */
	by_hand?: boolean;
}

/** Someone a title was watched with. */
export interface Mate {
	id: number;
	username: string;
	display_name: string | null;
}

/** What someone else's profile shows of a library entry: never their notes. */
export type SharedEntry = Pick<LibraryEntry, 'status' | 'rating' | 'favourite'>;

/** A title of a library, mine or, read only, someone else's. */
export type SharedItem = Omit<LibraryItem, 'entry'> & { entry: SharedEntry | null };

/** One account's library, a page at a time. */
export interface SharedLibrary {
	owner: { username: string; display_name: string | null };
	items: SharedItem[];
	/** How many titles the filters show, on every page. */
	total: number;
	counts: Partial<Record<Status, number>>;
	genres: string[];
}

/** One library entry whole, as the server keeps it: what undo puts back. */
export interface EntryRecord {
	title_id: number;
	status: Status;
	rating: number | null;
	favourite: boolean;
	notes: string | null;
	started_at: string | null;
	finished_at: string | null;
	rewatch_count: number;
	added_at: string;
	updated_at: string;
	notify: boolean;
	progress: number | null;
}

/** A film or show as a provider lists it: not necessarily in Frog yet. */
/** One collected volume of a manga or a comic. */
export interface Volume {
	position: number | null;
	name: string;
	cover: string | null;
	/** None for a comic's volume only Metron lists. */
	hardcover_id: number | null;
	year: number | null;
	/** The chapters it holds, first and last, when that is sure. */
	chapters?: [number, number];
}

/** One issue of a comic series, as Metron lists it, in reading order. */
export interface Issue {
	id: number;
	/** Its place in the series' reading order, from 1. */
	place: number;
	/** Its number as printed: "1", "½", "Annual 1". */
	number: string;
	name: string | null;
	cover_date: string | null;
	store_date: string | null;
	image: string | null;
}

/** A comic's universe and the series in it, oldest first. */
export interface ComicUniverse {
	universe: {
		id: number;
		name: string;
		designation: string | null;
		desc: string | null;
		publisher: string | null;
	};
	/** Where this comic stands among `series`, when it does. */
	at: number | null;
	series: {
		metron_id: number;
		/** Frog's id, when Frog keeps it. */
		id?: number;
		name: string;
		year_began: number | null;
		year_end: number | null;
		issue_count: number | null;
		series_type: string | null;
		here: boolean;
	}[];
}

/** A manga's volumes by edition: the plain volumes, a deluxe or omnibus run. */
export interface VolumeSets {
	pending?: boolean;
	sets: {
		/** 0 for the plain volumes, else which printing. */
		edition: number;
		name: string;
		/** Whether its books can be ticked: by the chapters they hold, or by
		 *  hand where nobody has listed those. */
		ticks: boolean;
		by_hand: boolean;
		books: Volume[];
	}[];
	/** The one the reader follows. */
	edition?: number;
	/** Novels made from the manga, the most read first. */
	novels?: Volume[];
}

export interface SearchItem {
	kind: Kind;
	/** TMDB's id; null for an anime only AniList has. */
	tmdb_id: number | null;
	/** AniList's id, for an anime TMDB lacks. */
	anilist_id?: number | null;
	/** Open Library's work, for a book. */
	openlibrary_id?: number | null;
	/** Hardcover's book, for a book found there. */
	hardcover_id?: number | null;
	/** Metron's series, for a comic. */
	metron_id?: number | null;
	/** Hardcover's series, for a comic Metron lacks. */
	hardcover_series_id?: number | null;
	/** Who wrote a book. */
	authors?: string[];
	/** Frog's id, when the title is in your library. */
	id?: number | null;
	name: string;
	poster_path: string | null;
	backdrop_path: string | null;
	year: number | null;
	overview: string | null;
	vote: number | null;
	in_library: Status | null;
	/** An anime, which Search lists under Anime rather than Films or Shows. */
	anime?: boolean;
	/** Where it comes from, as ISO 3166 codes, when the provider said. */
	countries?: string[];
	/** AniList's format: TV, MOVIE, OVA, ONA, SPECIAL, TV_SHORT, MANGA, ONE_SHOT, NOVEL. */
	format?: string;
	/** How well it answers a search, on one scale for every source. */
	rank?: number | null;
}

/** One row of the front page someone signed out sees. */
export interface FrontRow {
	id: string;
	name: string;
	items: SearchItem[];
}

/** One "Because you watched" row on Home. */
export interface BecauseRow {
	seed: { id: number; name: string };
	items: SearchItem[];
}

export interface CastMember {
	id: number;
	name: string;
	character: string | null;
	profile_path: string | null;
	order: number;
	/** For a show, how many of its episodes they are in. */
	episodes?: number;
}

/** How many accounts here keep a title, watch it now and have finished it. */
export interface Keepers {
	kept: number;
	watching: number;
	finished: number;
}

/** One episode of the ratings grid. */
export interface ScoreCell {
	episode: number;
	name: string | null;
	/** TMDB's score out of ten. */
	score: number | null;
	aired: boolean;
	watched: boolean;
}

/** One season of the ratings grid, and its row under it. */
export interface ScoreSeason {
	season: number;
	episodes: ScoreCell[];
	aired: number;
	watched: number;
	average: number | null;
}

export interface CrewMember {
	id: number;
	name: string;
	job: string;
	profile_path: string | null;
}

export interface Trailer {
	key: string;
	name: string;
	site: string;
	kind: string;
	official: boolean;
}

export interface Provider {
	id: number;
	name: string;
	logo_path: string | null;
	/** The title's own page on the service, when known. */
	url?: string;
	/** The service's colour, behind a logo that is only a white mark. */
	color?: string;
}

export interface ProviderGroup {
	flatrate: Provider[];
	rent: Provider[];
	buy: Provider[];
	link: string | null;
}

export interface SeasonSummary {
	season_number: number;
	name: string;
	episode_count: number;
	poster_path: string | null;
	air_date: string | null;
	overview: string | null;
}

export interface EpisodeView {
	season_number: number;
	episode_number: number;
	tmdb_episode_id: number | null;
	name: string | null;
	overview: string | null;
	still_path: string | null;
	air_date: string | null;
	runtime: number | null;
	tmdb_vote: number | null;
	/** TMDB's `finale` or `mid_season`; a premiere is its first episode. */
	episode_type?: string | null;
	watched: boolean;
	watch_count: number;
	/** The latest watch, so an untick can be taken back exactly. */
	watched_at: string | null;
	undated: boolean;
	notes: string | null;
	/** The moment it comes out, when the time is known. */
	air_at?: string | null;
}

export interface SeasonDetail {
	season_number: number;
	name: string | null;
	overview: string | null;
	poster_path: string | null;
	air_date: string | null;
	episodes: EpisodeView[];
}

export interface NextUp {
	season_number: number;
	episode_number: number;
	name: string | null;
	still_path: string | null;
	air_date: string | null;
	/** The moment it comes out, when the time is known. */
	air_at?: string | null;
}

/** What a title's page says about the title itself (`tmdb::facts`). */
export interface TitleFacts {
	/** The name it was made under, when that is not the name shown. */
	original_name: string | null;
	/** ISO 639-1. */
	original_language: string | null;
	/** ISO 3166-1, at most three. */
	countries: string[];
	networks: { id: number; name: string; logo_path: string | null }[];
	/** Whole dollars. */
	budget: number | null;
	revenue: number | null;
	/** AniList's form, source and first season, in words. */
	format: string | null;
	source: string | null;
	season: string | null;
	/** A book's publisher, ISBN-13 and how many editions are listed. */
	publisher?: string | null;
	isbn?: string | null;
	editions?: number | null;
	/** The series a book belongs to, and where in it. */
	series?: {
		name: string;
		position: number | null;
		/** Its books in reading order, one for each place, from Hardcover. */
		books: {
			hardcover_id: number;
			name: string;
			position: number;
			year: number | null;
			poster_path: string;
		}[];
	} | null;
}

/** Somewhere else to read about a title. */
export interface TitleLink {
	site: string;
	url: string;
}

/** The episode a show airs next, for anyone. */
export interface ComingEpisode {
	season: number;
	episode: number;
	name: string | null;
	air_date: string;
	/** The moment, as UTC, when one is known. */
	air_at: string | null;
}

export interface TitleDetail {
	age_rating?: string | null;
	facts?: TitleFacts | null;
	links?: TitleLink[];
	coming?: ComingEpisode | null;
	item: LibraryItem;
	tagline: string | null;
	homepage: string | null;
	cast: CastMember[];
	crew: CrewMember[];
	/** Who made it, as TMDB (or AniList) credits them. A negative id is AniList's studio. */
	studios?: StudioResult[];
	trailers: Trailer[];
	providers: ProviderGroup;
	provider_region: string;
	seasons: SeasonSummary[];
	/** Seasons AniList tells as several: Frieren's one TMDB season is its first two. */
	season_parts?: SeasonPart[];
	recommendations: SearchItem[];
	similar: SearchItem[];
	/** Where it sits in its franchise, sent with the page (`/api/t/{id}/watch-order` again later). */
	watch_order?: WatchOrder | null;
	next_up: NextUp | null;
	/** Shows only: what can be rated, season by season (or AniList part by part). */
	ratings?: RatingUnit[];
	/** This title has since been found on TMDB and lives there now. */
	moved_to?: { id: number } | null;
	/** Every provider id the title is known by. */
	external?: {
		tmdb: { kind: Kind; id: number } | null;
		anilist: number[];
		imdb: string[];
		openlibrary?: number[];
		hardcover?: number[];
		metron?: number[];
		hardcover_series?: number[];
		primary: 'tmdb' | 'anilist' | 'openlibrary' | 'hardcover' | 'metron' | null;
	};
	/** A book's authors, or a comic's writers and artists, by name. */
	authors?: string[];
	/** A comic's publisher, imprint and format, and the years it ran. */
	publisher?: string | null;
	imprint?: string | null;
	series_type?: string | null;
	year_began?: number | null;
	year_end?: number | null;
	/** How many editions Open Library lists of a book. */
	editions?: number | null;
	/** Known from AniList alone: no TMDB entry, so no cast, seasons or links. */
	anilist_only?: boolean;
	/** My time with it, while it is in my library. */
	history?: TitleHistory | null;
	/** Others on this Frog with it in their library. */
	others?: OtherWatcher[];
}

/** What a franchise entry is, as the watch order badges it. */
export type OrderForm = 'film' | 'series' | 'ova' | 'ona' | 'special';
/** Main entries are numbered; the rest are extras, and recaps are safe to skip. */
export type OrderRole = 'main' | 'spin-off' | 'special' | 'recap';

/** One film, show, season or anime in a franchise, with the viewer's word on it. */
export interface OrderEntry {
	kind: string;
	tmdb_id: number | null;
	anilist_id: number | null;
	/** Frog's title, when Frog keeps it. */
	id: number | null;
	name: string;
	poster_path: string | null;
	date: string | null;
	year: number | null;
	form: OrderForm;
	role: OrderRole;
	/** Its place on the main line in release order; extras have none. */
	number: number | null;
	story: number | null;
	note: string | null;
	/** The viewer's status for it, when it is in their library. */
	in_library: Status | null;
	watched: boolean;
	/** Where you are on this page's title. */
	current: boolean;
	/** Part of this page's title (a season of the same show): drawn, never linked. */
	this_title?: boolean;
}

/** A book, manga or novel a franchise was made from. */
export interface SourceMaterial {
	name: string;
	form: string;
	year: number | null;
	anilist_id?: number;
	openlibrary_id?: number;
	id: number | null;
}

/** Indexes into `entries`: what to see around this title in a big universe. */
export interface StoryThread {
	watch_first: number[];
	continues_in: number[];
	/** Nothing shares its characters: these are only its neighbours. */
	nearest: boolean;
}

export interface Franchise {
	name: string;
	/** A chain of sequels and spin-offs, or a whole universe in release order. */
	shape: 'chain' | 'universe';
	origin: 'anilist' | 'wikidata' | 'tmdb';
	entries: OrderEntry[];
	/** Indexes into `entries`, in each order. */
	release: number[];
	story: number[] | null;
	up_next: { release: number | null; story: number | null };
	thread: StoryThread | null;
	source_material: SourceMaterial[];
	mains: number;
	extras: number;
	watched_mains: number;
}

/** A screen work this title is linked to but never ordered with. */
export interface RelatedScreen {
	relation: 'based-on' | 'adapted-as' | 'remake-of';
	kind: Kind;
	tmdb_id: number;
	name: string;
	date: string | null;
	year: number | null;
	poster_path: string | null;
	id: number | null;
	in_library: Status | null;
}

export interface WatchOrder {
	/** Still being worked out: ask again shortly. */
	pending: boolean;
	franchise: Franchise | null;
	related: RelatedScreen[];
}

/** One of TMDB's other ways to order a show's episodes. */
export interface EpisodeOrderSummary {
	id: string;
	name: string;
	kind: string;
	parts: number | null;
	episodes: number | null;
}

export interface EpisodeOrder {
	parts: {
		name: string;
		episodes: {
			season: number;
			episode: number;
			name: string | null;
			air_date: string | null;
			still_path: string | null;
			watched: boolean;
		}[];
	}[];
}

/** A book or manga and the films and shows made from it, either way round. */
export interface Adaptations {
	based_on: SearchItem[];
	adapted_as: SearchItem[];
	/** For a film or show: the other films and shows made from its source. */
	also?: SearchItem[];
	/** The light novels AniList ties to it, but what it was drawn from. */
	light_novels?: SearchItem[];
	/** For a light novel: the manga drawn from it. */
	manga?: SearchItem[];
	/** Still being looked up: ask again shortly. */
	pending?: boolean;
}

/** A win or a nomination, as Wikidata keeps it. */
export interface Accolade {
	/** "Academy Award" of "Academy Award for Best Picture". */
	body: string;
	/** "Best Picture"; empty for an award that is its own name. */
	category: string;
	year: number | null;
	won: boolean;
	/** On a title who it went to, on a person the work it was for. */
	with: { name: string; kind: 'person' | 'movie' | 'tv' | null; id: number | null }[];
}

export interface Bookshelf {
	count: number;
	hidden: boolean;
	/** It has a book, and is not hidden. */
	shown: boolean;
}

export interface TitleHistory {
	/** yyyy-mm-dd */
	started: string | null;
	finished: string | null;
	rewatches: number;
}

export interface OtherWatcher {
	username: string;
	display_name: string | null;
	avatar: string | null;
	status: Status;
	rating: number | null;
	favourite: boolean;
}

/** A season, or a part of one that AniList counts as its own entry. */
/** One AniList entry inside a TMDB season, by TMDB's episode numbers. */
export interface SeasonPart {
	season: number;
	first_episode: number;
	last_episode: number;
	anilist_id: number;
}

export interface RatingUnit {
	season: number;
	first_episode: number;
	episodes: number;
	name: string | null;
	rating: number | null;
	/** Every episode of it is out. */
	rateable: boolean;
}

export interface PersonCredit {
	item: SearchItem;
	role: string | null;
	department: 'cast' | 'crew';
	/** Only ever themselves in it: a talk show, an awards night. */
	appearance?: boolean;
}

export interface PersonDetail {
	id: number;
	name: string | null;
	biography: string | null;
	profile_path: string | null;
	birthday: string | null;
	deathday: string | null;
	place_of_birth: string | null;
	known_for_department: string | null;
	/** The poster of their best-known title, when they have no portrait. */
	stand_in?: string | null;
	credits: PersonCredit[];
}

/** What an account may do, least first. */
export type Role = 'user' | 'moderator' | 'admin' | 'owner';

export interface Announcement {
	id: number;
	text: string;
	/** When it comes down by itself; null until someone takes it down. */
	ends_at: string | null;
}

export interface AuthStatus {
	needs_setup: boolean;
	authenticated: boolean;
	/** Whoever is signed in, or null. */
	username: string | null;
	/** Address of their profile picture, if they have one. */
	avatar: string | null;
	role: Role | null;
	is_admin: boolean;
	/** A moderator or above: whether Administration has anything for them. */
	is_moderator?: boolean;
	/** The line over every page, when an administrator put one up. */
	announcement?: Announcement | null;
	tmdb_configured: boolean;
	/** The country a title's page answers this viewer for. */
	region: string;
	/** What it is with nothing chosen in Settings: where they are. */
	region_auto?: string;
	version: string;
	/** Cloudflare Turnstile's site key, when sign-up and sign-in ask for it. */
	turnstile: string | null;
	/** Whether Forgot password can email a link, the only way a password is reset. */
	mail?: boolean;
	/** Whether the signed-in account's email is confirmed; null signed out. */
	verified: boolean | null;
	/**
	 * Set while the account owes a confirmed email and may change nothing:
	 * `email` is the address waiting on its link, null when none was given.
	 * Only on a server that sends mail.
	 */
	hold?: { email: string | null } | null;
	/** Addresses set on the server; each null until it is. */
	links?: {
		app: string | null;
		api: string | null;
		status: string | null;
		calendar: string | null;
		contact: string | null;
	};
}

export interface Stats {
	by_status: Partial<Record<Status, number>>;
	by_kind: Partial<Record<Kind, number>>;
	films_watched: number;
	episodes_watched: number;
	minutes_watched: number;
	mean_rating: number | null;
}

export type ShelfProgress = 'unstarted' | 'started' | 'unfinished' | 'finished';

/** What a smart shelf matches. Empty matches the whole library. */
export interface ShelfRules {
	kind?: Kind | null;
	statuses?: Status[];
	genres?: string[];
	/** 0-100 */
	min_rating?: number | null;
	max_rating?: number | null;
	progress?: ShelfProgress | null;
	favourite?: boolean;
	from_year?: number | null;
	to_year?: number | null;
	sort?: 'added' | 'updated' | 'name' | 'rating' | 'release' | 'last_watched' | null;
	order?: 'asc' | 'desc' | null;
	limit?: number | null;
}

export interface Shelf {
	id: number;
	name: string;
	kind: 'manual' | 'smart' | 'watchlist';
	rules: ShelfRules;
	position: number;
	count: number;
	/** Up to four, for the cover. */
	posters: string[];
	/** The Shelves page only: what stands on it, in its order, up to 48. */
	books?: Book[];
	/** The Shelves page only: the whole shelf, and what is left of it to watch. */
	minutes?: { total: number; left: number };
	/** The first poster's colour, for the shelf's light. */
	accent?: string | null;
}

/** A title standing on a shelf, as the Shelves page draws it. */
export interface Book {
	id: number;
	kind: Kind;
	name: string;
	poster_path: string | null;
	year: string | null;
	/** Its whole length: a film's runtime, every episode of a show. */
	minutes: number;
	/** What is left of it to watch. */
	left: number;
	/** Seen or read through, as the shelf counts it. */
	watched?: boolean;
}

/** How long a title on a shelf is, and how much is left, in minutes. */
export interface Length {
	total: number;
	left: number;
	episodes_left: number;
	watched: boolean;
}

/** A title ranked on the stats page. */
export interface StatsTitle {
	id: number;
	kind: Kind;
	name: string;
	poster_path: string | null;
	watches: number;
	minutes: number;
	rating: number | null;
}

export interface StatsPerson {
	tmdb_id: number;
	name: string;
	/** A headshot, or a logo for studios. */
	image: string | null;
	/** Their best-known title's poster here, when there is no image. */
	stand_in?: string | null;
	titles: number;
}

export interface Streak {
	days: number;
	from: string | null;
	to: string | null;
}

/** `/api/stats`: everything, or one calendar year when `year` is set. */
export interface FullStats {
	year: number | null;
	years: number[];
	/** Films and shows in the library, by status. */
	library: Partial<Record<Status, number>>;
	/** Manga in the library: whether Stats has a manga half. */
	manga: number;
	/** Books on the bookshelf: whether Stats has a books half. */
	books?: number;
	/** Comics on the bookshelf: whether Stats has a comics half. */
	comics?: number;
	/** Who you said you watched with most, in the year or all time. */
	most_with: { username: string; display_name: string | null; watches: number } | null;
	totals: {
		films: number;
		episodes: number;
		shows: number;
		titles: number;
		rewatches: number;
		minutes: number;
		days: number;
		mean_rating: number | null;
	};
	/** Months (YYYY-MM) for a year, years (YYYY) for all time. */
	timeline: { unit: string; minutes: number; films: number; episodes: number }[];
	genres: { name: string; titles: number; minutes: number }[];
	decades: { decade: number; titles: number }[];
	/** Ten buckets of ten points: 0-9, 10-19, ... 90-100. */
	ratings: number[];
	streaks: { longest: Streak; current: Streak };
	top_shows: StatsTitle[];
	top_films: StatsTitle[];
	people: { actors: StatsPerson[]; directors: StatsPerson[]; studios: StatsPerson[] };
	credits_pending: number;
	/** One row per title counted, for narrowing the page by a picked bar. */
	facts?: import('./stats-filter').StatsFact[];
}

export interface NextEpisode {
	season_number: number;
	episode_number: number;
	name: string | null;
	still_path: string | null;
	air_date: string | null;
	/** The moment it comes out, when the time is known. */
	air_at?: string | null;
	aired: boolean;
}

export interface UpNextEntry {
	item: LibraryItem;
	next: NextEpisode | null;
}

export interface AiringEpisode {
	season_number: number;
	episode_number: number;
	name: string | null;
	air_date: string | null;
	/** The moment it comes out, when the time is known. */
	air_at?: string | null;
}

/** One show, with every episode of it due in the window. */
export interface AiringEntry {
	item: LibraryItem;
	episodes: AiringEpisode[];
	air_date: string | null;
}

/** Someone's watching, yours included, as a card on Home. */
export interface ActivityItem {
	who: { username: string; display_name: string | null; avatar: string | null };
	title: {
		id: number;
		kind: Kind;
		name: string;
		poster_path: string | null;
		backdrop_path?: string | null;
		light_novel?: boolean;
	};
	/** Started and planned only for a manga or book added with nothing read that day. */
	did: 'finished' | 'watched' | 'rewatched' | 'started' | 'planned';
	/** Zero for a film. */
	episodes: number;
	season: number | null;
	episode: number | null;
	/** The first and last chapter or issue, when several were read in a row. */
	range?: [number, number];
	/** A book read by the page: `episodes` counts pages. */
	by_page?: boolean;
	at: string;
	/** A season whose last episode was among them: "completed season 2". */
	finished_season?: number | null;
	/** The volumes of a manga or comic finished that day, in order: a card of
	 *  its own, between the chapters before and after. */
	volumes?: number[];
	/** The printing those are of, when it is not the plain volumes. */
	edition?: string;
	/** Who they said they watched it with that day, you included. */
	with?: { username: string; display_name: string | null; avatar: string | null }[];
}

/** A recommendation to you not answered yet, as Home's hero shows it. */
export interface HomeRecommendation {
	id: number;
	note: string | null;
	created_at: string;
	from: Actor;
	item: LibraryItem;
}

/** A trending title for Home's hero, with its place on TMDB's list this week. */
export interface FeaturedTitle {
	item: LibraryItem;
	rank: number;
}

export interface HomeData {
	hero: UpNextEntry | null;
	/** The row the hero's title was taken out of, so it can go back when the hero rotates. */
	hero_row?: 'continue' | 'waiting' | 'recent' | null;
	/** Recommendations to you not answered yet, newest first, for the hero. */
	recommended?: HomeRecommendation[];
	/** Part-way through, with an episode already out. */
	continue: UpNextEntry[];
	/** Manga and books part-way through: Continue watching is films and shows. */
	reading?: UpNextEntry[];
	/** Caught up: the next episode has not aired yet. */
	waiting: UpNextEntry[];
	this_week: AiringEntry[];
	recent: LibraryItem[];
	favourites: LibraryItem[];
	shelves: Shelf[];
	/** Countdowns live or just out, not hidden, nearest first. */
	events?: HomeEvent[];
}

/** Where an event is, for whoever is looking. */
export type EventPhase = 'scheduled' | 'live' | 'premiered' | 'past';

/** An event's badge, and whether you hold it. */
export interface EventBadge {
	key: string;
	name: string;
	about: string | null;
	held: boolean;
	picture: string;
}

/** An event as the Events list and the hero have it. */
export interface EventSummary {
	slug: string;
	/** What it is called in a sentence: "Doomsday". */
	name: string;
	opens: 'cinemas' | 'streaming' | 'season';
	season: number | null;
	title: LibraryItem;
	/** The day it opens here, YYYY-MM-DD. */
	day: string;
	/** The moment it opens for this account. */
	zero: string;
	shows_from: string;
	ends_at: string;
	pinned: boolean;
	phase: EventPhase;
	hidden: boolean;
	/** The confetti has played for this account. */
	seen: boolean;
	accent: Palette;
	/** Switched on by an administrator. */
	on?: boolean;
	/** For administrators: the badge it gives. */
	badge?: EventBadge | null;
}

export type HomeEvent = EventSummary;

export interface EventPerson {
	who: { username: string; display_name: string | null; avatar: string | null };
	me: boolean;
	/** Where the title sits in their library. */
	status: Status | null;
}

export interface EventPage extends EventSummary {
	people: EventPerson[];
	badges: EventBadge[];
}

export interface MatchResult {
	key: string;
	matched: SearchItem | null;
	candidates: SearchItem[];
	note: string | null;
	already_tracked: Status | null;
	season?: number | null;
	last_season?: number | null;
	/** A matched show's seasons on TMDB, specials included. */
	seasons?: { number: number; name: string; episodes: number }[];
	/** The name that found the match, when it was not the row's own title. */
	searched?: string | null;
	/** Which of the row's `episodes` TMDB has by that name, and where. */
	placed?: { index: number; season: number; episode: number }[];
}

export interface ImportSummary {
	added: number;
	updated: number;
	skipped: number;
	failed: { tmdb_id: number | null; anilist_id?: number; error: string }[];
}

/** You, as Settings → Account shows it. */
export interface Account {
	id: number;
	username: string;
	role: Role;
	created_at: string;
	/** Where confirmation and reset emails go; none for an account from before sign-up opened. */
	email: string | null;
	/** Whether that address has been confirmed. */
	verified: boolean;
	/** An address waiting for its link to be opened. */
	pending_email: string | null;
	profile_public: boolean;
	/** Who sees the profile. */
	visibility: ProfileVisibility;
	/** Parts of the profile kept from everyone else. */
	hides: ProfileHide[];
	two_factor: boolean;
	display_name: string | null;
	bio: string | null;
	/** A TMDB backdrop path used as the banner when no picture is uploaded. */
	banner_backdrop: string | null;
	/** Which part of the banner shows, as "x% y%". */
	banner_position: string | null;
	/** Which band shows across the top; null follows `banner_position`. */
	banner_top_position?: string | null;
	/** The colour the profile wears, from `PROFILE_COLOURS`, or null for the theme's. */
	profile_color: string | null;
	profile_shade: string | null;
	banner_height: string | null;
	/** Frog ids of titles in the library, in order. */
	pins: { title_id: number }[];
	/** The same titles, to show: any no longer in the library are left out. */
	pinned: { id: number; kind: Kind; name: string; poster_path: string | null }[];
	/** Whether a picture of each kind is uploaded. */
	avatar: boolean;
	banner: boolean;
}

/** The private calendar feed: whether it is on, made when and last read when. */
export interface CalendarFeedStatus {
	on: boolean;
	created_at?: string;
	last_read_at?: string | null;
}

/** Who may see a profile: anyone, anyone signed in, the followers it accepts,
 * whom it follows, nobody else. */
export type ProfileVisibility = 'public' | 'members' | 'followers' | 'following' | 'private';

/** A part of a profile its owner may keep to themself. */
export type ProfileHide = 'library' | 'ratings' | 'stats';

/** Profile fields to change; anything left out stays as it is. */
export interface ProfileEdit {
	public?: boolean;
	visibility?: ProfileVisibility;
	hides?: ProfileHide[];
	display_name?: string;
	bio?: string;
	banner_backdrop?: string;
	banner_position?: string;
	banner_top_position?: string;
	pins?: { title_id: number }[];
	/** Empty for the theme's own colour. */
	profile_color?: string;
	profile_shade?: string;
	/** Empty for short. */
	banner_height?: string;
}

export interface PersonSummary {
	username: string;
	display_name: string | null;
	me: boolean;
	avatar: boolean;
	/** Whether you follow them. */
	following?: boolean;
	/** Whether they follow you. */
	follows_you?: boolean;
	/** They accept their followers, and have not accepted you: a name and a picture. */
	locked?: boolean;
	/** You asked to follow them, and wait for an answer. */
	requested?: boolean;
	/** The badges they show, in their order. */
	badges: HeldBadge[];
}

/** Someone who asks to follow you. */
export interface FollowRequest extends Actor {
	created_at: string;
}

/** A badge as someone holds it, with its pictures' addresses. */
export interface HeldBadge {
	id: number;
	name: string;
	description: string | null;
	awarded_at: string;
	/** Whether it shows on the profile. Always true for anyone but its holder. */
	shown: boolean;
	/** 128 px, for everywhere but opened large. */
	small: string;
	/** 1024 px. */
	large: string;
	/** Given by Frog on its own rather than by hand. */
	automatic?: boolean;
	/** The day it was earned (YYYY-MM-DD), and the title it was earned with. */
	earned_on?: string | null;
	earned_with?: string | null;
	/** Its ladder and step, so only the highest step shows beside a name. */
	ladder?: string | null;
	step?: number | null;
	/** Which part of the badges page it sits in; `given` for one made by hand. */
	group?: BadgeGroup;
	/** Earned only by watches recorded as they happen. */
	moment?: boolean;
	/** 1 (easy) to 5 (legendary); none for a badge given by hand. */
	difficulty?: number | null;
	/** How many steps its ladder has, when it is on one. */
	steps?: number | null;
	/** How many people on this Frog hold it (the badges page only). */
	holders?: number;
	/** For one made here: what earns it on its own. */
	condition?: BadgeCondition | null;
}

/** The parts of the badges page. */
export type BadgeGroup =
	'watching' | 'moments' | 'taste' | 'anime' | 'events' | 'frog' | 'collector' | 'custom' | 'given';

/** What earns a badge made here on its own: a count reaching a number. */
export interface BadgeCondition {
	count: string;
	at: number;
}

/** A badge Frog gives on its own that someone has still to earn. */
export interface LockedBadge {
	id: number;
	name: string;
	description: string | null;
	small: string;
	large: string;
	/** Earned only by watches recorded as they happen. */
	moment: boolean;
	ladder: string | null;
	step: number | null;
	/** How far along, for the holder only and only where it counts in steps. */
	progress: { have: number; need: number } | null;
	group?: BadgeGroup;
	difficulty?: number | null;
	steps?: number | null;
	holders?: number;
	condition?: BadgeCondition | null;
}

/** Everything there is to earn on one profile. */
export interface BadgeBoard {
	earned: HeldBadge[];
	locked: LockedBadge[];
	/** Every badge there is for this account: Frog's own and those given by hand. */
	total: number;
	/** How many people can sign in to this Frog, for "held by 2 of 5". */
	accounts?: number;
}

/** A badge as Administration lists it. */
export interface AdminBadge {
	id: number;
	name: string;
	description: string | null;
	created_at: string;
	updated_at: string;
	/** Account ids of everyone holding it. */
	holders: number[];
	/** Set for a badge Frog gives on its own. */
	rule?: string | null;
	/** For one made here: what earns it on its own, or nothing for by hand only. */
	condition?: BadgeCondition | null;
}

/** A badge Frog would give on its own, held back because its name is taken. */
export interface WaitingBadge {
	key: string;
	name: string;
	description: string;
}

/** What the badge editor saves: the pictures as base64, finished. */
export interface BadgeUpload {
	name: string;
	description: string;
	settings?: Record<string, unknown>;
	large?: string;
	small?: string;
	original?: string;
}

/** One device signed in to your account. */
export interface DeviceSession {
	id: string;
	created_at: string;
	expires_at: string;
	device: string | null;
	/** What kind of device it is on. */
	form: 'phone' | 'tablet' | 'computer';
	current: boolean;
}

/** A token for the browser extension. The token itself is shown once, when made. */
export interface ApiToken {
	id: number;
	name: string;
	created_at: string;
	last_used_at: string | null;
}

export interface AdminUser {
	id: number;
	username: string;
	role: Role;
	disabled: boolean;
	created_at: string;
	titles: number;
	last_sign_in: string | null;
	/** Administrators only: a moderator is not sent an address. */
	email?: string | null;
	/** Whether their email is confirmed; accounts from before email count, with none. */
	verified?: boolean;
}

/** One thing an administrator or a moderator did (`admin-log.ts` words it). */
export interface AdminLogLine {
	id: number;
	by: string | null;
	about: string | null;
	action: string;
	detail: string | null;
	at: string;
}

/** An email domain or a network address no new account may come from. */
export interface SignUpBlock {
	id: number;
	kind: 'domain' | 'address';
	value: string;
	created_at: string;
}

export interface InstanceInfo {
	version: string;
	database_bytes: number;
	accounts: number;
	/** Every title this Frog has come to know. */
	titles?: {
		all: number;
		films: number;
		shows: number;
		manga: number;
		books?: number;
		comics?: number;
	};
	last_backup: { at: string; label: string; pushed: boolean } | null;
}

/** One outcome of the server's own jobs, as its deploy scripts record it. */
export interface ServerEvent {
	at: string;
	kind: 'backup' | 'update' | 'rollback' | 'restore';
	ok: boolean;
	reason: string;
}

/** The latest of each, for the admin page. */
export interface ServerStatus {
	/** False until a backup or an update has run with the deploy scripts. */
	recorded: boolean;
	backup: ServerEvent | null;
	update: ServerEvent | null;
	/** The latest rollback or restore, if there ever was one. */
	rollback: ServerEvent | null;
	/**
	 * Whether the server's deploy scripts are this release's; null when it
	 * cannot be told (nothing recorded yet, or not running from the image).
	 */
	scripts_current: boolean | null;
}

/** The AniList connection as Settings shows it. */
export interface AniListStatus {
	/** False when this Frog has no AniList client set up. */
	available: boolean;
	connected?: boolean;
	name?: string;
	expires_at?: string;
	synced_at?: string | null;
	syncing?: boolean;
	error?: string | null;
	summary?: {
		to_frog: number;
		unsure: number;
		entries: number;
		upcoming?: number;
		repaired?: number;
		/** In the library from AniList alone, with no TMDB title yet. */
		local?: number;
		/** Could not be written this time; tried again next sync. */
		failed?: number;
		/** No longer on the AniList list; kept in Frog. */
		removed?: number;
	} | null;
	unsure?: number;
	/** The last attempt, successful or not. synced_at is the last one that finished. */
	attempted_at?: string | null;
	next_sync_at?: string | null;
	/** AniList refused the token: only connecting again helps. */
	needs_reconnect?: boolean;
	failures?: number;
	interval_minutes?: number;
}

export interface AniListCandidate {
	kind: Kind;
	tmdb_id: number;
	name: string;
	year: string | null;
	poster_path: string | null;
	/** What keeps it from being a sure match. */
	problems?: string[];
}

export interface AniListEntry {
	media_id: number;
	name: string;
	format: string | null;
	episodes: number | null;
	state: 'placed' | 'unsure' | 'ignored';
	candidates: AniListCandidate[];
	outcome: 'matched' | 'not_confident' | 'no_candidate' | 'upcoming' | 'apply_failed';
	/** How it was placed: an id list, the air date, the season before it, your choice… */
	method: string | null;
	confidence: number | null;
	/** Why it is where it is, or why it is not placed. */
	note: string | null;
	manual: boolean;
	/** AniList's release state: FINISHED, RELEASING, NOT_YET_RELEASED, HIATUS, CANCELLED. */
	media_status: string | null;
	start_date: string | null;
	title: {
		/** Frog's id. */
		id: number;
		name: string;
		poster_path: string | null;
		kind: Kind;
		/** TMDB's id: placing is in TMDB's terms. */
		tmdb_id: number | null;
		season: number | null;
		from_episode: number;
	} | null;
	status: string | null;
	progress: number | null;
	/** When Frog next looks for its place. */
	next_try_at?: string | null;
	/** In the library as it is on AniList until it is placed. */
	kept?: { id: number; kind: Kind } | null;
}

export type AniListChoice =
	{ ignore: true } | { kind: Kind; tmdb_id: number; season?: number; from_episode?: number };

export interface ProfileCard {
	id: number;
	kind: Kind;
	name: string;
	poster_path: string | null;
	rating: number | null;
	/** A show someone is watching: how far through it they are. */
	progress?: { watched: number; total: number; by_page?: boolean };
	/** And the episode they are on. */
	next?: { season: number; episode: number; name: string | null };
}

/** A title someone rated, with the seasons they rated of it. */
export interface RatedTitle extends ProfileCard {
	status: Status;
	seasons: { season: number; first_episode: number; rating: number }[];
}

/** Two libraries side by side. */
export interface Comparison {
	taste: { percent: number; shared: number } | null;
	both: {
		title: RatedTitle;
		mine: { status: Status; rating: number | null };
		theirs: { status: Status; rating: number | null };
	}[];
	only_theirs: (ProfileCard & { status: Status })[];
	only_mine: (ProfileCard & { status: Status })[];
	/** Watched together, either of you saying so: newest first. */
	together: (Pick<ProfileCard, 'id' | 'kind' | 'name' | 'poster_path'> & { days: number })[];
}

export interface Profile {
	username: string;
	display_name: string | null;
	bio: string | null;
	/** Left out while the profile is locked. */
	joined?: string;
	public: boolean;
	me: boolean;
	/** Its owner accepts their followers, and has not accepted you: a name and a picture. */
	locked?: boolean;
	/** You asked to follow them, and wait for an answer. */
	requested?: boolean;
	/** Who sees it, on your own profile only. */
	visibility?: ProfileVisibility | null;
	/** What its owner keeps from you; empty on your own. */
	hidden?: ProfileHide[];
	/** Whether you follow them, and they you. */
	following?: boolean;
	follows_you?: boolean;
	/** Whether you muted them. */
	muted?: boolean;
	/** How many follow them, and how many they follow. */
	followers?: number;
	follows?: number;
	/** They have books, and show their bookshelf. */
	bookshelf?: boolean;
	/** Absent on your own profile, and until five rated titles are shared. */
	taste: { percent: number; shared: number } | null;
	avatar: string | null;
	banner: string | null;
	banner_backdrop: string | null;
	banner_position: string | null;
	/** Which band shows across the top; null follows `banner_position`. */
	banner_top_position?: string | null;
	profile_color: string | null;
	profile_shade: string | null;
	/** "tall" or "full", or null for short. */
	banner_height: string | null;
	/** The badges they show, in their order. */
	badges: HeldBadge[];
	/** Null when its owner keeps their stats to themself. */
	stats: {
		films: number;
		episodes: number;
		shows: number;
		/** Chapters and issues read, of every manga and comic in the library. */
		chapters?: number;
		/** Pages read, of every book. */
		pages?: number;
		minutes: number;
		library: number;
		completed: number;
		favourites: number;
		mean_rating: number | null;
		streak: number;
		longest_streak: number;
	} | null;
	genres: { name: string; titles: number }[];
	pinned: ProfileCard[];
	watching: ProfileCard[];
	/** Manga and books under way; empty where the Bookshelf is hidden. */
	reading: ProfileCard[];
	favourites: ProfileCard[];
	recent: ProfileCard[];
}

/** Someone on TMDB, from a search. */
export interface PersonResult {
	id: number;
	name: string;
	profile_path: string | null;
	department: string | null;
	known_for: string[];
	/** The poster of what they are best known for, when they have no photo. */
	stand_in?: string | null;
}

export interface StudioResult {
	id: number;
	name: string;
	logo_path: string | null;
	country: string | null;
	/** The poster of its most popular title, when it has no logo. */
	stand_in?: string | null;
}

/** A character: from a cast list (TMDB), or from AniList for anime. */
/** Filters on a search; the ones a smart shelf has, where they mean the same. */
export interface SearchFilters {
	kind?: Kind;
	genres?: string[];
	from_year?: number | null;
	to_year?: number | null;
	/** 0-100 */
	min_score?: number | null;
	/** Library statuses; `none` is not in the library. */
	statuses?: (Status | 'none')[];
	sort?: 'popular' | 'rating' | 'newest' | 'oldest' | null;
	/** Where it comes from: one ISO 3166 code. */
	country?: string | null;
}

export interface SearchAnswer {
	page: number;
	next_page: number | null;
	/** A person's whole name was typed, and no title's. */
	person_first?: boolean;
	/** The name searched for instead, when nothing answered the words typed. */
	spelled?: string | null;
	results: SearchItem[];
}

/** What other sites score a title. */
export interface TitleScore {
	source: string;
	/** 0-100, whatever the site itself uses. */
	score: number;
	votes: number | null;
}

export interface TitleScores {
	ratings: TitleScore[];
	age_rating: string | null;
}

export interface CharacterResult {
	name: string;
	image: { source: 'tmdb' | 'anilist'; path: string } | null;
	actor: { id: number; name: string } | null;
	title: {
		id?: number | null;
		kind: Kind | null;
		tmdb_id: number | null;
		anilist_id?: number | null;
		name: string | null;
		poster_path: string | null;
	};
}

export interface MoreResults {
	people: PersonResult[];
	studios: StudioResult[];
	characters: CharacterResult[];
	/** From AniList, the only place Frog finds manga. */
	manga: SearchItem[];
	/** AniList's anime by any of their names; TMDB's own come with the titles. */
	anime?: SearchItem[];
	/** AniList is still being asked: the same words again bring the rest. */
	pending?: boolean;
}

export interface StudioDetail {
	id: number;
	name: string | null;
	logo_path: string | null;
	description: string | null;
	headquarters: string | null;
	country: string | null;
	homepage: string | null;
	titles: SearchItem[];
	/** The page after this one, when the studio made more. */
	next_page?: number | null;
}

/** The manga half of Stats: what was read. */
export interface MangaStats {
	year: number | null;
	years: number[];
	/** One row per manga, for narrowing the charts to a picked bar. */
	facts?: import('./stats-filter').MangaFact[];
	totals: {
		manga: number;
		chapters: number;
		completed: number;
		days: number;
		mean_rating: number | null;
		rated: number;
	};
	timeline: { unit: string; chapters: number }[];
	by_status: Partial<Record<Status, number>>;
	genres: { name: string; titles: number }[];
	authors: StatsPerson[];
	ratings: number[];
	top: {
		id: number;
		kind: Kind;
		name: string;
		poster_path: string | null;
		chapters: number;
		rating: number | null;
	}[];
}

/** What the Airing page is narrowed to; every field is optional. */
export interface AiringFilters {
	/** `mine`: only shows in the library. */
	list?: 'mine';
	type?: 'shows' | 'anime' | 'films';
	genre?: string;
	q?: string;
}

/** One show on one Airing day, its first episode that day, or one film out that day; all from TMDB but the time. */
export interface AiringItem {
	kind: 'tv' | 'movie';
	tmdb_id: number;
	/** Frog's id, when the catalog has the show. */
	id: number | null;
	name: string;
	poster_path: string | null;
	network: string | null;
	season: number;
	episode: number;
	episode_name: string | null;
	/** TMDB's `finale` or `mid_season`. */
	episode_type?: string | null;
	/** TMDB's day. */
	air_date: string;
	/** The moment, UTC, when it is known. */
	air_at: string | null;
	/** When its streamer usually puts episodes out, when `air_at` is unknown. */
	usual_at?: string;
	/** More episodes of the show that day. */
	more: number;
	/** A film's TMDB release type: 2 or 3 in cinemas, 4 digital. */
	release_type: number | null;
	in_list: boolean;
}

export interface AiringDay {
	date: string;
	/** Shows that day, with the filters applied. */
	total: number;
	items: AiringItem[];
}

export interface AiringWeek {
	zone: string;
	today: string;
	/** The first and last day that can be shown. */
	first: string;
	last: string;
	from: string;
	/** False until the list has been built once. */
	ready: boolean;
	listed_at: string | null;
	genres: string[];
	days: AiringDay[];
}

/** One title's data moved onto another, as Settings lists it. */
export interface TitleMerge {
	id: number;
	from_id: number;
	from_name: string;
	from_poster: string | null;
	to_id: number;
	to_name: string;
	to_poster: string | null;
	/** Why it happened, in Frog's own words: an AniList placement, a duplicate film. */
	reason: string;
	merged_at: string;
	undone_at: string | null;
}

/** `/api/stats/narrow`: what a pick on Stats keeps of the days and the people. */
export interface StatsNarrow {
	days: number;
	/** Films and shows. */
	streaks?: { longest: Streak; current: Streak };
	people?: { actors: StatsPerson[]; directors: StatsPerson[]; studios: StatsPerson[] };
	/** Manga. */
	authors?: StatsPerson[];
}

/** Someone a people picker can offer: for a recommendation, or a watch together. */
export interface Choosable {
	id: number;
	username: string;
	display_name: string | null;
	/** Has a picture, read from their profile. */
	avatar: boolean;
	/** Already recommended this title to them. */
	sent: boolean;
}

/** Who did something, on a notification. */
export interface Actor {
	username: string;
	display_name: string | null;
	avatar: boolean;
}

export type NoticeKind =
	| 'recommendation'
	| 'added'
	| 'episode'
	| 'film'
	| 'badge'
	| 'update'
	| 'ops'
	| 'together'
	| 'digest'
	| 'event'
	| 'follow'
	| 'follow_request'
	| 'follow_accepted'
	| 'report'
	| 'warning';

/** One line on the Notifications page. */
export interface Notice {
	id: number;
	kind: NoticeKind;
	created_at: string;
	read: boolean;
	payload: Record<string, unknown> | null;
	title: {
		id: number;
		name: string;
		kind: Kind;
		poster_path: string | null;
		/** Where it stands in your library, when it is there. */
		status: Status | null;
	} | null;
	actor: Actor | null;
}

/** Someone named on a watch, as a list shows them. */
export interface Companion {
	id: number;
	username: string;
	display_name: string | null;
	avatar: boolean;
}

export interface DiaryEpisode {
	season_number: number;
	episode_number: number;
	name: string | null;
	rewatch: boolean;
}

/** One title on one day of the diary. */
export interface DiaryEntry {
	day: string;
	watched_at: string;
	/** Frog's id for the title. */
	id: number;
	kind: Kind;
	title: string;
	poster_path: string | null;
	film: boolean;
	count: number;
	rewatch: boolean;
	imported: boolean;
	rating: number | null;
	episodes: DiaryEpisode[];
	/** A manga's chapters read that day. */
	chapters: number[];
	/** A book read by the page: `chapters` holds its first and last. */
	by_page?: boolean;
	/** The volumes those chapters finished, and of which printing. */
	volumes?: number[];
	edition?: string | null;
	/** Who these watches were with. */
	with?: Companion[];
}

/** A title's watches that have no date. */
export interface UndatedEntry {
	id: number;
	kind: Kind;
	title: string;
	poster_path: string | null;
	film: boolean;
	count: number;
	rating: number | null;
}

/** A title recommended to you. */
export interface Recommendation {
	id: number;
	created_at: string;
	note: string | null;
	answered: 'added' | 'dismissed' | null;
	title: {
		id: number;
		name: string;
		kind: Kind;
		poster_path: string | null;
		year: string | null;
		/** Where it stands in your library, when it is there. */
		status: Status | null;
	};
	from: Actor;
}

/** What each account wants to hear about, push and page alike. */
export interface NoticeKinds {
	recommendations: boolean;
	releases: boolean;
	badges: boolean;
	updates: boolean;
	together: boolean;
	digest: boolean;
	events: boolean;
	follows: boolean;
}

/** Which kinds an account hears about, which of them are also emailed, and
 * whether the server sends email at all. */
export interface NoticeWants extends NoticeKinds {
	email: NoticeKinds;
	mail: boolean;
}

/** Rewind: a year, a month of it, or all time (`stats::rewind`). */
export interface Rewind {
	year: number | null;
	month: number | null;
	minutes: number;
	episodes: number;
	films: number;
	/** Days with something watched. */
	days: number;
	top: {
		id: number;
		kind: Kind;
		name: string;
		poster_path: string | null;
		minutes: number;
		watches: number;
	}[];
	/** For a whole year: each month. */
	months?: { month: number; minutes: number; episodes: number; films: number }[];
}

/** The newest badge an account was given in the last two days and has not
 * read about: the achievement card shows it once. */
export interface FreshBadge {
	/** The notification's id. */
	id: number;
	at: string;
	payload: {
		name?: string | null;
		names?: string[];
		count?: number;
		up?: number;
		body?: string;
		username?: string;
		picture?: string | null;
	};
}
