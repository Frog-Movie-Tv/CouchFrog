import { airDay, viewerZone } from './day';
import { settings } from './settings.svelte';
import type { TitleRef } from './titles';
import type { WhenAnswer } from './when.svelte';
import type {
	AdminLogLine,
	Announcement,
	Role,
	SignUpBlock,
	VolumeSets,
	Issue,
	ComicUniverse,
	DiaryEntry,
	FollowRequest,
	FreshBadge,
	UndatedEntry,
	TitleMerge,
	Rewind,
	Keepers,
	ScoreSeason,
	AdminBadge,
	BadgeCondition,
	BadgeUpload,
	HeldBadge,
	BadgeBoard,
	StatsNarrow,
	Accolade,
	Adaptations,
	EpisodeOrder,
	EpisodeOrderSummary,
	WatchOrder,
	Bookshelf,
	ActivityItem,
	AiringDay,
	AiringFilters,
	AiringWeek,
	AniListChoice,
	AniListEntry,
	AniListStatus,
	MoreResults,
	SearchAnswer,
	SearchFilters,
	TitleScores,
	StudioDetail,
	AuthStatus,
	BecauseRow,
	EventPage,
	EventSummary,
	HomeData,
	ImportSummary,
	Account,
	AdminUser,
	ApiToken,
	CalendarFeedStatus,
	DeviceSession,
	InstanceInfo,
	ServerStatus,
	PersonSummary,
	Profile,
	ProfileEdit,
	MatchResult,
	Kind,
	FeaturedTitle,
	FrontRow,
	Length,
	LibraryItem,
	SharedLibrary,
	PersonDetail,
	SearchItem,
	SeasonDetail,
	FullStats,
	MangaStats,
	EntryRecord,
	Shelf,
	ShelfRules,
	Stats,
	Status,
	TitleDetail,
	TitleHistory,
	RatedTitle,
	Comparison,
	Choosable,
	Companion,
	Notice,
	NoticeWants,
	Recommendation,
	WaitingBadge
} from './types';
import { NAME } from '#lib/brand';
import { signIn } from './sign-in.svelte';

export class ApiError extends Error {
	constructor(
		message: string,
		readonly status: number,
		readonly twoFactor = false
	) {
		super(message);
		this.name = 'ApiError';
	}

	get isAuth() {
		return this.status === 401;
	}
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
	let res: Response;
	try {
		res = await fetch(path, {
			credentials: 'same-origin',
			...init,
			headers: {
				...(init?.body ? { 'content-type': 'application/json' } : {}),
				...init?.headers
			}
		});
	} catch (e) {
		// Called off: a newer request took its place, and nobody is waiting.
		if (init?.signal?.aborted) throw e;
		// Offline, or the backend is down. The caller decides whether to fall
		// back to cached data or show the banner.
		throw new ApiError(`Cannot reach ${NAME}. Are you on the right network?`, 0);
	}

	// Something done while signed out (or after the session ran out): sign in
	// where you are, then the same request goes again, once.
	if (res.status === 401 && wantsSignIn(path, init)) {
		await signIn.ask();
		return request<T>(path, { ...init, retried: true } as RequestInit);
	}

	if (res.status === 204) return undefined as T;

	const text = await res.text();
	const body = text ? safeParse(text) : null;

	if (!res.ok) {
		const detail =
			body && typeof body === 'object' && 'error' in body
				? String((body as { error: unknown }).error)
				: '';
		const twoFactor = !!body && typeof body === 'object' && 'two_factor' in body;
		throw new ApiError(detail || `Request failed (${res.status})`, res.status, twoFactor);
	}

	return body as T;
}

/** An action, not a reading, and not signing in itself; asked once per request. */
function wantsSignIn(path: string, init?: RequestInit) {
	const method = (init?.method ?? 'GET').toUpperCase();
	return (
		method !== 'GET' &&
		!path.startsWith('/api/auth/') &&
		!(init as { retried?: boolean } | undefined)?.retried
	);
}

function safeParse(text: string): unknown {
	try {
		return JSON.parse(text);
	} catch {
		return null;
	}
}

const get = <T>(path: string, signal?: AbortSignal) =>
	request<T>(path, signal ? { signal } : undefined);

/** A request called off because a newer one replaced it: not an error. */
export const isAbort = (e: unknown) => e instanceof DOMException && e.name === 'AbortError';
/** Writes that can earn a badge: a watch, a read, a status, a library change. */
const EARNS = /\/(history|episodes|chapters|library|seasons|diary|rate)\b/;

/** Told after a write that can earn a badge (`inbox.soon`). */
export const afterEarning: { run: (() => void) | null } = { run: null };

const send = <T>(method: string, path: string, body?: unknown) =>
	request<T>(path, { method, body: body === undefined ? undefined : JSON.stringify(body) }).then(
		(answer) => {
			if (method !== 'GET' && EARNS.test(path)) afterEarning.run?.();
			return answer;
		}
	);

/** One step down for each size, used when data saver is on. */
const SMALLER: Record<string, string> = {
	original: 'w1280',
	w1280: 'w780',
	w780: 'w500',
	w500: 'w342',
	w342: 'w185',
	w300: 'w185',
	w185: 'w154',
	w154: 'w92'
};

/** Image proxy. Every poster goes through our own origin, never TMDB directly. */
export function img(path: string | null | undefined, size = 'w342'): string | null {
	if (!path) return null;
	const chosen = settings.current.dataSaver ? (SMALLER[size] ?? size) : size;
	return `/img/${chosen}${path.startsWith('/') ? path : `/${path}`}`;
}

/** One reading of the library: the titles, and what its filters have to offer. */
/** What makes activity for others. */
export interface Shares {
	films: boolean;
	shows: boolean;
	reading: boolean;
}

export interface KeptPerson {
	username: string;
	display_name: string | null;
	avatar: string | null;
}

