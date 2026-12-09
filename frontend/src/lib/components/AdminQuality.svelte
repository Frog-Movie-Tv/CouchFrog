<script lang="ts">
	/**
	 * Administration's list of titles an administrator listed or hid by hand,
	 * over the rules. Each is changed on its own page; here it can be handed
	 * back to the rules.
	 */
	import { api, img, type QualityOverride } from '#lib/api';
	import { toasts } from '#lib/toast.svelte';
	import { relativeDate } from '#lib/format';

	let items = $state<QualityOverride[] | null>(null);

	$effect(() => {
		api
			.qualityOverrides()
			.then((r) => (items = r.items))
			.catch((e) => toasts.error(e));
	});

	async function release(o: QualityOverride) {
		try {
			await api.setQuality(o.title_id, null);
			items = (items ?? []).filter((i) => i.title_id !== o.title_id);
			toasts.undoable(`${o.name} follows the rules again.`, async () => {
				await api.setQuality(o.title_id, o.tier);
				items = [o, ...(items ?? [])];
			});
		} catch (e) {
			toasts.error(e);
		}
	}
</script>

{#if items === null}
	<p class="faint">Loading…</p>
{:else if items.length === 0}
	<p class="faint">
		Every title follows the rules. Choose Listing at the bottom of a title's page to list or hide it
		by hand.
	</p>
{:else}
	<ul class="list-pane">
		{#each items as o (o.title_id)}
			<li>
				<a class="who" href="/t/{o.title_id}">
					{#if o.poster_path}<img src={img(o.poster_path, 'w92')} alt="" loading="lazy" />{/if}
					<span class="name">{o.name}</span>
				</a>
				<span class="faint">
					{o.tier === 'listable' ? 'Always listed' : 'Never listed'}
					· {relativeDate(o.set_at)}
					{#if o.judged && o.judged !== 'listable'}· rules: {o.reason ?? 'hidden'}{/if}
				</span>
				<button class="btn ghost small" onclick={() => void release(o)}>Follow rules</button>
			</li>
		{/each}
	</ul>
{/if}

<style>
	li {
		display: flex;
		align-items: center;
		gap: 12px;
		flex-wrap: wrap;
		padding: 8px 12px;
	}

	.who {
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
		flex: 1;
		color: inherit;
		text-decoration: none;
	}

	img {
		width: 32px;
		height: 48px;
		object-fit: cover;
		border-radius: 4px;
	}

	.name {
		font-weight: 600;
	}
</style>
