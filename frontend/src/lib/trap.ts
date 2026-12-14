/**
 * Keeps Tab inside a dialog while it is open, and gives focus back to what
 * had it when the dialog goes. Use on the dialog as `use:trapFocus`.
 */
const FOCUSABLE =
	'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), summary, [tabindex]:not([tabindex="-1"])';

export function trapFocus(node: HTMLElement) {
	const before = document.activeElement as HTMLElement | null;

	const inside = () =>
		[...node.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
			(el) => el.offsetParent !== null || el === document.activeElement
		);

	function key(event: KeyboardEvent) {
		if (event.key !== 'Tab') return;
		const all = inside();
		if (!all.length) {
			event.preventDefault();
			node.focus();
			return;
		}
		const first = all[0];
		const last = all[all.length - 1];
		const at = document.activeElement;
		if (event.shiftKey && (at === first || at === node)) {
			event.preventDefault();
			last.focus();
		} else if (!event.shiftKey && at === last) {
			event.preventDefault();
			first.focus();
		}
	}

	node.addEventListener('keydown', key);
	queueMicrotask(() => {
		if (!node.contains(document.activeElement)) (inside()[0] ?? node).focus();
	});
	return {
		destroy() {
			node.removeEventListener('keydown', key);
			if (before?.isConnected) before.focus();
		}
	};
}