export interface PrivacyKept {
	shares: Shares;
	blocked: KeptPerson[];
	muted: KeptPerson[];
}

export type ReportReason = 'spam' | 'abuse' | 'impersonation' | 'other';

export interface Report {
	id: number;
	from: string;
	about: string;
	about_id: number;
	about_role: Role;
	about_disabled: boolean;
	/** How many times that account was warned before. */
	warnings: number;
	reason: ReportReason;
	note: string | null;
	at: string;
	handled_at: string | null;
}

export interface LibraryAnswer {
	items: LibraryItem[];
	/** What each status would show with the other filters as they are. */
	counts: Partial<Record<Status, number>>;
	/** Every genre in the library, whatever is filtered. */
	genres: string[];
	/** Your own library only: how many have new episodes (the New chip). */
	fresh?: number;
	/** Your own library only, counted here: what each kind and genre would show. */
	kindCounts?: Record<string, number>;
	genreCounts?: Record<string, number>;
}

export interface LibraryQuery {
	status?: Status;
	/** Films and shows, or manga and books. */
	shelf?: 'watch' | 'read';
	kind?: Kind;
	genre?: string;
	q?: string;
	favourite?: boolean;
	rewatched?: boolean;
	/** Your own library only, answered in the browser: shows with new episodes. */
	fresh?: boolean;
	sort?: 'added' | 'updated' | 'name' | 'rating' | 'release' | 'last_watched';
	order?: 'asc' | 'desc';
	limit?: number;
	offset?: number;
}

type Picked = { title_ids: number[] };

/** What Library's edit mode can do to the titles it has ticked. */
/** One watch of an episode as unticking it cleared it. */
export interface ClearedWatch {
	watched_at: string;
	undated: boolean;
	is_rewatch: boolean;
	source: string;
}

export type BulkAction =
	| ({ action: 'remove' } & Picked)
	| { action: 'restore'; entries: EntryRecord[] }
	| { action: 'unmark'; entries: EntryRecord[] }
	| ({ action: 'watched' } & Picked & WhenAnswer)
	| ({ action: 'status'; status: 'completed' } & Picked & WhenAnswer)
	| ({ action: 'status'; status: Exclude<Status, 'completed'> } & Picked)
	| ({ action: 'favourite'; favourite: boolean } & Picked)
	| ({ action: 'shelf'; shelf_id: number } & Picked)
	| ({
			action: 'add';
			status: Status;
			title_ids?: number[];
			/** Titles Frog may not have yet, by TMDB's id: a studio's. */
			refs?: { kind: 'movie' | 'tv'; tmdb_id: number }[];
	  } & Partial<WhenAnswer>);

/** What adding answers: what came in (undo takes those out) and what was left. */
export interface Added {
	added: number[];
	/** Already in the library, left as they were. */
	skipped: number;
	marked: number;
	/** Asked for as Completed but not out yet: on the Watchlist instead. */
	not_out: number;
}

interface Marked {
	marked: number;
	/** Nothing out yet to have watched. */
	skipped: number;
	/** The titles as they were, for `unmark`. */
	before: EntryRecord[];
}

/** What each action answers. `before` is what undo sends back. */
type BulkAnswer<A extends BulkAction['action'], Finishing extends boolean> = A extends 'watched'
	? Marked
	: A extends 'status'
		? Finishing extends true
			? Marked
			: { before: EntryRecord[] }
		: A extends 'restore' | 'unmark'
			? { restored: number }
			: A extends 'shelf'
				? { added: number }
				: A extends 'add'
					? Added
					: { before: EntryRecord[] };

/** Home's days as they fall where the viewer is, for anything with a time. */
function localHome(home: HomeData): HomeData {
	for (const entry of [home.hero, ...home.continue, ...home.waiting]) {
		if (entry?.next) entry.next.air_date = airDay(entry.next.air_date, entry.next.air_at);
	}
	for (const airing of home.this_week) {
		for (const ep of airing.episodes) ep.air_date = airDay(ep.air_date, ep.air_at);
		airing.air_date = airing.episodes[0]?.air_date ?? airing.air_date;
	}
	return home;
}

function qs(params: Record<string, unknown>): string {
	const search = new URLSearchParams();
	for (const [k, v] of Object.entries(params)) {
		if (v !== undefined && v !== null && v !== '') search.set(k, String(v));
	}
	const s = search.toString();
	return s ? `?${s}` : '';
}

