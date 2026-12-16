/**
 * A title's page arrives with its backdrop already drawn under the waiting
 * mark (`seo::title_backdrop`, `#splash.title` in app.html), where the hero
 * draws it. The page's own copy is drawn over it, the same picture in the
 * same place, so the largest thing on the page is drawn once, as soon as it
 * is here, rather than after every script. The mark goes once that copy is
 * ready, or once the page has nothing to draw it in.
 */
const splash = document.querySelector<HTMLElement>('#splash.title');

/** Whether the server's backdrop is still on screen for a page to take over. */
export function held(): boolean {
	return !!splash?.isConnected;
}

/** The page's own picture is drawn, or will not be: the server's can go. */
export function letGo(): void {
	splash?.remove();
}

/**
 * On the hero's backdrop: lets the server's go once this one is decoded, so
 * the swap happens with both on screen and never shows a frame without one.
 */
export function takeOver(picture: HTMLImageElement) {
	if (!held()) return;
	picture
		.decode()
		.catch(() => {})
		.finally(letGo);
}
