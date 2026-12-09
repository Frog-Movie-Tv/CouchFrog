<script lang="ts">
	import { api } from '#lib/api';
	import Select from '#lib/components/Select.svelte';
	import { toasts } from '#lib/toast.svelte';
	import type { Account, ProfileHide, ProfileVisibility } from '#lib/types';

	/** Privacy: who sees your profile, and what on it stays yours. */
	let account = $state<Account | null>(null);

	api
		.account()
		.then((a) => (account = a))
		.catch(toasts.error);

	const VISIBILITY: { value: ProfileVisibility; label: string }[] = [
		{ value: 'public', label: 'Everyone' },
		{ value: 'members', label: 'Signed-in members' },
		{ value: 'following', label: 'People you follow' },
		{ value: 'private', label: 'Only you' }
	];

	const PARTS: { id: ProfileHide; label: string; hint: string }[] = [
		{ id: 'library', label: 'Library', hint: 'Your library, Bookshelf and what you are watching' },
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
		<div class="row">
			<span class="label">
				<strong>Who sees your profile</strong>
				<span class="faint">Everyone else finds no profile by your name</span>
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
	<p class="faint small note">Search engines never list profiles.</p>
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
	}

	@media (max-width: 560px) {
		.row:first-child {
			align-items: flex-start;
			flex-direction: column;
			gap: 10px;
		}
	}
</style>
