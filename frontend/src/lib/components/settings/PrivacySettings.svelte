<script lang="ts">
	import { api, type KeptPerson, type PrivacyKept, type Shares } from '#lib/api';
	import Avatar from '#lib/components/Avatar.svelte';
	import Select from '#lib/components/Select.svelte';
	import { toasts } from '#lib/toast.svelte';
	import type { Account, ProfileHide, ProfileVisibility } from '#lib/types';

	/** Privacy: who sees your profile, and what on it stays yours. */
	let account = $state<Account | null>(null);

	let kept = $state<PrivacyKept | null>(null);

	api
		.account()
		.then((a) => (account = a))
		.catch(toasts.error);
	api
		.privacy()
		.then((k) => (kept = k))
		.catch(toasts.error);

	/** What each choice means, under the choice itself. */
	const MEANS: Record<ProfileVisibility, string> = {
		public: 'Anyone can open your profile',
		members: 'Anyone signed in can open your profile',
		followers:
			'Only followers you accept can open your profile. Other members see your name and picture',
		following: 'Only the people you follow can open your profile',
		private: 'Nobody else finds a profile by your name'
	};

	const KINDS: { id: keyof Shares; label: string }[] = [
		{ id: 'films', label: 'Films' },
		{ id: 'shows', label: 'Shows' },
		{ id: 'reading', label: 'Reading' }
	];

	async function setShare(id: keyof Shares, on: boolean) {
		if (!kept) return;
		const before = kept.shares;
		const shares = { ...before, [id]: on };
		kept.shares = shares;
		try {
			await api.setShares(shares);
		} catch (e) {
			kept.shares = before;
			toasts.error(e);
		}
	}

	async function release(person: KeptPerson, blocked: boolean) {
		if (!kept) return;
		try {
			await (blocked ? api.unblock(person.username) : api.unmute(person.username));
			if (blocked) kept.blocked = kept.blocked.filter((p) => p.username !== person.username);
			else kept.muted = kept.muted.filter((p) => p.username !== person.username);
		} catch (e) {
			toasts.error(e);
		}
	}

	const VISIBILITY: { value: ProfileVisibility; label: string }[] = [
		{ value: 'public', label: 'Everyone' },
		{ value: 'members', label: 'Signed-in members' },
		{ value: 'followers', label: 'Followers you accept' },
		{ value: 'following', label: 'People you follow' },
		{ value: 'private', label: 'Only you' }
	];

	const PARTS: { id: ProfileHide; label: string; hint: string }[] = [
		{
			id: 'library',
			label: 'Library',
			hint: 'Your library, Bookshelf, list of ratings and what you are watching'
		},
		{ id: 'ratings', label: 'Ratings', hint: 'Every score, and your taste match' },
		{ id: 'stats', label: 'Stats', hint: 'Figures and favourite genres' }
	];

	async function setVisibility(value: string) {
		try {
			account = await api.updateProfile({ visibility: value as ProfileVisibility });
		} catch (e) {
			toasts.error(e);
		}
	}

	async function setShown(part: ProfileHide, shown: boolean) {
		if (!account) return;
		const hides = shown
			? account.hides.filter((h) => h !== part)
			: [...account.hides.filter((h) => h !== part), part];
		try {
			account = await api.updateProfile({ hides });
		} catch (e) {
			toasts.error(e);
		}
	}
</script>

{#if account}
	<div class="rows list-pane">
		<div class="row who-sees">
			<span class="label">
				<strong>Who sees your profile</strong>
				<span class="faint">{MEANS[account.visibility]}</span>
			</span>
			<Select
				label="Who sees your profile"
				value={account.visibility}
				options={VISIBILITY}
				onchange={setVisibility}
			/>
		</div>
		{#each PARTS as part (part.id)}
			<label class="row">
				<span class="label">
					<strong>Show {part.label.toLowerCase()}</strong>
					<span class="faint">{part.hint}</span>
				</span>
				<input
					type="checkbox"
					class="toggle-switch"
					checked={!account.hides.includes(part.id)}
					disabled={account.visibility === 'private'}
					onchange={(e) => setShown(part.id, e.currentTarget.checked)}
				/>
			</label>
		{/each}
	</div>
	<p class="faint small note">
		Search engines never list profiles. Keep a single title to yourself from its … menu.
	</p>
{/if}

{#if kept}
	<h3>In Activity</h3>
	<div class="rows list-pane">
		{#each KINDS as kind (kind.id)}
			<label class="row">
				<span class="label">
					<strong>{kind.label}</strong>
					<span class="faint">Others see what you {kind.id === 'reading' ? 'read' : 'watch'}</span>
				</span>
				<input
					type="checkbox"
					class="toggle-switch"
					checked={kept.shares[kind.id]}
					onchange={(e) => setShare(kind.id, e.currentTarget.checked)}
				/>
			</label>
		{/each}
	</div>

	{#each [{ title: 'Muted', list: kept.muted, blocked: false }, { title: 'Blocked', list: kept.blocked, blocked: true }] as group (group.title)}
		{#if group.list.length}
			<h3>{group.title}</h3>
			<ul class="rows list-pane">
				{#each group.list as person (person.username)}
					<li class="row person">
						<span class="who">
							<Avatar src={person.avatar} name={person.username} size={32} />
							<strong>{person.display_name ?? person.username}</strong>
						</span>
						<button class="btn" onclick={() => release(person, group.blocked)}>
							{group.blocked ? 'Unblock' : 'Unmute'}
						</button>
					</li>
				{/each}
			</ul>
		{/if}
	{/each}
{/if}

<style>
	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 20px;
		padding: 15px 18px;
		cursor: pointer;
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

	.note {
		margin: 10px 4px 0;
		font-size: 0.78rem;
		line-height: 1.45;
	}

	h3 {
		margin: 24px 4px 10px;
		font-size: 0.95rem;
	}

	ul.rows {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.person {
		cursor: default;
	}

	.who {
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
	}

	/* On a phone the choice goes under its words; switches stay beside theirs. */
	@media (max-width: 560px) {
		.row.who-sees {
			align-items: flex-start;
			flex-direction: column;
			gap: 10px;
		}
	}
</style>
