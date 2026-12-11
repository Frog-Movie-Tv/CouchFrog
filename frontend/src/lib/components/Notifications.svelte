<script lang="ts">
	import { NAME } from '#lib/brand';
	import { api } from '#lib/api';
	import { reachable } from '#lib/people.svelte';
	import { claimPush } from '#lib/push';
	import { session } from '#lib/session.svelte';
	import { toasts } from '#lib/toast.svelte';
	import Icon from './Icon.svelte';
	import type { NoticeKinds, NoticeWants } from '#lib/types';

	type Step = 'loading' | 'unsupported' | 'insecure' | 'blocked' | 'off' | 'on';

	let step = $state<Step>('loading');
	let devices = $state(0);
	let busy = $state(false);

	function keyBytes(base64url: string): Uint8Array<ArrayBuffer> {
		const padded = base64url
			.replace(/-/g, '+')
			.replace(/_/g, '/')
			.padEnd(Math.ceil(base64url.length / 4) * 4, '=');
		const raw = atob(padded);
		const bytes = new Uint8Array(new ArrayBuffer(raw.length));
		for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
		return bytes;
	}

	/** The worker, or null if it never comes up (plain HTTP, private windows). */
	async function worker(): Promise<ServiceWorkerRegistration | null> {
		if (!('serviceWorker' in navigator)) return null;
		const timeout = new Promise<null>((r) => setTimeout(() => r(null), 4000));
		return Promise.race([navigator.serviceWorker.ready, timeout]);
	}

	async function load() {
		if (!window.isSecureContext) {
			step = 'insecure';
			return;
		}
		if (!('PushManager' in window) || !('Notification' in window)) {
			step = 'unsupported';
			return;
		}
		if (Notification.permission === 'denied') {
			step = 'blocked';
			return;
		}
		try {
			const [status, reg] = await Promise.all([api.pushStatus(), worker()]);
			devices = status.devices;
			if (!reg) {
				step = 'unsupported';
				return;
			}
			const sub = await reg.pushManager.getSubscription();
			if (sub && Notification.permission === 'granted') {
				// Re-send it: the server may have dropped it, or the keys rotated.
				await api.pushSubscribe(sub.toJSON());
				claimPush(session.status?.username ?? null);
				devices = (await api.pushStatus()).devices;
				step = 'on';
			} else {
				step = 'off';
			}
		} catch (e) {
			toasts.error(e);
			step = 'off';
		}
	}
	load();

	async function turnOn() {
		busy = true;
		try {
			const permission = await Notification.requestPermission();
			if (permission !== 'granted') {
				step = permission === 'denied' ? 'blocked' : 'off';
				if (permission === 'denied') toasts.push('Notifications are blocked in this browser');
				return;
			}
			const reg = await worker();
			if (!reg) {
				step = 'unsupported';
				return;
			}
			const { public_key } = await api.pushStatus();
			let sub = await reg.pushManager.getSubscription();
			// A subscription made for another server key cannot be reused.
			if (sub) await sub.unsubscribe();
			sub = await reg.pushManager.subscribe({
				userVisibleOnly: true,
				applicationServerKey: keyBytes(public_key)
			});
			await api.pushSubscribe(sub.toJSON());
			claimPush(session.status?.username ?? null);
			devices = (await api.pushStatus()).devices;
			step = 'on';
			toasts.push('Notifications are on');
		} catch (e) {
			toasts.error(e);
		} finally {
			busy = false;
		}
	}

	async function turnOff() {
		busy = true;
		try {
			const reg = await worker();
			const sub = await reg?.pushManager.getSubscription();
			if (sub) {
				await api.pushUnsubscribe(sub.endpoint);
				await sub.unsubscribe();
			}
			claimPush(null);
			devices = (await api.pushStatus()).devices;
			step = 'off';
			toasts.push('Notifications are off');
		} catch (e) {
			toasts.error(e);
		} finally {
			busy = false;
		}
	}

	async function toggle(on: boolean) {
		if (on) await turnOn();
		else await turnOff();
	}

	const hint = $derived(
		{
			loading: '',
			unsupported: `This browser cannot show notifications from ${NAME}.`,
			insecure: `Available when ${NAME} is opened over HTTPS.`,
			blocked: `Blocked in this browser. Allow notifications for ${NAME} in its site settings.`,
			off: 'On this device, the moment something happens',
			on:
				devices > 1
					? `On for this device and ${devices - 1} more`
					: 'On this device, the moment something happens'
		}[step]
	);
	const available = $derived(step === 'on' || step === 'off');

	/** What this account wants to hear about, on this page and pushed alike. */
	let wants = $state<NoticeWants | null>(null);
	void api
		.noticeWants()
		.then((w) => (wants = w))
		.catch(() => {});

	/** Each kind a person can switch off. `page` kinds are a line on the
	 * Notifications page only: never pushed, so never emailed either. */
	const KINDS: { key: keyof NoticeKinds; label: string; hint: string; page?: true }[] = [
		{ key: 'releases', label: 'New episodes and films', hint: 'From what you follow' },
		{
			key: 'recommendations',
			label: 'Recommendations',
			hint: 'Off, nobody can send you one'
		},
		{
			key: 'together',
			label: 'Watched together',
			hint: 'Off, nobody can say you watched with them'
		},
		{ key: 'follows', label: 'New followers', hint: 'When someone starts following you' },
		{ key: 'digest', label: 'Your week', hint: 'Monday morning: what you watched, what airs' },
		{ key: 'badges', label: 'Badges', hint: 'When you earn or are given one' },
		{ key: 'events', label: 'Events', hint: 'A week before, the day before, and when it is out' },
		{
			key: 'updates',
			label: `${NAME} updates`,
			hint: `On your Notifications page when ${NAME} gets a new version`,
			page: true
		}
	];

	async function setWant(key: keyof NoticeKinds, on: boolean) {
		if (!wants) return;
		await save({ ...wants, [key]: on });
	}

	/** Email for one kind, beside its switch. */
	async function setEmail(key: keyof NoticeKinds, on: boolean) {
		if (!wants) return;
		await save({ ...wants, email: { ...wants.email, [key]: on } });
	}

	async function save(next: NoticeWants) {
		if (!wants) return;
		const before = wants;
		wants = next;
		try {
			wants = await api.setNoticeWants(wants);
			reachable.forget();
		} catch (e) {
			wants = before;
			toasts.error(e);
		}
	}
