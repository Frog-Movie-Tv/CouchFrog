<script lang="ts">
	/**
	 * Signing in, signing up, and the first owner's setup, as one form. The
	 * sign-in page, the sign-up page and the sheet that opens on an action
	 * taken signed out all draw this, so the three never disagree.
	 */
	import { NAME } from '#lib/brand';
	import { api, ApiError } from '#lib/api';
	import { nameFits, nameLimit } from '#lib/names';
	import { session } from '#lib/session.svelte';
	import { toasts } from '#lib/toast.svelte';
	import Icon from './Icon.svelte';
	import Turnstile from './Turnstile.svelte';

	export type FormMode = 'in' | 'up' | 'setup';

	let {
		mode,
		onDone,
		onSwitch
	}: {
		mode: FormMode;
		/** Signed in: what happens next is the caller's. */
		onDone: (mode: FormMode) => void;
		/** Offered as "Create an account" / "Sign in" under the button. */
		onSwitch?: (to: 'in' | 'up') => void;
	} = $props();

	let username = $state('');
	let email = $state('');
	let password = $state('');
	let remember = $state(true);
	let code = $state('');
	let askCode = $state(false);
	let busy = $state(false);
	let error = $state<string | null>(null);
	let check = $state('');
	let turnstile = $state<Turnstile>();
	let reveal = $state(false);
	/** Forgot password: asking for a link, then told it is on its way. */
	let forgetting = $state(false);
	let asked = $state(false);

	const sitekey = $derived(mode === 'setup' ? null : (session.status?.turnstile ?? null));
	const choosing = $derived(mode !== 'in');

	async function askForLink() {
		if (!session.status?.mail) return;
		busy = true;
		error = null;
		try {
			await api.forgotPassword(username, check || undefined);
			asked = true;
		} catch (e) {
			error = e instanceof Error ? e.message : 'Something went wrong';
			turnstile?.reset();
		} finally {
			busy = false;
		}
	}

	function forget(on: boolean) {
		forgetting = on;
		asked = false;
		error = null;
		turnstile?.reset();
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (sitekey && !check) {
			error = 'One moment: the check above is still running.';
			return;
		}
		if (forgetting) {
			await askForLink();
			return;
		}
		busy = true;
		error = null;
		try {
			if (mode === 'setup') {
				await api.setup(username, password);
				toasts.push(`Account created. Welcome to ${NAME}.`);
			} else if (mode === 'up') {
				const made = await api.signUp({
					username,
					email,
					password,
					remember,
					turnstile: check || undefined
				});
				// When a link went out, the box that asks for it says so; one
				// message, not two.
				if (!made.verify) toasts.push(`Welcome to ${NAME}.`);
			} else {
				await api.login(
					username,
					password,
					remember,
					askCode ? code : undefined,
					check || undefined
				);
			}
			await session.refresh();
			onDone(mode);
		} catch (e) {
			if (e instanceof ApiError && e.twoFactor) {
				// The first ask is a step, not an error. The check was spent on
				// the password, so the code needs a new one.
				error = askCode ? e.message : null;
				askCode = true;
				code = '';
				turnstile?.reset();
			} else {
				error = e instanceof Error ? e.message : 'Something went wrong';
				turnstile?.reset();
			}
		} finally {
			busy = false;
		}
	}
</script>

