/**
 * What a visitor without an account may read: the front page, search, every
 * title, person and studio, Airing, public profiles, and the pages about the
 * site itself. Anything of their own (library, diary, stats, settings, the
 * People list, comparing) asks them to sign in first. The server decides the same per request; this only spares a
 * page that would load and then be refused.
 */
const OPEN = [
	'/search',
	'/t/',
	'/title/',
	'/person/',
	'/studio/',
	'/calendar',
	'/people/',
	'/airing',
	'/about',
	'/privacy',
	'/terms',
	'/whats-new'
];

/** A prefix ending in "/" opens what is under it, not the page itself. */
export function isOpen(path: string): boolean {
	if (path === '/') return true;
	if (/^\/people\/[^/]+\/compare/.test(path)) return false;
	return OPEN.some((p) =>
		p.endsWith('/') ? path.startsWith(p) : path === p || path.startsWith(`${p}/`)
	);
}
