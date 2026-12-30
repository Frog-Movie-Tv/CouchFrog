<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { api, ApiError, type Report } from '#lib/api';
	import AdminAnnouncement from '#lib/components/AdminAnnouncement.svelte';
	import AdminBlocks from '#lib/components/AdminBlocks.svelte';
	import AdminEmail from '#lib/components/AdminEmail.svelte';
	import AdminLog from '#lib/components/AdminLog.svelte';
	import AdminReports from '#lib/components/AdminReports.svelte';
	import AdminWarn from '#lib/components/AdminWarn.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import { goto } from '$app/navigation';
	import { showFrom, type MenuEntry } from '#lib/menu.svelte';
	import { session } from '#lib/session.svelte';
	import { toasts } from '#lib/toast.svelte';
	import { fileSize, prettyDate, relativeDate } from '#lib/format';
	import type { AdminUser, InstanceInfo, Role, ServerStatus } from '#lib/types';

	/**
	 * A phone shows one part at a time; a computer shows every one. A
	 * moderator has the first two.
	 */
	const PARTS = [
		['people', 'People'],
		['reports', 'Reports'],
		['site', 'Site'],
		['server', 'Server'],
		['log', 'Log']
	] as const;
	/** Who may open this page at all; the server decides, and says the same. */
	const ALLOWED: string[] = ['moderator', 'admin', 'owner'];
	let tab = $state<(typeof PARTS)[number][0]>('people');
	/** Goes up when something was done here, so the log reads itself again. */
	let done = $state(0);
	/** Reports nobody has handled yet; null until they are read. */
	let openReports = $state<number | null>(null);
	/** Not for this account: known at once, so nothing is asked for it. */
	let denied = $state(session.ready && !ALLOWED.includes(session.status?.role ?? 'user'));
	/** Who to find: a name or an email, matched on the server. */
	let find = $state('');

	const role = $derived(session.status?.role ?? 'user');
	const owner = $derived(role === 'owner');
	const admin = $derived(session.status?.is_admin === true);
	const parts = $derived(admin ? PARTS : PARTS.slice(0, 2));
	/** What the page is for, in its own line. */
	const sub = $derived(
		admin ? 'This instance, and who can reach it.' : 'Reports, and the people they are about.'
	);

	let users = $state<AdminUser[]>([]);
	let instance = $state<InstanceInfo | null>(null);
	let server = $state<ServerStatus | null>(null);

	const ROLE: Record<Role, string> = {
		owner: 'Owner',
		admin: 'Administrator',
		moderator: 'Moderator',
		user: 'Member'
	};

	async function loadPeople() {
		try {
			[users, instance, server] = await Promise.all([
				api.adminUsers(find.trim()).then((r) => r.users),
				admin ? api.instance() : null,
				admin ? api.server() : null
			]);
			denied = false;
		} catch (e) {
			denied = e instanceof ApiError && e.status === 403;
			if (!denied) toasts.error(e);
		}
	}

	/** Read the list again, and the log, after something was done to someone. */
	async function changed() {
		done++;
		try {
			users = (await api.adminUsers(find.trim())).users;
		} catch (e) {
			toasts.error(e);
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

	/** Whoever can be acted on: a row of the list, or whom a report names. */
	type Person = Pick<AdminUser, 'id' | 'username' | 'role' | 'disabled'>;
	/** Told once something was done, and with false when it was taken back. */
	type Done = (stands: boolean) => void;

	/** Their name, bio and pictures go; what they track stays. */
	async function clearProfile(person: Person, then?: Done) {
		try {
			await api.clearProfile(person.id);
			toasts.push(`${person.username}'s profile is cleared`);
			then?.(true);
			done++;
		} catch (e) {
			toasts.error(e);
		}
	}

	const RANK: Record<Role, number> = { user: 0, moderator: 1, admin: 2, owner: 3 };

	/** Whether that account may be acted on from here, as the server decides it. */
	function manageable(person: Person): boolean {
		if (person.username === session.status?.username || person.role === 'owner') return false;
		return RANK[person.role] < RANK[role];
	}

	/** Who is being warned, and what to do once it is sent. */
	let warning = $state<{ person: Person; then?: Done } | null>(null);
	let warnOpen = $state(false);

	/** What a moderator may do about someone, in the list and on a report. */
	function moderation(person: Person, then?: Done): MenuEntry[] {
		return [
			{
				label: 'Warn',
				icon: 'shield',
				run: () => {
					warning = { person, then };
					warnOpen = true;
				}
			},
			{ label: 'Clear profile', icon: 'user', run: () => clearProfile(person, then) },
			{
				label: person.disabled ? 'Switch on' : 'Switch off',
				icon: person.disabled ? 'eye' : 'eye-off',
				run: () => setDisabled(person, !person.disabled, then)
			}
		];
	}

	function onReport(report: Report, then: Done): MenuEntry[] {
		const person: Person = {
			id: report.about_id,
			username: report.about,
			role: report.about_role,
			disabled: report.about_disabled
		};
		return manageable(person) ? moderation(person, then) : [];
	}

	/** An owner sets anyone's role but their own, another owner's included. */
	function roleSettable(user: AdminUser): boolean {
		return owner && user.username !== session.status?.username;
	}

	const NOW: Record<Role, string> = {
		owner: 'an owner',
		admin: 'an administrator',
		moderator: 'a moderator',
		user: 'a member'
	};

	async function setRole(user: AdminUser, to: Role) {
		try {
			const r = await api.updateUser(user.id, { role: to });
			user.role = r.role;
			toasts.push(`${user.username} is ${NOW[to]}`);
			done++;
		} catch (e) {
			toasts.error(e);
		}
	}

	async function setDisabled(person: Person, disabled: boolean, then?: Done) {
		try {
			await api.updateUser(person.id, { disabled });
			if (disabled) {
				toasts.undoable(`${person.username} is switched off`, async () => {
					await api.updateUser(person.id, { disabled: false });
					then?.(false);
					await changed();
				});
			} else {
				toasts.push(`${person.username} can sign in again`);
			}
			then?.(true);
			await changed();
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
				done++;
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
			done++;
		} catch (e) {
			toasts.error(e);
		}
	}

	const size = fileSize;

	$effect(() => {
		if (!denied) void loadPeople();
	});

	/** Everything that can be done to one account, behind its one button. */
	function personMenu(user: AdminUser, ev: MouseEvent) {
		showFrom(
			ev.currentTarget as HTMLElement,
			{
				title: user.username,
				items: () => {
					const items: MenuEntry[] = [];
					if (admin) {
						items.push({
							label: 'Badges',
							icon: 'sparkle',
							run: () => void goto(`/admin/badges?person=${user.id}`)
						});
					}
					if (roleSettable(user)) {
						items.push({
							label: 'Role',
							icon: 'crown',
							children: () =>
								(['user', 'moderator', 'admin', 'owner'] as const).map((r) => ({
									label: ROLE[r],
									checked: user.role === r,
									run: () => setRole(user, r)
								}))
						});
					}
					if (admin && manageable(user)) {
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
					}
					if (manageable(user)) {
						if (items.length) items.push('rule');
						items.push(...moderation(user));
					}
					if (admin && manageable(user)) {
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
<AdminWarn
	person={warning?.person ?? null}
	bind:open={warnOpen}
	onsent={() => {
		warning?.then?.(true);
		done++;
	}}
/>

<div class="page">
	<PhoneHead title="Administration" back="/" />

	{#if denied}
		<header class="page-head">
			<div>
				<h1>Administration</h1>
				<p class="sub">{sub}</p>
			</div>
		</header>
		<Empty
			art="none"
			title="This page is for moderators"
			hint="Ask whoever runs this instance if you need it."
		/>
	{:else}
		<div class="layout" class:alone={!admin} data-tab={tab}>
			<div class="main">
				<header class="page-head">
					<div>
						<h1>Administration</h1>
						<p class="sub">{sub}</p>
					</div>
					{#if admin}
						<div class="actions"><a class="btn" href="/admin/badges">Badges</a></div>
					{/if}
				</header>

				<!-- Only a phone draws these: a computer shows every part at once. -->
				<div class="tabs" role="tablist" aria-label="Administration">
					{#each parts as [id, name] (id)}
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
									{#if admin && !user.email}<span class="flag">No email</span>
									{:else if admin && !user.verified}<span class="flag">Email not confirmed</span
										>{/if}
								</span>
								<span class="joined">
									{prettyDate(user.created_at)}
									<span class="faint small">joined</span>
								</span>
								<span class="when">
									{when}
									<span class="faint small">
										{user.titles === 1 ? '1 title' : `${user.titles.toLocaleString()} titles`}
									</span>
								</span>
								{#if admin || manageable(user)}
									<button
										class="btn ghost icon-only"
										aria-label="Options for {user.username}"
										aria-haspopup="menu"
										onclick={(e) => personMenu(user, e)}
									>
										<Icon name="more" size={18} />
									</button>
								{/if}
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
					</div>
					<AdminReports
						onopen={(n) => (openReports = n)}
						actions={onReport}
						onchange={() => done++}
					/>
				</section>

				{#if admin}
					<section class="block" data-in="log">
						<div class="block-head">
							<h2>Log</h2>
							<span class="count">What administrators and moderators did, for 180 days</span>
						</div>
						<AdminLog version={done} />
					</section>
				{/if}
			</div>

			{#if admin}
				<div class="side">
					<section class="panel card" data-in="site">
						<h2>Announcement</h2>
						<AdminAnnouncement onchange={() => done++} />
					</section>

					<section class="panel card" data-in="site">
						<h2>Blocked sign-ups</h2>
						<AdminBlocks onchange={() => done++} />
					</section>

					<section class="panel card" data-in="people">
						<h2>This instance</h2>
						<dl class="facts">
							<div>
								<dt>Version</dt>
								<dd>{session.status?.version ?? '-'}</dd>
							</div>
							<div>
								<dt>Accounts</dt>
								<dd>{instance?.accounts ?? '-'}</dd>
							</div>
							<div>
								<dt>Titles kept</dt>
								<dd>{instance?.titles?.all.toLocaleString() ?? '-'}</dd>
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
								<dt>Database size</dt>
								<dd>{instance ? size(instance.database_bytes) : '-'}</dd>
							</div>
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
						<p class="faint small note">
							Administrators get a notification when one of these fails.
						</p>
					</section>
				</div>
			{/if}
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

	/* A moderator has no right column. */
	.layout.alone {
		grid-template-columns: minmax(0, 1fr);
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
		grid-template-columns: 36px minmax(0, 1fr) 116px 100px 90px 36px;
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
	.when .faint,
	.joined .faint {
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
	.joined,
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
		.page > .page-head,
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
			overflow-x: auto;
			margin: 0 calc(var(--page-pad) * -1);
			padding: 0 var(--page-pad);
			scrollbar-width: none;
		}

		.tabs .chip {
			flex: none;
		}

		.layout[data-tab='people'] [data-in]:not([data-in='people']),
		.layout[data-tab='reports'] [data-in]:not([data-in='reports']),
		.layout[data-tab='site'] [data-in]:not([data-in='site']),
		.layout[data-tab='server'] [data-in]:not([data-in='server']),
		.layout[data-tab='log'] [data-in]:not([data-in='log']) {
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
		.joined,
		.when {
			display: none;
		}
	}
</style>
