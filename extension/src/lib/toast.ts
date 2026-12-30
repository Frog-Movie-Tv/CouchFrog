// The small card the extension shows on a page: what was logged, with Undo,
// or what it thinks is playing, with a question. It lives in its own shadow
// root with a constructed style sheet, so the page's styles cannot reach it
// and a strict Content-Security-Policy cannot block it.

import type { ToastAction } from './types.ts';

// The mascot as the site draws it: `npm run icons` in the frontend writes
// this file, so the toast never keeps an old logo.
import FROG from '../../public/mark.svg?raw';

const CSS = `
:host { all: initial; }
.toast {
	position: fixed; right: 20px; bottom: 20px; z-index: 2147483647;
	display: flex; align-items: center; gap: 12px; max-width: min(420px, calc(100vw - 40px));
	padding: 12px 14px; border-radius: 14px;
	background: rgba(27, 28, 37, 0.97); color: #f5f5f7;
	border: 1px solid rgba(255, 255, 255, 0.11);
	box-shadow: 0 18px 40px -16px rgba(0, 0, 0, 0.7);
	font: 500 14px/1.35 -apple-system, BlinkMacSystemFont, 'Inter Variable', system-ui, sans-serif;
	animation: rise 180ms ease-out;
}
.text { flex: 1; min-width: 0; overflow-wrap: anywhere; }
.actions { display: flex; gap: 6px; flex: none; }
button {
	font-family: inherit; font-size: 13px; font-weight: 600; line-height: 1; cursor: pointer;
	min-height: 32px; padding: 0 12px; border-radius: 10px;
	border: 1px solid rgba(108, 196, 107, 0.38); background: transparent; color: #f5f5f7;
}
button:hover { background: rgba(108, 196, 107, 0.12); }
button.primary, button.primary:hover { background: #6cc46b; border-color: transparent; color: #06140a; }
@media (prefers-color-scheme: light) {
	.toast { background: rgba(250, 250, 253, 0.98); color: #111216; border-color: rgba(20, 24, 40, 0.1); }
	button:not(.primary) { color: #111216; border-color: rgba(44, 119, 66, 0.38); }
	button.primary, button.primary:hover { background: #2c7742; color: #fff; }
}
button:focus-visible { outline: 2px solid #6cc46b; outline-offset: 2px; }
@keyframes rise { from { transform: translateY(8px); opacity: 0; } }
@media (prefers-reduced-motion: reduce) { .toast { animation: none; } }
`;

let current: { host: HTMLElement; timer: ReturnType<typeof setTimeout> } | null = null;

export function hideToast() {
	if (!current) return;
	clearTimeout(current.timer);
	current.host.remove();
	current = null;
}

export function showToast(
	text: string,
	actions: ToastAction[],
	seconds: number,
	onAction: (action: string) => void
) {
	hideToast();
	const host = document.createElement('frog-toast');
	host.setAttribute('data-frog', 'toast');
	const root = host.attachShadow({ mode: 'open' });
	const sheet = new CSSStyleSheet();
	sheet.replaceSync(CSS);
	root.adoptedStyleSheets = [sheet];

	const card = document.createElement('div');
	card.className = 'toast';
	card.setAttribute('role', 'status');
	// Parsed as SVG, never as HTML, so a page that enforces Trusted Types has nothing to refuse.
	const mark = new DOMParser().parseFromString(FROG, 'image/svg+xml').documentElement;
	mark.setAttribute('width', '28');
	mark.setAttribute('height', '28');
	mark.setAttribute('aria-hidden', 'true');
	mark.removeAttribute('role');
	mark.style.flex = 'none';
	card.append(document.importNode(mark, true));
	const span = document.createElement('span');
	span.className = 'text';
	span.textContent = text;
	card.append(span);
	const row = document.createElement('div');
	row.className = 'actions';
	for (const a of actions) {
		const b = document.createElement('button');
		b.textContent = a.label;
		if (a.primary) b.className = 'primary';
		b.addEventListener('click', (e) => {
			// The page can reach this button and click it for the person, which
			// logged a watch they never agreed to. Only a real press counts.
			if (!e.isTrusted) return;
			e.stopPropagation();
			hideToast();
			onAction(a.action);
		});
		row.append(b);
	}
	card.append(row);
	root.append(card);

	// In full screen only what is inside the full-screen element is drawn.
	const fs = document.fullscreenElement;
	(fs && fs.tagName !== 'IFRAME' ? fs : document.documentElement).append(host);
	current = { host, timer: setTimeout(hideToast, seconds * 1000) };

	// Tests and assistive tools read the toast through this, since the root is closed.
	host.setAttribute('aria-label', text);
	host.dataset.actions = actions.map((a) => a.label).join('|');
}