export const api = {
	status: () => get<AuthStatus>('/api/auth/status'),
	setup: (username: string, password: string) =>
		send<{ ok: true }>('POST', '/api/auth/setup', { username, password }),
	login: (
		username: string,
		password: string,
		remember: boolean,
		code?: string,
		turnstile?: string
	) =>
		send<{ ok: true }>('POST', '/api/auth/login', {
			username,
			password,
			remember,
			code,
			turnstile
		}),
	/** A new account, signed in at once; its email is confirmed by a link. */
	signUp: (body: {
		username: string;
		email: string;
		password: string;
		remember: boolean;
		turnstile?: string;
	}) => send<{ ok: true; verify: boolean }>('POST', '/api/auth/signup', body),
	/** The code from the link in the confirmation email. */
	verifyEmail: (code: string) =>
		send<{ ok: true; email: string }>('POST', '/api/auth/verify', { code }),
	resendVerification: () => send<{ ok: true }>('POST', '/api/account/email/resend', {}),
	setEmail: (email: string, password: string) =>
		send<{ ok: true; verify: boolean }>('PUT', '/api/account/email', { email, password }),
	twoFactor: () => get<{ enabled: boolean; recovery_codes_left: number }>('/api/auth/two-factor'),
	startTwoFactor: () =>
		send<{ secret: string; uri: string; qr_svg: string }>('POST', '/api/auth/two-factor/start', {}),
	confirmTwoFactor: (code: string) =>
		send<{ recovery_codes: string[] }>('POST', '/api/auth/two-factor/confirm', { code }),
	disableTwoFactor: (password: string) =>
		send<{ ok: true }>('POST', '/api/auth/two-factor/disable', { password }),
	newRecoveryCodes: (password: string) =>
		send<{ recovery_codes: string[] }>('POST', '/api/auth/two-factor/recovery-codes', {
			password
		}),
	logout: () => send<{ ok: true }>('POST', '/api/auth/logout', {}),

	/** Empties this account's library. There is no undo. */
	clearLibrary: (password: string, confirm: string) =>
		send<{ titles: number; watches: number; shelves: number }>('DELETE', '/api/account/library', {
			password,
			confirm
		}),

	/** A new password from a reset link. Signs nobody in. */
	/** Ask for a reset link by email, by username or confirmed address. */
	forgotPassword: (who: string, turnstile?: string) =>
		send<{ ok: true }>('POST', '/api/auth/forgot', { who, turnstile }),
	resetPassword: (code: string, password: string) =>
		send<{ ok: true }>('POST', '/api/auth/reset', { code, password }),

	account: () => get<Account>('/api/account'),
	changeUsername: (username: string, password: string) =>
		send<{ username: string }>('PUT', '/api/account/username', { username, password }),
	changePassword: (current: string, password: string) =>
		send<{ ok: true; signed_out: number }>('PUT', '/api/account/password', { current, password }),
	sessions: () => get<{ sessions: DeviceSession[] }>('/api/account/sessions'),
	/** Titles whose data was moved onto another, newest first. */
	merges: () => get<{ merges: TitleMerge[] }>('/api/account/merges'),
	undoMerge: (id: number) => send<{ ok: true }>('POST', `/api/account/merges/${id}/undo`),
	/** This device says what it is, when its user agent cannot (an iPad's Safari). */
	setDeviceForm: (form: DeviceSession['form']) =>
		send<{ form: string }>('PUT', '/api/account/device', { form }),
	endSession: (id: string) => send<{ ok: true }>('DELETE', `/api/account/sessions/${id}`),
	endOtherSessions: () => send<{ signed_out: number }>('DELETE', '/api/account/sessions/others'),
	tokens: () => get<{ tokens: ApiToken[] }>('/api/account/tokens'),
	/** `secret` is the token, in this answer and never again. */
	createToken: (name: string) =>
		send<{ token: ApiToken; secret: string }>('POST', '/api/account/tokens', { name }),
	revokeToken: (id: number) => send<{ ok: true }>('DELETE', `/api/account/tokens/${id}`),
	calendarFeed: () => get<CalendarFeedStatus>('/api/account/calendar'),
	/** A new private address; the old one stops working. Shown only now. */
	renewCalendarFeed: () => send<{ on: true; url: string }>('POST', '/api/account/calendar', {}),
	removeCalendarFeed: () => send<{ on: false }>('DELETE', '/api/account/calendar'),
	/** A link that installs the Firefox build from this Frog, good for an hour. */
	extensionLink: () => get<{ url: string }>('/api/extension/link'),
	setProfilePublic: (value: boolean) =>
		send<Account>('PUT', '/api/account/profile', { public: value }),
	updateProfile: (edit: ProfileEdit) => send<Account>('PUT', '/api/account/profile', edit),
	/** The picture goes up as it is; the server checks what it really is. */
	uploadProfileImage: (kind: 'avatar' | 'banner', file: Blob) =>
		request<{ ok: true }>(`/api/account/images/${kind}`, {
			method: 'PUT',
			body: file,
			headers: { 'content-type': file.type || 'application/octet-stream' }
		}),
	removeProfileImage: (kind: 'avatar' | 'banner') =>
		send<{ ok: true }>('DELETE', `/api/account/images/${kind}`),
	deleteAccount: (password: string) => send<{ ok: true }>('DELETE', '/api/account', { password }),

	adminUsers: (q = '') =>
		get<{ users: AdminUser[] }>(`/api/admin/users${q ? `?q=${encodeURIComponent(q)}` : ''}`),
	clearProfile: (id: number) =>
		send<{ ok: true }>('POST', `/api/admin/users/${id}/clear-profile`, {}),
	updateUser: (id: number, patch: { role?: Role; disabled?: boolean }) =>
		send<{ id: number; role: AdminUser['role']; disabled: boolean }>(
			'PUT',
			`/api/admin/users/${id}`,
			patch
		),
	deleteUser: (id: number) => send<{ ok: true }>('DELETE', `/api/admin/users/${id}`),
	/** Give an account an address, confirmed on the administrator's word. */
	setUserEmail: (id: number, email: string) =>
		send<{ id: number; email: string; verified: boolean }>('PUT', `/api/admin/users/${id}/email`, {
			email
		}),
	/** Have a reset link sent to the account's own address. */
	sendUserReset: (id: number) =>
		send<{ sent: true; email: string }>('POST', `/api/admin/users/${id}/reset-mail`, {}),
	badges: () => get<{ badges: AdminBadge[]; waiting: WaitingBadge[] }>('/api/admin/badges'),
	badge: (id: number) =>
		get<{ badge: AdminBadge; settings: Record<string, unknown> }>(`/api/admin/badges/${id}`),
	createBadge: (badge: BadgeUpload) => send<{ id: number }>('POST', '/api/admin/badges', badge),
	updateBadge: (id: number, badge: BadgeUpload) =>
		send<{ id: number }>('PUT', `/api/admin/badges/${id}`, badge),
	/** Answers everything the badge was, which is what undo sends back. */
	deleteBadge: (id: number) => send<{ removed: unknown }>('DELETE', `/api/admin/badges/${id}`),
	restoreBadge: (removed: unknown) =>
		send<{ id: number }>('POST', '/api/admin/badges/restore', { removed }),
	badgeImage: (id: number, size: 'large' | 'small', version: string) =>
		`/api/admin/badges/${id}/images/${size}?v=${encodeURIComponent(version)}`,
	badgeOriginal: (id: number) => `/api/admin/badges/${id}/original`,
	setBadgeCondition: (id: number, condition: BadgeCondition | null) =>
		send<{ id: number }>('PUT', `/api/admin/badges/${id}/condition`, { condition }),
	giveBadge: (id: number, userId: number) =>
		send<{ ok: true }>('PUT', `/api/admin/badges/${id}/holders/${userId}`, {}),
	takeBadge: (id: number, userId: number) =>
		send<{ ok: true }>('DELETE', `/api/admin/badges/${id}/holders/${userId}`),
	myBadges: () => get<{ badges: HeldBadge[] }>('/api/account/badges'),
	arrangeBadges: (badges: { id: number; shown: boolean }[]) =>
		send<{ badges: HeldBadge[] }>('PUT', '/api/account/badges', { badges }),
	instance: () => get<InstanceInfo>('/api/admin/instance'),
	server: () => get<ServerStatus>('/api/admin/server'),
	/** Tell a member what has to change, in their notifications and by email. */
	warn: (id: number, message: string) =>
		send<{ ok: true }>('POST', `/api/admin/users/${id}/warn`, { message }),
	/** What administrators did, newest first, or what came before a line. */
	adminLog: (before?: number) =>
		get<{ lines: AdminLogLine[]; more: boolean }>(
			`/api/admin/log${before === undefined ? '' : `?before=${before}`}`
		),
	/** One line over every page, until `endsAt` or until it is taken down. */
	announce: (text: string, endsAt: string | null) =>
		send<{ announcement: Announcement }>('PUT', '/api/admin/announcement', {
			text,
			ends_at: endsAt
		}),
	takeDownAnnouncement: () => send<{ announcement: null }>('DELETE', '/api/admin/announcement'),
	signUpBlocks: () => get<{ blocks: SignUpBlock[] }>('/api/admin/sign-up-blocks'),
	blockSignUps: (value: string) =>
		send<{ block: SignUpBlock }>('POST', '/api/admin/sign-up-blocks', { value }),
	allowSignUps: (id: number) => send<{ ok: true }>('DELETE', `/api/admin/sign-up-blocks/${id}`),

	anilist: () => get<AniListStatus>('/api/anilist'),
	anilistConnect: () => send<{ url: string }>('POST', '/api/anilist/connect', {}),
	anilistSync: () => send<{ syncing: true }>('POST', '/api/anilist/sync', {}),
	anilistDisconnect: () => send<{ ok: true }>('DELETE', '/api/anilist'),
	anilistEntries: () => get<{ entries: AniListEntry[] }>('/api/anilist/entries'),
	anilistChoose: (mediaId: number, choice: AniListChoice) =>
		send<{ ok: true }>('PUT', `/api/anilist/entries/${mediaId}`, choice),

	/** You, who you follow and who follows you; or, with words, anyone by that name. */
	profiles: (q = '', signal?: AbortSignal) =>
		get<{ profiles: PersonSummary[] }>(
			q ? `/api/profiles?q=${encodeURIComponent(q)}` : '/api/profiles',
			signal
		),
	block: (username: string) =>
		send<{ blocked: true }>('PUT', `/api/profiles/${encodeURIComponent(username)}/block`, {}),
	unblock: (username: string) =>
		send<{ blocked: false }>('DELETE', `/api/profiles/${encodeURIComponent(username)}/block`),
	mute: (username: string) =>
		send<{ muted: true }>('PUT', `/api/profiles/${encodeURIComponent(username)}/mute`, {}),
	unmute: (username: string) =>
		send<{ muted: false }>('DELETE', `/api/profiles/${encodeURIComponent(username)}/mute`),
	report: (username: string, reason: ReportReason, note?: string) =>
		send<{ reported: true }>('POST', `/api/profiles/${encodeURIComponent(username)}/report`, {
			reason,
			note
		}),
	/** Which kinds make activity, and whom this account blocked or muted. */
	privacy: () => get<PrivacyKept>('/api/account/privacy'),
	setShares: (shares: Shares) =>
		send<{ shares: Shares }>('PUT', '/api/account/privacy/shares', shares),
	reports: () => get<{ reports: Report[] }>('/api/admin/reports'),
	setReport: (id: number, handled: boolean) =>
		send<{ handled: boolean }>('PUT', `/api/admin/reports/${id}`, { handled }),
	/** Follow someone, or ask to when they accept their followers. */
	follow: (username: string) =>
		send<{ following: boolean; requested: boolean }>(
			'PUT',
			`/api/profiles/${encodeURIComponent(username)}/follow`,
			{}
		),
	/** Stop following, or take back having asked. */
	unfollow: (username: string) =>
		send<{ following: boolean; requested: boolean }>(
			'DELETE',
			`/api/profiles/${encodeURIComponent(username)}/follow`
		),
	/** Accept or decline someone who asks to follow you. */
	answerFollow: (username: string, accept: boolean) =>
		send<{ accepted: boolean }>(
			accept ? 'PUT' : 'DELETE',
			`/api/profiles/${encodeURIComponent(username)}/request`,
			{}
		),
	removeFollower: (username: string) =>
		send<{ follows_you: boolean }>(
			'DELETE',
			`/api/profiles/${encodeURIComponent(username)}/follower`
		),
	profile: (username: string) => get<Profile>(`/api/profiles/${encodeURIComponent(username)}`),
	profileRatings: (username: string) =>
		get<{ ratings: RatedTitle[] }>(`/api/profiles/${encodeURIComponent(username)}/ratings`),
	profileBadges: (username: string) =>
		get<BadgeBoard>(`/api/profiles/${encodeURIComponent(username)}/badges`),
	profileCompare: (username: string) =>
		get<Comparison>(`/api/profiles/${encodeURIComponent(username)}/compare`),
	profileLibrary: (username: string, query: LibraryQuery) =>
		get<SharedLibrary>(
			`/api/profiles/${encodeURIComponent(username)}/library${qs(query as Record<string, unknown>)}`
		),

	search: (q: string, page = 1, filters: SearchFilters = {}, signal?: AbortSignal) =>
		get<SearchAnswer>(
			`/api/search${qs({
				q,
				page,
				kind: filters.kind,
				genres: filters.genres?.join(','),
				from_year: filters.from_year,
				to_year: filters.to_year,
				min_score: filters.min_score,
				statuses: filters.statuses?.join(','),
				sort: filters.sort,
				country: filters.country
			})}`,
			signal
		),
	searchGenres: () => get<{ genres: string[] }>('/api/search/genres'),
	/** Any film's or show's wide pictures, for a profile banner. */
	titleBackdrops: (kind: Kind, tmdbId: number) =>
		get<{ backdrops: string[] }>(`/api/search/backdrops/${kind}/${tmdbId}`),
	scores: (id: number) => get<TitleScores>(`/api/t/${id}/scores`),
	keepers: (id: number) => get<Keepers>(`/api/t/${id}/keepers`),
	episodeScores: (id: number) => get<{ seasons: ScoreSeason[] }>(`/api/t/${id}/episode-scores`),
	/** Before anything is typed: films and shows, or `kind`'s own list. */
	trending: (
		list: 'trending' | 'top' = 'trending',
		page = 1,
		kind?: 'anime' | 'manga' | 'books' | 'comics'
	) =>
		get<{ results: SearchItem[]; next_page?: number | null }>(
			`/api/discover/trending${qs({ list: list === 'top' ? 'top' : undefined, page: page > 1 ? page : undefined, kind })}`
		),
	/** People, studios, characters and manga; it asks AniList, which takes
	 *  one call at a time, so it is asked once typing pauses (`MORE_PAUSE`). */
	searchMore: (q: string, signal?: AbortSignal) =>
		get<MoreResults>(`/api/search/more${qs({ q })}`, signal),
	/** Manga alone, asked beside `searchMore`: AniList answers well before
	 *  the people and studios that request also waits for. */
	searchManga: (q: string, signal?: AbortSignal) =>
		get<{ manga: SearchItem[]; pending?: boolean; spelled?: string | null }>(
			`/api/search/manga${qs({ q })}`,
			signal
		),
	/** English books, apart from the rest of a search. `kept` asks only for
	 *  the books already kept on the server, which answers at once; without it
	 *  Open Library is asked too. `pending` says more is on its way, and
	 *  `spelled` names the words the books answer when nothing answered the
	 *  words typed. */
	searchBooks: (q: string, signal?: AbortSignal, kept = false) =>
		get<{ books: SearchItem[]; pending?: boolean; spelled?: string }>(
			`/api/search/books${qs({ q, kept: kept ? 1 : undefined })}`,
			signal
		),
	/** A comic's issues in reading order, or its `volumes` where it is a series
	 *  of books; `pending` while it is asked. */
	issues: (id: number) =>
		get<{ issues: Issue[]; volumes?: boolean; pending?: boolean }>(`/api/t/${id}/issues`),

	/** A comic's universe and its series in the order they began. */
	comicUniverse: (id: number) =>
		get<{ order: ComicUniverse | null; pending?: boolean }>(`/api/t/${id}/universe`),

	/** Comics by name, from Metron: one card per series, its issues inside.
	 *  `pending` while it is still asked. */
	searchComics: (q: string, signal?: AbortSignal) =>
		get<{ comics: SearchItem[]; pending?: boolean }>(`/api/search/comics${qs({ q })}`, signal),
	/** A manga's collected volumes, one set per edition (Deluxe, Omnibus…). */
	volumes: (id: number) => get<VolumeSets>(`/api/t/${id}/volumes`),
	/** Follow a manga in one of its printings, or in its own volumes (0). */
	followEdition: (id: number, edition: number) =>
		send<{ edition: number }>('PUT', `/api/t/${id}/edition`, { edition }),
	/**
	 * Read up to the end of a volume of one printing (null for the one
	 * followed), or from it on not read.
	 * A manga not in the library goes in; `before` is what `unmark` puts
	 * back, empty when it was not there.
	 */
	tickVolume: (id: number, edition: number | null, volume: number, read: boolean) =>
		send<{ item: LibraryItem; before: EntryRecord[] }>('PUT', `/api/t/${id}/volume`, {
			edition,
			volume,
			read
		}),
	studio: (id: number, page = 1) =>
		get<StudioDetail>(`/api/studios/${id}${qs({ page: page > 1 ? page : undefined })}`),

	home: () => get<HomeData>('/api/home').then(localHome),
	because: () => get<{ rows: BecauseRow[] }>('/api/home/because'),
	/** Trending this week and not in your library, for the hero. */
	featured: () => get<{ items: FeaturedTitle[] }>('/api/home/featured'),
	/** The front page's rows, for anyone: what is trending and popular. */
	front: () => get<{ rows: FrontRow[] }>('/api/front'),
	/** More like a title, a page at a time: what "View more" lists. */
	moreLike: (titleId: number, page: number) =>
		get<{ seed: { id: number; name: string }; items: SearchItem[]; next_page: number | null }>(
			`/api/t/${titleId}/more${qs({ page })}`
		),
	activity: () => get<{ items: ActivityItem[] }>('/api/home/activity'),

	events: () => get<{ events: EventSummary[]; all_hidden?: boolean }>('/api/events'),
	event: (slug: string) => get<EventPage>(`/api/events/${encodeURIComponent(slug)}`),
	/** Off Home and no reminders; the page stays. */
	hideEvent: (slug: string) =>
		send<{ hidden: boolean }>('PUT', `/api/events/${encodeURIComponent(slug)}/hidden`, {}),
	showEvent: (slug: string) =>
		send<{ hidden: boolean }>('DELETE', `/api/events/${encodeURIComponent(slug)}/hidden`),
	/** Every event, now and to come, off Home and quiet; or all back. */
	hideAllEvents: (hidden: boolean) =>
		send<{ all_hidden: boolean }>(
			hidden ? 'PUT' : 'DELETE',
			'/api/events-hidden',
			hidden ? {} : undefined
		),
	/** The confetti played here; `first` is false when another device played it. */
	eventSeen: (slug: string) =>
		send<{ first: boolean }>('POST', `/api/events/${encodeURIComponent(slug)}/seen`, {}),
	adminEvents: () => get<{ events: EventSummary[]; removed?: EventSummary[] }>('/api/admin/events'),
	setEventOn: (slug: string, on: boolean) =>
		send<{ on: boolean }>('PUT', `/api/admin/events/${encodeURIComponent(slug)}/state`, { on }),
	pinEvent: (slug: string, at: string | null) =>
		send<{ pinned: boolean }>('PUT', `/api/admin/events/${encodeURIComponent(slug)}/pin`, { at }),
	/** An event from a title: Frog's own id, or a search result's provider id. */
	removeEvent: (slug: string) =>
		send<{ removed: boolean }>('DELETE', `/api/admin/events/${encodeURIComponent(slug)}`),
	restoreEvent: (slug: string) =>
		send<{ removed: boolean }>('PUT', `/api/admin/events/${encodeURIComponent(slug)}/restore`),
	/** Everyone's activity, all of it, a page before `before` at a time. */
	allActivity: (before?: string | null, who: 'everyone' | 'following' = 'everyone') =>
		get<{ items: ActivityItem[]; next: string | null }>(
			`/api/activity${qs({ before: before ?? undefined, who })}`
		),

	matchImport: (items: unknown[]) =>
		send<{ results: MatchResult[] }>('POST', '/api/import/match', { items }),

	applyImport: (items: unknown[], onConflict: 'skip' | 'overwrite' | 'merge') =>
		send<ImportSummary>('POST', '/api/import/apply', { items, on_conflict: onConflict }),

	/** Whether the bookshelf shows, and how many books are on it. */
	bookshelf: () => get<Bookshelf>('/api/bookshelf'),
	hideBookshelf: (hidden: boolean) => send<Bookshelf>('PUT', '/api/bookshelf', { hidden }),
	profileBookshelf: (username: string, query: LibraryQuery) =>
		get<SharedLibrary>(
			`/api/profiles/${encodeURIComponent(username)}/bookshelf${qs(query as Record<string, unknown>)}`
		),
	library: (query: LibraryQuery = {}) =>
		get<LibraryAnswer>(`/api/library${qs(query as Record<string, unknown>)}`),
	/** One action on many titles, in one request. */
	bulk: <B extends BulkAction>(body: B) =>
		send<BulkAnswer<B['action'], B extends { status: 'completed' } ? true : false>>(
			'POST',
			'/api/library/bulk',
			body
		),
	stats: () => get<Stats>('/api/library/stats'),
	shelves: () => get<{ shelves: Shelf[] }>('/api/shelves'),
	shelf: (id: number) =>
		get<{
			shelf: Shelf;
			items: LibraryItem[];
			lengths: Record<string, Length>;
			/** Which of its films and shows are anime, by id. */
			anime: number[];
		}>(`/api/shelves/${id}`),
	createShelf: (body: {
		name: string;
		kind: Shelf['kind'];
		rules?: ShelfRules;
		title_ids?: number[];
	}) => send<{ shelf: Shelf }>('POST', '/api/shelves', body),
	updateShelf: (id: number, body: { name?: string; rules?: ShelfRules }) =>
		send<{ shelf: Shelf }>('PUT', `/api/shelves/${id}`, body),
	/** Returns what it takes to put the shelf back. */
	deleteShelf: (id: number) =>
		send<{ name: string; kind: Shelf['kind']; rules: ShelfRules; title_ids: number[] }>(
			'DELETE',
			`/api/shelves/${id}`
		),
	reorderShelves: (ids: number[]) => send<{ ok: true }>('PUT', '/api/shelves/order', { ids }),
	addToShelf: (id: number, titleId: number) =>
		send<{ ok: true }>('POST', `/api/shelves/${id}/items`, { title_id: titleId }),
	removeFromShelf: (id: number, titleId: number) =>
		send<{ ok: true }>('DELETE', `/api/shelves/${id}/items/${titleId}`),
	reorderShelf: (id: number, titleIds: number[]) =>
		send<{ ok: true }>('PUT', `/api/shelves/${id}/items/order`, { title_ids: titleIds }),
	titleShelves: (titleId: number) =>
		get<{ shelves: { id: number; name: string; on: boolean; count?: number }[] }>(
			`/api/t/${titleId}/shelves`
		),
	notifications: (before?: number) =>
		get<{
			items: Notice[];
			next: number | null;
			for_you: Recommendation[] | null;
			follow_requests?: FollowRequest[];
			unread: number;
		}>(`/api/notifications${before ? `?before=${before}` : ''}`),
	unread: () =>
		get<{ unread: number; badge: FreshBadge | null; announcement?: Announcement | null }>(
			'/api/notifications/unread'
		),
	/** Off the page: one, or every one. Undo puts them back by id. */
	removeNotice: (id: number) =>
		send<{ ids: number[]; unread: number }>('DELETE', `/api/notifications/${id}`),
	clearNotices: () => send<{ ids: number[]; unread: number }>('DELETE', '/api/notifications'),
	restoreNotices: (ids: number[]) =>
		send<{ unread: number }>('POST', '/api/notifications/restore', { ids }),
	markRead: (ids: number[] = []) =>
		send<{ unread: number }>('POST', '/api/notifications/read', { ids }),
	noticeWants: () => get<NoticeWants>('/api/notifications/settings'),
	setNoticeWants: (wants: NoticeWants) =>
		send<NoticeWants>('PUT', '/api/notifications/settings', wants),
	/** Who may be chosen: for a recommendation (marking who has this title already), or a watch. */
	choosable: (purpose: 'recommend' | 'together', titleId?: number) =>
		get<{ people: Choosable[] }>(
			`/api/people/choosable?for=${purpose}${titleId ? `&title_id=${titleId}` : ''}`
		),
	recommend: (titleId: number, to: number[], note: string | null) =>
		send<{ told: number }>('POST', `/api/t/${titleId}/recommend`, { to, note }),
	answerRecommendation: (id: number, answer: 'added' | 'dismissed' | null) =>
		send<{ ok: true }>('POST', `/api/recommendations/${id}/answer`, { answer }),
	/** Who a show is being watched with now. */
	togetherOf: (titleId: number) => get<{ with: Companion[] }>(`/api/t/${titleId}/together`),
	setTogether: (titleId: number, ids: number[]) =>
		send<{ with: Companion[] }>('PUT', `/api/t/${titleId}/together`, { with: ids }),
	/** The diary, newest first: all of it, titles by name, or one title. */
	diary: (find: { q?: string; title_id?: number; limit?: number; offset?: number }) =>
		get<{ entries: DiaryEntry[]; total: number; undated: number }>(`/api/diary${qs(find)}`),
	/** Watches with no date, one entry per title, by name. */
	diaryUndated: (find: { q?: string; limit?: number; offset?: number }) =>
		get<{ entries: UndatedEntry[] }>(`/api/diary/undated${qs(find)}`),
	/** Who one diary day's watches of a title were with. */
	setDiaryWith: (body: { title_id: number; day: string; film: boolean; with: number[] }) =>
		send<{ with: Companion[] }>('PUT', '/api/diary/with', body),
	answerTogether: (id: number, action: 'add' | 'not_me', status?: Status) =>
		send<{ copied?: number }>('POST', `/api/notifications/${id}/together`, { action, status }),
	pushStatus: () => get<{ public_key: string; devices: number }>('/api/push'),
	/** With this browser's zone, which says when midnight is for a day with no time. */
	pushSubscribe: (subscription: PushSubscriptionJSON) =>
		send<{ ok: true }>('POST', '/api/push/subscribe', {
			...subscription,
			time_zone: viewerZone()
		}),
	pushUnsubscribe: (endpoint: string) =>
		send<{ ok: true }>('POST', '/api/push/unsubscribe', { endpoint }),
	/** Seven days of the Airing page from `from`, a day's first shows each. */
	airing: (filters: AiringFilters, from?: string) =>
		get<AiringWeek>(`/api/airing${qs({ ...filters, from, tz: viewerZone() })}`),
	/** More of one Airing day, for "Show more". */
	airingDay: (filters: AiringFilters, date: string, offset: number) =>
		get<AiringDay>(`/api/airing/day${qs({ ...filters, date, offset, tz: viewerZone() })}`),
	fullStats: (year?: number) => get<FullStats>(`/api/stats${qs({ year })}`),
	/** Days, streaks and people for the titles a pick on Stats keeps. */
	/** All time, a year, or a month of one. */
	rewind: (year?: number, month?: number) =>
		get<Rewind>(`/api/stats/rewind${year ? `?year=${year}${month ? `&month=${month}` : ''}` : ''}`),
	statsNarrow: (
		half: 'watching' | 'manga' | 'books' | 'comics',
		ids: number[],
		year?: number,
		unit?: string
	) => get<StatsNarrow>(`/api/stats/narrow${qs({ half, year, unit, ids: ids.join(',') })}`),
	mangaStats: (year?: number) => get<MangaStats>(`/api/stats/manga${qs({ year })}`),
	bookStats: (year?: number) => get<MangaStats>(`/api/stats/books${qs({ year })}`),
	comicStats: (year?: number) => get<MangaStats>(`/api/stats/comics${qs({ year })}`),
	/** How many chapters a book has, as its readers count them. */
	/** How many pages a book has, for one that came without a length. */
	setPages: (titleId: number, pages: number) =>
		send<{ pages: number }>('PUT', `/api/t/${titleId}/pages`, { pages }),
	setChapters: (titleId: number, chapters: number | null) =>
		send<{ chapters: number | null }>('PUT', `/api/t/${titleId}/chapters`, { chapters }),
	/** What a title was made from, and what was made from it. */
	adaptations: (titleId: number) => get<Adaptations>(`/api/t/${titleId}/adaptations`),
	/** The franchise a title is part of, in order, with the viewer's progress. */
	watchOrder: (titleId: number) => get<WatchOrder>(`/api/t/${titleId}/watch-order`),
	/** TMDB's other orders for a show's episodes (DVD, story, production…). */
	episodeOrders: (titleId: number) =>
		get<{ orders: EpisodeOrderSummary[] }>(`/api/t/${titleId}/episode-orders`),
	episodeOrder: (titleId: number, group: string) =>
		get<EpisodeOrder>(`/api/t/${titleId}/episode-orders/${encodeURIComponent(group)}`),
	linkAdaptation: (titleId: number, other: number) =>
		send<Adaptations>('POST', `/api/t/${titleId}/adaptations`, { title_id: other }),
	unlinkAdaptation: (titleId: number, provider: string, key: string) =>
		send<Adaptations>('DELETE', `/api/t/${titleId}/adaptations${qs({ provider, key })}`),

	/** A title as a provider names it (`tv/1399`, `anilist/21`): opens it, and the answer carries Frog's id. */
	titleAt: (
		kind: Kind | 'anilist' | 'openlibrary' | 'hardcover' | 'hardcover-series' | 'metron',
		id: number
	) => get<TitleDetail>(`/api/titles/${kind}/${id}`),
	/** A title by Frog's id. Everything below goes by it too. */
	title: (titleId: number) =>
		get<TitleDetail>(`/api/t/${titleId}`).then((t) => {
			if (t.next_up) t.next_up.air_date = airDay(t.next_up.air_date, t.next_up.air_at);
			return t;
		}),
	season: (titleId: number, season: number) =>
		get<SeasonDetail>(`/api/t/${titleId}/seasons/${season}`).then((s) => {
			for (const ep of s.episodes) ep.air_date = airDay(ep.air_date, ep.air_at);
			return s;
		}),
	person: (id: number) => get<PersonDetail>(`/api/person/${id}`),
	/** What a film or a show won and was nominated for; asked apart from its page. */
	awards: (titleId: number) => get<{ awards: Accolade[] }>(`/api/t/${titleId}/awards`),
	personAwards: (id: number) => get<{ awards: Accolade[] }>(`/api/person/${id}/awards`),

	track: (
		titleId: number,
		patch: {
			status?: Status;
			rating?: number | null;
			favourite?: boolean;
			notes?: string | null;
			notify?: boolean;
			/** Kept out of everything anyone else sees. */
			private?: boolean;
			/** Chapters read, for a manga. */
			progress?: number;
		}
	) => send<{ item: LibraryItem }>('PUT', `/api/t/${titleId}/library`, patch),

	/** Move the day a title was started or finished; answers its history. */
	moveDay: (titleId: number, edge: 'started' | 'finished', day: string) =>
		send<{ history: TitleHistory }>('PUT', `/api/t/${titleId}/history`, { edge, day }),

	untrack: (titleId: number) => send<{ ok: true }>('DELETE', `/api/t/${titleId}/library`),

	/** Watched it again: another watch of a film, another time through a show. */
	rewatch: (titleId: number, body: { watched_at?: string; undated?: boolean }) =>
		send<{ history: TitleHistory | null }>('POST', `/api/t/${titleId}/rewatch`, body),
	/** Take back the last time through; `taken` is what Undo sends back. */
	takeBackRewatch: (titleId: number) =>
		send<{ history: TitleHistory | null; taken: unknown }>('DELETE', `/api/t/${titleId}/rewatch`),
	restoreRewatch: (titleId: number, taken: unknown) =>
		send<{ history: TitleHistory | null }>('POST', `/api/t/${titleId}/rewatch/restore`, taken),

	/**
	 * `at` puts back a watch exactly as it was, for undo; `restore` puts back
	 * every watch an untick cleared, which it answers with.
	 */
	setEpisodeWatched: (
		titleId: number,
		season: number,
		episode: number,
		watched: boolean,
		at?: { watched_at: string | null; undated: boolean },
		restore?: ClearedWatch[]
	) =>
		send<{ item: LibraryItem; cleared?: ClearedWatch[] }>(
			'POST',
			`/api/t/${titleId}/episodes/${season}/${episode}/watch`,
			{
				watched,
				watched_at: at?.watched_at ?? undefined,
				undated: at?.undated ?? false,
				restore: restore ?? []
			}
		),

	/** A season, or with `range` one AniList part of it, by TMDB's episode numbers. */
	setSeasonWatched: (
		titleId: number,
		season: number,
		watched: boolean,
		when?: WhenAnswer,
		range?: { from: number; to: number }
	) =>
		send<{ item: LibraryItem }>('POST', `/api/t/${titleId}/episodes/${season}/watch`, {
			watched,
			...when,
			...range
		}),

	setShowWatched: (titleId: number, watched: boolean, when?: WhenAnswer) =>
		send<{ item: LibraryItem }>('POST', `/api/t/${titleId}/episodes/watch`, {
			watched,
			...when,
			extras: undefined,
			specials: when?.extras
		}),

	redateDiary: (titleId: number, day: string, when: WhenAnswer) =>
		send<{ changed: number }>('POST', '/api/diary/redate', { title_id: titleId, day, ...when }),

	rateSeason: (titleId: number, season: number, firstEpisode: number, rating: number | null) =>
		send<{ ok: true }>('PUT', `/api/t/${titleId}/seasons/${season}/rating`, {
			rating,
			first_episode: firstEpisode
		}),

	setEpisodeState: (
		titleId: number,
		season: number,
		episode: number,
		state: { notes: string | null }
	) => send<{ ok: true }>('PUT', `/api/t/${titleId}/episodes/${season}/${episode}/state`, state)
};

