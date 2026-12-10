import { page } from '$app/state';
import { replaceState } from '$app/navigation';

/**
 * The address the browser shows. A shallow navigation, which is how Search and
 * Library keep their filters in the address, leaves `page.url` on the route's
 * own address and puts this one in `page.shallow`, on the way there and when
 * Back returns to it.
 */
export function address(): typeof page.url {
	return page.shallow?.url ?? page.url;
}

/**
 * Writes a page's own choices (filters, a sort) into the address it is at,
 * keeping `page.state`, with no history entry of their own.
 *
 * Not `goto(…, { shallow: true, replace: true })`: that one is a navigation.
 * It takes the navigation token, runs every onNavigate and waits to settle,
 * so a title clicked just after a filter could open and then be overwritten
 * by the filter's step, and Back left the title on screen under the
 * library's address. `replaceState` only writes history. Kit 3 marks it
 * deprecated in favour of the goto form, which is the very difference that
 * matters here.
 */
export function keepInAddress(url: string | URL, state: App.PageState = page.state): void {
	void replaceState(url, state);
}
