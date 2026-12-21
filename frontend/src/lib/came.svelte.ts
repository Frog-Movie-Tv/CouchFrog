/* Whether the page on screen was reached from another page of the app. A
   back button asks: with a page of ours behind it, Back is the browser's own
   step back (the list returns scrolled where it was); opened from a link
   elsewhere, it leads to the address the button names. The layout counts. */

let steps = $state(0);

/** The layout calls this after every navigation inside the app. */
export function countStep(type: string) {
	// A step back takes one away; the first load is not a step.
	if (type === 'popstate') steps = Math.max(0, steps - 1);
	else if (type !== 'enter') steps += 1;
}

export function cameFromInside(): boolean {
	return steps > 0;
}