/**
 * How long a search field waits after a key before it asks: long enough that
 * a quick burst of keys asks once, short enough that results follow typing.
 */
export const SEARCH_PAUSE = 60;

/**
 * The same for a search that reaches AniList (manga, characters). AniList is
 * asked one call at a time, so a call a key would queue behind the keys
 * before it and answer long after; this asks once typing pauses.
 */
export const MORE_PAUSE = 350;

/**
 * Frog's id for a title, opening it by its provider's address first if Frog
 * does not have it yet (a search result, a credit).
 */
export async function frogId(t: TitleRef): Promise<number> {
	if (t.id) return t.id;
	if (t.kind && t.tmdb_id) return (await api.titleAt(t.kind, t.tmdb_id)).item.id;
	if (t.anilist_id) return (await api.titleAt('anilist', t.anilist_id)).item.id;
	if (t.openlibrary_id) return (await api.titleAt('openlibrary', t.openlibrary_id)).item.id;
	if (t.hardcover_id) return (await api.titleAt('hardcover', t.hardcover_id)).item.id;
	if (t.metron_id) return (await api.titleAt('metron', t.metron_id)).item.id;
	if (t.hardcover_series_id) {
		return (await api.titleAt('hardcover-series', t.hardcover_series_id)).item.id;
	}
	throw new Error('That title cannot be found.');
}
