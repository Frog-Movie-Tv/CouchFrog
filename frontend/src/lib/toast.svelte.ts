import { ApiError } from './api';

export interface ToastAction {
	label: string;
	run: () => void | Promise<void>;
}

export interface Toast {
	id: number;
	message: string;
	tone: 'info' | 'error';
	action?: ToastAction;
	/** What else can be said about it: the day a film was really watched. */
	also?: ToastAction;
	/** A moment worth marking: Pip jumps beside the message. */
	cheer?: boolean;
	/** How many times running it was said: the same toast again counts up. */
	count?: number;
}

let nextId = 1;

class Toasts {
	items = $state<Toast[]>([]);

	push(message: string, tone: Toast['tone'] = 'info') {
		this.add({ message, tone });
	}

	/**
	 * A toast that can take itself back.
	 *
	 * Anything destructive should offer this rather than a confirmation
	 * dialogue: undo costs one click when you were wrong, a dialogue costs one
	 * click every single time you were right.
	 */
	undoable(message: string, undo: () => void | Promise<void>, also?: ToastAction) {
		this.add({ message, tone: 'info', action: { label: 'Undo', run: undo }, also });
	}

	/** Something worth doing next, offered once and gone if it is not wanted. */
	offer(message: string, label: string, run: () => void | Promise<void>) {
		this.add({ message, tone: 'info', also: { label, run } });
	}

	/** Something finished: a show's last episode, a manga's last chapter. */
	cheer(message: string) {
		this.add({ message, tone: 'info', cheer: true });
	}

	error(e: unknown) {
		// A 401 is not news: the layout is already sending you to the sign-in
		// screen, and a toast on top of that just looks like a bug.
		if (e instanceof ApiError && e.isAuth) return;
		this.add({ message: e instanceof Error ? e.message : String(e), tone: 'error' });
	}

	dismiss(id: number) {
		this.items = this.items.filter((t) => t.id !== id);
	}

	private add(toast: Omit<Toast, 'id'>) {
		const id = nextId++;
		// The same words again (an undo offered for each press) are one toast
		// that counts, the newest one's action kept.
		const same = this.items.find(
			(t) =>
				t.message === toast.message &&
				t.tone === toast.tone &&
				t.action?.label === toast.action?.label
		);
		const count = same ? (same.count ?? 1) + 1 : undefined;
		this.items = [...this.items.filter((t) => t !== same), { ...toast, id, count }];
		// An offer to undo needs long enough to notice and reach.
		const life =
			toast.tone === 'error' ? 6000 : toast.action || toast.also ? 7000 : toast.cheer ? 4500 : 3000;
		setTimeout(() => this.dismiss(id), life);
	}
}

export const toasts = new Toasts();
