<script lang="ts">
	import { api } from '#lib/api';
	import { logSentence } from '#lib/admin-log';
	import { clockTime, relativeDate } from '#lib/format';
	import { toasts } from '#lib/toast.svelte';
	import type { AdminLogLine } from '#lib/types';

	/**
	 * Administration → Log: who did what, newest first. `version` changes when
	 * something was just done on this page, and the newest are read again.
	 */
	let { version = 0 }: { version?: number } = $props();

	let lines = $state<AdminLogLine[]>([]);
	let more = $state(false);
	let loading = $state(true);

	async function load(before?: number) {
		loading = true;
		try {
			const page = await api.adminLog(before);
			lines = before === undefined ? page.lines : [...lines, ...page.lines];
			more = page.more;
		} catch (e) {
			toasts.error(e);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		void version;
		void load();
	});
</script>

{#if lines.length}
	<ul class="list-pane">
		{#each lines as line (line.id)}
			{@const s = logSentence(line)}
			<li>
				<span class="what">
					<span>
						<strong>{s.by}</strong>
						{s.did}
						{#if s.about}<a href="/people/{encodeURIComponent(s.about)}">{s.about}</a>{/if}
						{s.after}
					</span>
					{#if s.quote}<span class="quote">{s.quote}</span>{/if}
				</span>
				<span class="at">{relativeDate(line.at)}, {clockTime(line.at)}</span>
			</li>
		{/each}
	</ul>
	{#if more}
		<button class="btn small" disabled={loading} onclick={() => load(lines.at(-1)?.id)}>
			Show more
		</button>
	{/if}
{:else if !loading}
	<p class="faint">Nothing yet.</p>
{/if}

<style>
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	li {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 16px;
		padding: 11px 18px;
		font-size: 0.875rem;
	}

	.what {
		display: flex;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
		color: var(--text-dim);
	}

	.what strong,
	.what a {
		color: var(--text);
		font-weight: 600;
	}

	.what a {
		text-decoration: none;
	}

	.what a:hover {
		text-decoration: underline;
	}

	.quote {
		color: var(--text-faint);
		font-size: 0.8125rem;
	}

	.at {
		flex: none;
		color: var(--text-faint);
		font-size: 0.75rem;
		white-space: nowrap;
	}

	.btn {
		justify-self: start;
	}

	p {
		margin: 0;
	}

	@media (max-width: 600px) {
		li {
			flex-direction: column;
			gap: 4px;
		}
	}
</style>
