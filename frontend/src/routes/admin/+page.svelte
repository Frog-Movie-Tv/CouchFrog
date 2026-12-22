<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { api, ApiError } from '#lib/api';
	import AdminEmail from '#lib/components/AdminEmail.svelte';
	import AdminReports from '#lib/components/AdminReports.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import { goto } from '$app/navigation';
	import { showFrom, type MenuEntry } from '#lib/menu.svelte';
	import { session } from '#lib/session.svelte';
	import { toasts } from '#lib/toast.svelte';
	import { relativeDate, fileSize } from '#lib/format';
	import type { AdminUser, InstanceInfo, ServerStatus } from '#lib/types';

	/** A phone shows one part at a time; a computer shows all three. */
	let tab = $state<'people' | 'reports' | 'server'>('people');
	/** Reports nobody has handled yet; null until they are read. */
	let openReports = $state<number | null>(null);
	let denied = $state(false);
	/** Who to find: a name or an email, matched on the server. */
	let find = $state('');

	const owner = $derived(session.status?.role === 'owner');

	let users = $state<AdminUser[]>([]);
	let instance = $state<InstanceInfo | null>(null);
	let server = $state<ServerStatus | null>(null);

	const ROLE: Record<AdminUser['role'], string> = {
		owner: 'Owner',
		admin: 'Administrator',
		user: 'Member'
	};

	async function loadPeople() {
		try {
			[users, instance, server] = await Promise.all([
				api.adminUsers(find.trim()).then((r) => r.users),
				api.instance(),
				api.server()
			]);
			denied = false;
		} catch (e) {
			denied = e instanceof ApiError && e.status === 403;
			if (!denied) toasts.error(e);
		}
	}

	/** Typing narrows the list once it pauses, by name or email. */
	let finding: ReturnType<typeof setTimeout> | undefined;
	function findPeople() {
		clearTimeout(finding);
		finding = setTimeout(async () => {
			try {
				users = (await api.adminUsers(find.trim())).users;
			} catch (e) {
				toasts.error(e);
			}
		}, 250);
	}

	/** Their name, bio and pictures go; what they track stays. */
	async function clearProfile(user: AdminUser) {
		try {
			await api.clearProfile(user.id);
			toasts.push(`${user.username}'s profile is cleared`);
		} catch (e) {
			toasts.error(e);
		}
	}

	/** Whether this administrator may change that account at all. */
	function manageable(user: AdminUser): boolean {
		if (user.username === session.status?.username || user.role === 'owner') return false;
		return owner || user.role === 'user';
	}

	/** An owner sets anyone's role but their own, another owner's included. */
	function roleSettable(user: AdminUser): boolean {
		return owner && user.username !== session.status?.username;
	}

	async function setRole(user: AdminUser, role: 'owner' | 'admin' | 'user') {
		try {
			const r = await api.updateUser(user.id, { role });
			user.role = r.role;
			toasts.push(
				role === 'owner'
					? `${user.username} is an owner`
					: role === 'admin'
						? `${user.username} is an administrator`
						: `${user.username} is a member`
			);
		} catch (e) {
			toasts.error(e);
		}
	}

	async function setDisabled(user: AdminUser, disabled: boolean) {
		try {
			const r = await api.updateUser(user.id, { disabled });
			user.disabled = r.disabled;
			if (disabled) {
				toasts.undoable(`${user.username} is switched off`, async () => {
					const back = await api.updateUser(user.id, { disabled: false });
					user.disabled = back.disabled;
				});
			} else {
				toasts.push(`${user.username} can sign in again`);
			}
		} catch (e) {
			toasts.error(e);
		}
	}

	/**
	 * Deleting cannot be taken back once it happens, so it waits behind the
	 * toast's undo. The account is switched off at once, which signs it out,
	 * and only goes for good when the toast does.
	 */
	async function remove(user: AdminUser) {
		const wasOff = user.disabled;
		try {
			if (!wasOff) await api.updateUser(user.id, { disabled: true });
		} catch (e) {
			toasts.error(e);
			return;
		}
		users = users.filter((u) => u.id !== user.id);
		const timer = setTimeout(async () => {
			try {
				await api.deleteUser(user.id);
			} catch (e) {
				toasts.error(e);
				await loadPeople();
			}
		}, 7000);
		toasts.undoable(`${user.username} and everything they tracked will be deleted`, async () => {
			clearTimeout(timer);
			if (!wasOff) await api.updateUser(user.id, { disabled: false });
			await loadPeople();
		});
	}

	/** Whose email is being typed in the dialog. */
	let emailFor = $state<AdminUser | null>(null);
	let emailOpen = $state(false);

	/** A link to set a new password, to the account's own address. */
	async function sendReset(user: AdminUser) {
		try {
			const r = await api.sendUserReset(user.id);
			toasts.push(`A reset link is on its way to ${r.email}`);
		} catch (e) {
			toasts.error(e);
		}
	}

	const size = fileSize;

	$effect(() => {
		void loadPeople();
	});

	/** Everything that can be done to one account, behind its one button. */
	function personMenu(user: AdminUser, ev: MouseEvent) {
		showFrom(
			ev.currentTarget as HTMLElement,
			{
				title: user.username,
				items: () => {
					const items: MenuEntry[] = [
						{
							label: 'Badges',
							icon: 'sparkle',
							run: () => void goto(`/admin/badges?person=${user.id}`)
						}
					];
					if (roleSettable(user)) {
						items.push({
							label: 'Role',
							icon: 'crown',
							children: () =>
								(['user', 'admin', 'owner'] as const).map((r) => ({
									label: ROLE[r],
									checked: user.role === r,
									run: () => setRole(user, r)
								}))
						});
					}
					if (manageable(user)) {
						items.push('rule');
						items.push({
							label: user.email ? 'Change email' : 'Add email',
							icon: 'envelope',
							run: () => {
								emailFor = user;
								emailOpen = true;
							}
						});
						// Only where it can go: a confirmed address, an account that is
						// on, and a server that sends mail.
						if (session.status?.mail && user.email && user.verified && !user.disabled) {
							items.push({
								label: 'Send password reset',
								icon: 'key',
								run: () => sendReset(user)
							});
						}
						items.push('rule');
						items.push({
							label: 'Clear profile',
							icon: 'user',
							run: () => clearProfile(user)
						});
						items.push({
							label: user.disabled ? 'Switch on' : 'Switch off',
							icon: user.disabled ? 'eye' : 'eye-off',
							run: () => setDisabled(user, !user.disabled)
						});
						items.push('rule', {
							label: 'Delete',
							icon: 'trash',
							danger: true,
							run: () => remove(user)
						});
					}
					return items;
				}
			},
			ev
		);
	}