</script>

<div class="rows list-pane" data-step={step}>
	<label class="row" class:unavailable={!available}>
		<span class="label">
			<strong>Push notifications</strong>
			{#if hint}<span class="faint">{hint}</span>{/if}
		</span>
		<input
			type="checkbox"
			class="toggle-switch"
			aria-label="Notifications"
			checked={step === 'on'}
			disabled={!available || busy}
			onchange={(e) => toggle(e.currentTarget.checked)}
		/>
	</label>
	{#if wants}
		{#each KINDS as kind (kind.key)}
			<label class="row">
				<span class="label">
					<strong>{kind.label}</strong>
					<span class="faint">{kind.hint}</span>
				</span>
				{#if wants.mail && !kind.page}
					<button
						type="button"
						class="mail hit"
						class:on={wants[kind.key] && wants.email[kind.key]}
						aria-pressed={wants[kind.key] && wants.email[kind.key]}
						aria-label="Email for {kind.label}"
						title={wants.email[kind.key] ? 'Emailed too' : 'Email me too'}
						disabled={!wants[kind.key]}
						onclick={(e) => {
							e.preventDefault();
							void setEmail(kind.key, !wants!.email[kind.key]);
						}}
					>
						<Icon name="envelope" size={17} />
					</button>
				{/if}
				<input
					type="checkbox"
					class="toggle-switch"
					aria-label={kind.label}
					checked={wants[kind.key]}
					onchange={(e) => setWant(kind.key, e.currentTarget.checked)}
				/>
			</label>
		{/each}
	{/if}
</div>

<style>
	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 20px;
		padding: 15px 18px;
		cursor: pointer;
	}

	.row.unavailable {
		cursor: default;
	}

	.label {
		display: flex;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
	}

	.label .faint {
		font-size: 0.78rem;
	}

	.label {
		flex: 1;
	}

	/* Email beside each kind: quiet until chosen, then in the accent. */
	.mail {
		display: grid;
		place-items: center;
		width: 34px;
		height: 34px;
		flex: none;
		border: 1px solid var(--line);
		border-radius: 50%;
		background: none;
		color: var(--text-faint);
		cursor: pointer;
		transition:
			color var(--fast) var(--ease),
			background-color var(--fast) var(--ease),
			border-color var(--fast) var(--ease);
	}

	.mail:hover:not(:disabled) {
		color: var(--text);
	}

	.mail.on {
		border-color: transparent;
		background: var(--accent);
		color: var(--accent-ink);
	}

	.mail:disabled {
		opacity: 0.35;
		cursor: default;
	}
</style>
