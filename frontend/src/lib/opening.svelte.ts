/*
 * The opening: the site opened on Home, the covers rise in an arch round the
 * name and swing down into the carousel, and the page comes up after them.
 *
 * It belongs to opening the site, not to Home: coming back to Home, or
 * opening on another page, has none. The rest of the page keeps out of sight
 * by `data-opening` on the root (app.css), and `HomeCarousel.svelte` plays it.
 */

/** The longest a page waits for its first pictures. After this it is simply
 *  drawn: a slow connection never looks at an empty screen for a show. */
const PATIENCE_MS = 3500;

type Stage = 'wait' | 'on' | 'lands' | 'done';

class Opening {
	stage = $state<Stage>('wait');

	constructor() {
		if (matchMedia('(prefers-reduced-motion: reduce)').matches) this.stage = 'done';
		else {
			document.documentElement.dataset.opening = 'wait';
			setTimeout(() => this.stage === 'wait' && this.end(), PATIENCE_MS);
		}
	}

	#go(stage: Stage) {
		this.stage = stage;
		document.documentElement.dataset.opening = stage;
	}

	/** The first pictures are there. */
	start() {
		if (this.stage === 'wait') this.#go('on');
	}

	/** The covers come down: the page fades in round them. */
	land() {
		if (this.stage === 'on') this.#go('lands');
	}

	/** Over, or never to come. */
	end() {
		this.stage = 'done';
		delete document.documentElement.dataset.opening;
	}
}

export const opening = new Opening();
