<script lang="ts">
	/**
	 * For an administrator only: whether this title is listed in search and
	 * every row, as the rules decide or as they say. Nobody else sees it.
	 */
	import { api, type QualityStanding, type QualityTier } from '#lib/api';
	import { session } from '#lib/session.svelte';
	import { toasts } from '#lib/toast.svelte';
	import Select from '#lib/components/Select.svelte';

	let { titleId }: { titleId: number } = $props();

	let standing = $state<QualityStanding | null>(null);

	$effect(() => {
		const id = titleId;
		standing = null;
		if (!session.status?.is_admin) return;
		api
			.quality(id)
			.then((s) => {
				if (id === titleId) standing = s;
			})
			.catch(() => {});
	});

	const RULES = 'rules';
	const options = $derived.by(() => {
		const judged = standing?.judged;
		const said =
			judged === 'listable'
				? 'Listed'
				: judged
					? `Hidden${standing?.reason ? `: ${standing.reason}` : ''}`
					: 'Not judged yet';
		return [
			{ value: RULES, label: `As the rules say (${said})` },
			{ value: 'listable', label: 'Always list' },
			{ value: 'hidden', label: 'Never list' }
		];
	});

	async function choose(value: string) {
		const tier = value === RULES ? null : (value as QualityTier);
		try {
			standing = await api.setQuality(titleId, tier);
		} catch (e) {
			toasts.error(e);
		}
	}
</script>

{#if standing}
	<section class="block listing">
		<h2>Listing</h2>
		<p class="faint">
			Whether this title shows in search and every row. Libraries keep it either way.
		</p>
		<Select
			label="Listing"
			value={standing.override ?? RULES}
			{options}
			onchange={(v) => void choose(v)}
		/>
	</section>
{/if}

<style>
	.listing {
		display: grid;
		gap: 8px;
		max-width: 520px;
	}

	.listing h2 {
		font-size: 1.1rem;
	}
</style>
