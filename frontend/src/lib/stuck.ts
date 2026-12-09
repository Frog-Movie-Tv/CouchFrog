/**
 * Marks a `position: sticky` heading with `data-stuck` while it rides under
 * the top bar, so it can be plain at rest and glass only while the page
 * scrolls under it. Use as `use:stuck` on the sticky element itself.
 *
 * The observer looks one pixel above where the heading sticks: stuck, it
 * reaches into that pixel and stops being wholly visible. A heading below
 * the window is not wholly visible either, so its place is checked too.
 */
export function stuck(node: HTMLElement) {
	let observer: IntersectionObserver | undefined;
	const watch = () => {
		observer?.disconnect();
		const top = parseFloat(getComputedStyle(node).top) || 0;
		observer = new IntersectionObserver(
			([entry]) => {
				const at = entry.boundingClientRect.top <= top + 1;
				node.toggleAttribute('data-stuck', entry.intersectionRatio < 1 && at);
			},
			{ rootMargin: `${-(top + 1)}px 0px 0px 0px`, threshold: [1] }
		);
		observer.observe(node);
	};
	watch();
	// The bar is shorter on a phone, so where it sticks moves with the width.
	window.addEventListener('resize', watch);
	return {
		destroy() {
			observer?.disconnect();
			window.removeEventListener('resize', watch);
		}
	};
}
