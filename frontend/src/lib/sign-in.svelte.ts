/**
 * Signing in on the spot. A visitor who is not signed in can open every
 * public page, and anything they do there (add, rate, tick, shelve) is a
 * request the server answers 401. `api.ts` hands that request here: the
 * sign-in sheet opens, and once they are in the same request goes again, so
 * the thing they clicked is done without clicking it twice. Closing the
 * sheet fails the request the way any refused one fails.
 */

export type Mode = 'in' | 'up';

class SignInGate {
	open = $state(false);
	mode = $state<Mode>('in');
	private waiting: { resolve: () => void; reject: (e: Error) => void }[] = [];

	/** Wait until someone signs in, or gives up. Several requests share one sheet. */
	ask(mode: Mode = 'in'): Promise<void> {
		if (!this.open) this.mode = mode;
		this.open = true;
		return new Promise((resolve, reject) => this.waiting.push({ resolve, reject }));
	}

	/** Signed in: everything that was waiting goes ahead. */
	done() {
		this.open = false;
		for (const w of this.waiting.splice(0)) w.resolve();
	}

	/**
	 * Signed up, but the account owes a confirmed email before it may change
	 * anything: the sheet closes and what was waiting stays waiting, until
	 * the link is opened (`ConfirmEmail.svelte` calls `done`) or they sign out.
	 */
	hold() {
		this.open = false;
	}

	cancel() {
		this.open = false;
		for (const w of this.waiting.splice(0)) w.reject(new Error('Sign in to do that.'));
	}
}

export const signIn = new SignInGate();
