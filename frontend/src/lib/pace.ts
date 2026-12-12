/**
 * The first page draws in turns.
 *
 * Opened cold, the app runs its scripts, draws its frame and then builds
 * the page, and a page built in one go is one long task: half a second on
 * a laptop, two on a phone, in which nothing answers a touch. So on that
 * first load the parts under a page's top wait their turn (`Later`), one
 * per task, and the browser paints and listens in between.
 *
 * A part far down the page waits longer: until it comes near the screen,
 * or until someone starts using the page, and then in turns as well. Ten
 * rows of posters nobody has scrolled to were most of the work of opening
 * the front page.
 *
 * Only then. A page opened from inside the app draws whole, as it always
 * did, and so does a reload or a step back, which return to where the
 * page was scrolled and need all of it there, and a link to a place in a
 * page (`#seasons`). The first touch, key or scroll draws whatever waits
 * near the screen at once, and the rest in turns behind it.
 */

/** After this long the first load is over, whatever is still waiting. */
const FIRST_LOAD_MS = 4000;

/**
 * What ends the wait: someone is using the page. Heard on the document as
 * they bubble, so a row that scrolls itself into place as it is built
 * (its `scroll` stays on the row) does not end it. On the document and
 * not the window, where menus and sheets keep their own key listeners
 * while open: one that leaves at the first key press read there as a
 * menu that had stopped listening.
 */
const IN_USE = ['pointerdown', 'keydown', 'wheel', 'touchstart', 'scroll'] as const;

/**
 * Parts that wait and are drawn one per `next`; pure, for the test. A line
 * that is `held` takes parts in and draws none until `release`.
 */
export function turns(next: (step: () => void) => void, held = false) {
	const queue: (() => void)[] = [];
	let waiting = true;
	let running = false;

	function run() {
		if (running || held) return;
		running = true;
		const step = () => {
			const draw = queue.shift();
			if (!draw) {
				running = false;
				return;
			}
			draw();
			next(step);
		};
		next(step);
	}

	return {
		get waiting() {
			return waiting;
		},
		/** Draws now, or in its turn; the answer takes it out of the line. */
		take(draw: () => void): () => void {
			if (!waiting) {
				draw();
				return () => {};
			}
			queue.push(draw);
			run();
			return () => {
				const at = queue.indexOf(draw);
				if (at >= 0) queue.splice(at, 1);
			};
		},
		/** A held line starts drawing, one per turn as any other. */
		release() {
			held = false;
			run();
		},
		/** The wait is over: everything in line is drawn, and nothing lines up again. */
		end() {
			waiting = false;
			for (const draw of queue.splice(0)) draw();
		}
	};
}

/** Whether this is a page opened fresh, in view. */
function cold(): boolean {
	if (typeof document === 'undefined' || document.hidden) return false;
	const entry = performance.getEntriesByType('navigation')[0] as
		PerformanceNavigationTiming | undefined;
	return entry?.type === 'navigate' && !location.hash;
}

const line = turns((step) => setTimeout(step, 0));
/** The parts far from the screen: held until the page is in use. */
const far = turns((step) => setTimeout(step, 0), true);

if (cold()) {
	const over = () => line.end();
	const used = () => {
		over();
		far.release();
		for (const name of IN_USE) document.removeEventListener(name, used);
		document.removeEventListener('visibilitychange', used);
	};
	for (const name of IN_USE) document.addEventListener(name, used, { passive: true });
	// A tab put away runs a timer once a second: draw the rest before it goes.
	document.addEventListener('visibilitychange', used);
	// The clock ends the wait near the screen only. What is far stays
	// undrawn until someone scrolls to it or touches the page.
	setTimeout(over, FIRST_LOAD_MS);
} else {
	line.end();
	far.release();
}

/** Whether parts still wait their turn. */
export const waits = () => line.waiting;

/** `draw` now, or in its turn on the first load; call the answer to give the turn up. */
export const inTurn = (draw: () => void) => line.take(draw);

/** `draw` in its turn once the page is in use; call the answer to give the turn up. */
export const onceUsed = (draw: () => void) => far.take(draw);