</script>

<svelte:head>
	<title>{pageTitle('Administration')}</title>
</svelte:head>

<AdminEmail user={emailFor} bind:open={emailOpen} />

<div class="page">
	<PhoneHead title="Administration" back="/" />

	{#if denied}
		<header class="page-head">
			<div>
				<h1>Administration</h1>
				<p class="sub">This instance, and who can reach it.</p>
			</div>
		</header>
		<Empty
			art="none"
			title="This page is for administrators"
			hint="Ask whoever runs this instance if you need it."
		/>
	{:else}
		<div class="layout" data-tab={tab}>
			<div class="main">
				<header class="page-head">
					<div>
						<h1>Administration</h1>
						<p class="sub">This instance, and who can reach it.</p>
					</div>
				</header>

				<!-- Only a phone draws these: a computer shows every part at once. -->
				<div class="tabs" role="tablist" aria-label="Administration">
					{#each [['people', 'People'], ['reports', 'Reports'], ['server', 'Server']] as const as [id, name] (id)}
						<button
							class="chip"
							class:on={tab === id}
							role="tab"
							aria-selected={tab === id}
							onclick={() => (tab = id)}>{name}</button
						>
					{/each}
				</div>

				<section class="block" data-in="people">
					<div class="block-head">
						<h2>People</h2>
						{#if instance}<span class="count">{instance.accounts} accounts</span>{/if}
						<label class="find">
							<Icon name="search" size={15} />
							<input
								type="search"
								placeholder="Find someone"
								aria-label="Find someone"
								bind:value={find}
								oninput={findPeople}
							/>
						</label>
					</div>
					<ul class="users list-pane">
						{#each users as user (user.id)}
							{@const when = user.last_sign_in ? relativeDate(user.last_sign_in) : 'never'}
							<li class:off={user.disabled}>
								<span class="avatar" data-role={user.role} aria-hidden="true"
									>{user.username.slice(0, 1).toUpperCase()}</span
								>
								<span class="who">
									<strong>{user.username}</strong>
									<span class="faint small">@{user.username}</span>
									<span class="faint small phone-line">
										{ROLE[user.role]} · {when}
									</span>
								</span>
								<span class="role" data-role={user.role}>
									{ROLE[user.role]}
									{#if user.disabled}<span class="flag">Switched off</span>{/if}
									{#if !user.email}<span class="flag">No email</span>
									{:else if !user.verified}<span class="flag">Email not confirmed</span>{/if}
								</span>
								<span class="when">
									{when}
									<span class="faint small">
										{user.titles === 1 ? '1 title' : `${user.titles.toLocaleString()} titles`}
									</span>
								</span>
								<button
									class="btn ghost icon-only"
									aria-label="Options for {user.username}"
									aria-haspopup="menu"
									onclick={(e) => personMenu(user, e)}
								>
									<Icon name="more" size={18} />
								</button>
							</li>
						{/each}
					</ul>
				</section>

				<section class="block" id="reports" data-in="reports">
					<div class="block-head">
						<h2>Reports</h2>
						{#if openReports !== null}
							<span class="count">{openReports ? `${openReports} open` : 'Nothing open'}</span>
						{/if}
						<div class="actions">
							<a class="btn" href="/admin/badges">Badges</a>
							<a class="btn" href="/admin/database">Database</a>
						</div>
					</div>
					<AdminReports onopen={(n) => (openReports = n)} />
				</section>
			</div>

			<div class="side">
				<section class="panel card" data-in="people">
					<h2>This instance</h2>
					<dl class="facts">
						<div>
							<dt>Version</dt>
							<dd>{session.status?.version ?? '—'}</dd>
						</div>
						<div>
							<dt>Accounts</dt>
							<dd>{instance?.accounts ?? '—'}</dd>
						</div>
						<div>
							<dt>Titles kept</dt>
							<dd>{instance?.titles?.all.toLocaleString() ?? '—'}</dd>
						</div>
						{#if instance?.titles}
							{@const known = instance.titles}
							{#each [['Films', known.films], ['Shows', known.shows], ['Manga', known.manga ?? 0], ['Books', known.books ?? 0], ['Comics', known.comics ?? 0]] as [name, n] (name)}
								<div class="part">
									<dt>{name}</dt>
									<dd>{Number(n).toLocaleString()}</dd>
								</div>
							{/each}
						{/if}
						<div>
							<dt>Database</dt>
							<dd>{instance ? size(instance.database_bytes) : '—'}</dd>
						</div>
						{#if instance}
							{@const st = instance.storage}
							{#each [['Libraries and history', st.yours], ['Titles and episodes', st.catalogue], ['Kept from TMDB and others', st.caches], ['Pictures kept', st.pictures], ['Free space', st.free]] as [name, n] (name)}
								<div class="part">
									<dt>{name}</dt>
									<dd>{size(Number(n))}</dd>
								</div>
							{/each}
						{/if}
						<div>
							<dt>Updates</dt>
							<dd><a href="/settings#this-instance">Check in Settings</a></dd>
						</div>
					</dl>
				</section>

				<section class="panel card" id="server" data-in="server">
					<h2>Server</h2>
					<!-- One row an event: whether it went well, what it was and why,
					     and when, each in its own place so nothing wraps under the icon. -->
					<ul class="events">
						{#if server?.backup}
							{@render eventRow('Last backup', server.backup)}
						{:else if instance?.last_backup}
							{@render eventRow('Last backup', {
								ok: true,
								reason: instance.last_backup.pushed
									? 'Kept on the server and copied away'
									: 'Kept on the server only',
								at: instance.last_backup.at
							})}
						{:else}
							{@render eventRow('Last backup', null)}
						{/if}
						{@render eventRow('Last update', server?.update ?? null)}
						{#if server?.rollback}
							{@render eventRow(
								server.rollback.kind === 'restore' ? 'Last restore' : 'Last rollback',
								server.rollback
							)}
						{/if}
						{#if server?.scripts_current !== null && server?.scripts_current !== undefined}
							{@render eventRow('Scripts', {
								ok: server.scripts_current,
								reason: server.scripts_current
									? 'Up to date'
									: 'Older than this version: run install.sh again on the server',
								at: null
							})}
						{/if}
					</ul>
					<p class="faint small note">Administrators get a notification when one of these fails.</p>
				</section>
			</div>
		</div>
	{/if}
</div>

{#snippet eventRow(label: string, event: { ok: boolean; reason: string; at: string | null } | null)}
	<li class="event" class:failed={event && !event.ok} class:none={!event}>
		<span class="state" aria-hidden="true">
			<Icon name={!event ? 'clock' : event.ok ? 'check' : 'x'} size={15} />
		</span>
		<span class="what">
			<strong>{label}</strong>
			<span>{event ? event.reason : 'None recorded yet'}</span>
		</span>
		{#if event?.at}<span class="at">{relativeDate(event.at)}</span>{/if}
	</li>
{/snippet}

<style>
	/* People and reports on the left, the instance and the server on the right. */
	.layout {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 420px;
		gap: 0 40px;
		align-items: start;
	}

	.main {
		display: grid;
		gap: 32px;
		min-width: 0;
	}

	.main .page-head {
		margin-bottom: -18px;
	}

	/* The right column starts level with the page's subline, as in the design. */
	.side {
		display: grid;
		gap: 16px;
		margin-top: 72px;
		min-width: 0;
	}

	.tabs {
		display: none;
	}

	.block {
		display: grid;
		gap: 16px;
	}

	.block-head {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 38px;
	}

	.block-head h2 {
		margin: 0;
	}

	.count {
		color: var(--text-faint);
		font-size: 0.8125rem;
	}

	.find {
		display: flex;
		align-items: center;
		gap: 8px;
		margin-left: auto;
		width: 240px;
		height: 38px;
		padding: 0 12px;
		border-radius: var(--radius-btn);
		background: var(--bg-elev-2);
		color: var(--text-faint);
	}

	.find input {
		flex: 1;
		min-width: 0;
		padding: 0;
		border: 0;
		outline: 0;
		background: transparent;
		color: var(--text);
		font-size: 0.8125rem;
	}

	.block-head .actions {
		display: flex;
		gap: 10px;
		margin-left: auto;
	}

	.users {
		list-style: none;
		margin: 0;
		padding: 6px 0;
	}

	/* The frame draws no hairlines between people. */
	.users > li + li {
		border-top: 0;
	}

	.users li {
		display: grid;
		grid-template-columns: 36px minmax(0, 1fr) 116px 90px 36px;
		align-items: center;
		gap: 12px;
		min-height: 54px;
		padding: 0 8px 0 18px;
	}

	.users li.off {
		opacity: 0.7;
	}

	.avatar {
		width: 36px;
		height: 36px;
		border-radius: 50%;
		display: grid;
		place-items: center;
		background: var(--bg-elev-2);
		color: var(--text);
		font-size: 0.8125rem;
		font-weight: 700;
	}

	.avatar[data-role='owner'] {
		box-shadow: 0 0 0 2px var(--accent);
	}

	.who {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	.who strong {
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 1.3;
	}

	.who .faint,
	.when .faint {
		font-size: 0.75rem;
		line-height: 1.3;
	}

	.who > * {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.phone-line {
		display: none;
	}

	.role,
	.when {
		display: flex;
		flex-direction: column;
		font-size: 0.875rem;
		color: var(--text-dim);
		min-width: 0;
	}

	.when::first-letter {
		text-transform: uppercase;
	}

	.role[data-role='owner'] {
		color: var(--accent-tint);
	}

	.flag {
		font-size: 0.75rem;
		color: var(--bad);
	}

	.users li > .btn {
		justify-self: end;
	}

	.panel {
		padding: 16px 16px 12px;
	}

	.panel h2 {
		margin: 0 0 8px;
		font-size: 1rem;
		font-weight: 700;
	}

	.facts {
		display: grid;
		margin: 0;
	}

	.facts > div {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 16px;
		min-height: 30px;
		font-size: 0.8125rem;
	}

	.facts > div.part {
		min-height: 26px;
		padding-left: 14px;
	}

	.facts dt,
	.facts dd {
		margin: 0;
	}

	.facts dt {
		color: var(--text-faint);
		white-space: nowrap;
	}

	.facts dd {
		text-align: right;
	}

	.facts dd a {
		color: var(--accent-tint);
	}

	.events {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
	}

	.event {
		display: flex;
		align-items: flex-start;
		gap: 12px;
		padding: 10px 0;
		border-top: 1px solid var(--line);
		font-size: 0.8125rem;
	}

	.event:first-child {
		border-top: 0;
		padding-top: 4px;
	}

	.state {
		flex: none;
		display: grid;
		place-items: center;
		width: 28px;
		height: 28px;
		border-radius: 8px;
		color: var(--good);
		background: color-mix(in srgb, var(--good) 15%, transparent);
	}

	.failed .state {
		color: var(--bad);
		background: color-mix(in srgb, var(--bad) 15%, transparent);
	}

	.none .state {
		color: var(--text-faint);
		background: var(--bg-elev-2);
	}

	.what {
		flex: 1;
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
		color: var(--text-dim);
		line-height: 1.35;
	}

	.what strong {
		color: var(--text);
		font-weight: 600;
	}

	.failed .what span {
		color: var(--bad);
	}

	.at {
		flex: none;
		color: var(--text-faint);
		font-size: 0.75rem;
		white-space: nowrap;
	}

	.note {
		margin: 8px 0 0;
		font-size: 0.75rem;
	}

	@media (max-width: 980px) {
		.layout {
			grid-template-columns: minmax(0, 1fr);
		}

		.side {
			margin-top: 32px;
		}
	}

	/* A phone: the page's own name is in PhoneHead, and one part shows at a time. */
	@media (max-width: 760px) {
		.main .page-head {
			display: none;
		}

		.main {
			gap: 16px;
		}

		.side {
			margin-top: 16px;
		}

		.tabs {
			display: flex;
			gap: 8px;
		}

		.layout[data-tab='people'] :is([data-in='reports'], [data-in='server']),
		.layout[data-tab='reports'] :is([data-in='people'], [data-in='server']),
		.layout[data-tab='server'] :is([data-in='people'], [data-in='reports']) {
			display: none;
		}

		.block-head h2,
		.block-head .count {
			display: none;
		}

		.find {
			width: 100%;
			margin-left: 0;
		}

		.block-head .actions {
			margin-left: 0;
		}

		/* Reports' count and buttons stay: they are all its head holds here. */
		#reports .block-head .count {
			display: inline;
		}

		.users li {
			grid-template-columns: 36px minmax(0, 1fr) 36px;
			min-height: 54px;
		}

		.who .faint:not(.phone-line) {
			display: none;
		}

		.who .phone-line {
			display: block;
		}

		.role,
		.when {
			display: none;
		}
	}
</style>