<form class="auth" onsubmit={submit}>
	{#if askCode}
		<label class="field">
			<span>Code</span>
			<!-- svelte-ignore a11y_autofocus -->
			<input
				class="input code"
				bind:value={code}
				autocomplete="one-time-code"
				inputmode="text"
				autocapitalize="off"
				spellcheck="false"
				placeholder="123 456"
				required
				autofocus
			/>
			<small class="faint">Lost your phone? Use one of your recovery codes.</small>
		</label>
	{/if}

	<div class="credentials" hidden={askCode}>
		{#if !forgetting || (session.status?.mail && !asked)}
			<label class="field">
				<span>{mode === 'in' ? 'Username or email' : 'Username'}</span>
				<input
					class="input"
					bind:value={username}
					autocomplete="username"
					required
					autocapitalize="off"
					spellcheck="false"
					maxlength={choosing ? nameLimit(username) : undefined}
				/>
				{#if choosing}
					<small class="faint" class:wrong={!!username && !nameFits(username)}>
						2 to 20 letters and numbers, with . _ or - and no spaces.
					</small>
				{/if}
			</label>
		{/if}

		{#if mode === 'up'}
			<label class="field">
				<span>Email</span>
				<input
					class="input"
					type="email"
					bind:value={email}
					autocomplete="email"
					placeholder="you@example.com"
					required
					autocapitalize="off"
					spellcheck="false"
					maxlength="254"
				/>
			</label>
		{/if}

		{#if !forgetting}
			<div class="field">
				<label for="auth-password">Password</label>
				<div class="secret">
					<input
						id="auth-password"
						class="input"
						type={reveal ? 'text' : 'password'}
						bind:value={password}
						autocomplete={choosing ? 'new-password' : 'current-password'}
						placeholder={choosing ? 'Choose a password' : undefined}
						required
						minlength={choosing ? 8 : undefined}
					/>
					<button
						type="button"
						class="reveal"
						aria-pressed={reveal}
						onclick={() => (reveal = !reveal)}
					>
						<Icon name={reveal ? 'eye-off' : 'eye'} size={17} />
						<!-- Named by its text, so a field found by its label is the field alone. -->
						<span class="unseen">{reveal ? 'Hide password' : 'Show password'}</span>
					</button>
				</div>
				<!-- The rule, said while a password is still too short for it. -->
				{#if choosing && password.length > 0 && password.length < 8}
					<small class="faint">At least 8 characters.</small>
				{/if}
			</div>

			{#if mode !== 'setup'}
				<label class="remember">
					<input type="checkbox" bind:checked={remember} />
					<span>Keep me signed in</span>
				</label>
			{/if}
		{:else if asked}
			<p class="notice" role="status">
				If an account matches, a link to reset its password is on its way. It works for an hour.
			</p>
		{:else if !session.status?.mail}
			<p class="notice">Passwords are reset by email, which is not set up here.</p>
		{:else}
			<small class="faint hint">We'll email a link to the address on your account.</small>
		{/if}
	</div>

	{#if sitekey}
		<Turnstile {sitekey} bind:token={check} bind:this={turnstile} />
	{/if}

	{#if error}
		<p class="notice error" role="alert">{error}</p>
	{/if}

	{#if !forgetting || (!asked && session.status?.mail)}
		<button class="btn primary large wide" type="submit" disabled={busy}>
			{busy
				? 'Working…'
				: forgetting
					? 'Email me a link'
					: mode === 'setup' || mode === 'up'
						? 'Create account'
						: askCode
							? 'Verify'
							: 'Sign in'}
		</button>
	{/if}

	{#if forgetting}
		<button class="link under" type="button" onclick={() => forget(false)}>Back to sign in</button>
	{:else if askCode}
		<button
			class="link under"
			type="button"
			onclick={() => {
				askCode = false;
				error = null;
			}}>Back</button
		>
	{:else if mode === 'in'}
		<button type="button" class="link under" onclick={() => forget(true)}>Forgot password?</button>
	{:else if mode === 'up'}
		<p class="faint small">
			{#if session.status?.mail}We send one link to confirm the address.{/if}
			You choose who sees your profile next. By creating an account you agree to the
			<a href="/terms">Terms</a>
			and the
			<a href="/privacy">Privacy policy</a>.
		</p>
	{/if}

	{#if onSwitch && !askCode && !forgetting}
		<p class="switch muted">
			{#if mode === 'in'}
				New here? <button type="button" class="link" onclick={() => onSwitch('up')}
					>Create an account</button
				>
			{:else if mode === 'up'}
				Have an account? <button type="button" class="link" onclick={() => onSwitch('in')}
					>Sign in</button
				>
			{/if}
		</p>
	{/if}
</form>

<style>
	.auth {
		display: flex;
		flex-direction: column;
		gap: 16px;
	}

	/* The frame's field: its name at 13 over a 46px box a shade lighter
	   than the panel it stands in. */
	.field > span,
	.field > label {
		color: var(--text-dim);
		font-size: 0.8125rem;
		font-weight: 500;
		line-height: 16px;
	}

	.auth .input {
		min-height: 46px;
		border-color: color-mix(in srgb, var(--text) 12%, transparent);
		background: var(--bg-elev-2);
	}

	.auth .input:focus {
		border-color: color-mix(in srgb, var(--accent) 80%, transparent);
	}

	.wrong {
		color: var(--bad);
	}

	.auth .input::placeholder {
		color: var(--text-faint);
	}

	.wide {
		width: 100%;
	}

	.notice {
		margin: 0;
		padding: 10px 13px;
		border-radius: var(--radius-btn);
		background: var(--bg-elev-2);
		border: 1px solid var(--line-strong);
		font-size: 0.8125rem;
	}

	.notice.error {
		border-color: color-mix(in srgb, var(--bad) 55%, transparent);
		background: color-mix(in srgb, var(--bad) 14%, var(--bg-elev-2));
	}

	.credentials {
		display: contents;
	}

	.credentials[hidden] {
		display: none;
	}

	.code {
		font-size: 1.25rem;
		letter-spacing: 0.12em;
		text-align: center;
		font-variant-numeric: tabular-nums;
	}

	.secret {
		position: relative;
		display: block;
	}

	.secret .input {
		width: 100%;
		padding-right: 44px;
	}

	.reveal {
		position: absolute;
		top: 50%;
		right: 7px;
		transform: translateY(-50%);
		display: grid;
		place-items: center;
		width: 32px;
		height: 32px;
		border: 0;
		border-radius: 10px;
		background: none;
		color: var(--text-faint);
		cursor: pointer;
	}

	.reveal:hover,
	.reveal:focus-visible {
		color: var(--text);
	}

	.unseen {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}

	.field small,
	.hint {
		font-size: 0.75rem;
	}

	.hint {
		margin: -6px 0 0;
	}

	.remember {
		display: flex;
		align-items: center;
		gap: 8px;
		font-size: 0.8125rem;
		color: var(--text-dim);
	}

	.remember input {
		accent-color: var(--fill);
	}

	.small {
		margin: 0;
		font-size: 0.75rem;
		line-height: 1.45;
		text-align: center;
	}

	.small a {
		color: var(--text-dim);
		text-decoration: underline;
	}

	/* The other way in, under a hairline. */
	.switch {
		margin: 0;
		padding-top: 16px;
		border-top: 1px solid color-mix(in srgb, var(--text) 10%, transparent);
		font-size: 0.875rem;
		text-align: center;
	}

	.link {
		border: 0;
		padding: 0;
		background: none;
		color: var(--accent);
		font: inherit;
		font-weight: 600;
		cursor: pointer;
	}

	.link:hover {
		text-decoration: underline;
	}

	/* A second action, in words under the button. */
	.under {
		align-self: center;
		font-size: 0.8125rem;
		line-height: 16px;
	}
</style>
