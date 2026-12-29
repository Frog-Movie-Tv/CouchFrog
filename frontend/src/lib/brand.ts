/**
 * The brand, from `brand.json` at the root of the repository: the one file a
 * rename touches. The backend reads the same file at compile time
 * (`backend/build.rs`), and `npm run icons` draws the logos from it.
 *
 * Addresses are not here: they belong to an instance, so the server reads
 * them from its environment and hands them over in `/api/health`.
 */
// No CSS here: the service worker and the node tests import this too. The
// faces themselves are declared in app.css.
import brand from '../../../brand.json' with { type: 'json' };

export type WordmarkFont = keyof typeof brand.fonts;

export interface FontChoice {
	id: WordmarkFont;
	family: string;
	weight: number;
	tracking: number;
}

export const BRAND = brand;
export const NAME: string = brand.name;
/** Who makes it: the organisation behind the product. */
export const ORGANISATION: string = brand.organisation;
/** The public repository, since the code is open source. */
export const REPOSITORY: string = brand.repository;

export const FONTS: FontChoice[] = (Object.keys(brand.fonts) as WordmarkFont[]).map((id) => ({
	id,
	...brand.fonts[id]
}));

/** "two" colours the name's second half in the frog's green; "one" keeps it all text. */
export const TONE: 'one' | 'two' = brand.wordmarkTone === 'one' ? 'one' : 'two';

export const WORDMARK: FontChoice = FONTS.find((f) => f.id === brand.wordmark) ?? FONTS[0];

/** A CSS font-family for a candidate, falling back on the app's own type. */
export function family(font: FontChoice): string {
	return `'${font.family}', var(--font-display)`;
}

/** The front page's title for a visitor, as the server writes it in the head. */
export const FRONT_TITLE = `${brand.name} · ${brand.front}`;

/** "Library · CouchFrog", or the name alone. */
export function pageTitle(name?: string | null): string {
	return name ? `${name} · ${NAME}` : NAME;
}

/**
 * The wordmark split where the name changes case ("Couch" + "Frog"), so the
 * logo can colour its second half. A name with no inner capital stays whole.
 */
export function wordParts(name: string = NAME): [string, string] {
	const at = name.slice(1).search(/[A-Z]/);
	return at < 0 ? [name, ''] : [name.slice(0, at + 1), name.slice(at + 1)];
}

/** Writes the wordmark's face onto the page, once, as the app starts. */
export function applyBrand(root: HTMLElement = document.documentElement): void {
	root.style.setProperty('--font-wordmark', family(WORDMARK));
	root.style.setProperty('--wordmark-weight', String(WORDMARK.weight));
	root.style.setProperty('--wordmark-tracking', `${WORDMARK.tracking}em`);
}
