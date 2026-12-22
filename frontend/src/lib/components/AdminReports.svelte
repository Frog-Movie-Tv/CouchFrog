<script lang="ts">
	import { api, type Report } from '#lib/api';
	import { prettyDate } from '#lib/format';
	import { toasts } from '#lib/toast.svelte';

	/** Administration → Reports: what members reported, open ones first. */

	let reports = $state<Report[]>([]);
	let loading = $state(true);
	/** Tells the page's head how many reports nobody has handled; null while loading. */
	let { onopen }: { onopen?: (count: number | null) => void } = $props();
	$effect(() => {
		onopen?.(loading ? null : reports.filter((r) => !r.handled_at).length);
	});

	const REASON: Record<Report['reason'], string> = {
		spam: 'Spam',
		abuse: 'Abuse or harassment',
		impersonation: 'Pretending to be someone',
		other: 'Something else'
	};

	api
		.reports()
		.then((r) => (reports = r.reports))
		.catch(toasts.error)
		.finally(() => (loading = false));

	async function setHandled(report: Report, handled: boolean) {
		try {
			await api.setReport(report.id, handled);
			report.handled_at = handled ? new Date().toISOString() : null;
		} catch (e) {
			toasts.error(e);
		}
	}
</script>

{#if reports.length}
	<ul class="list-pane">
		{#each reports as report (report.id)}
			<li class:done={report.handled_at}>
				<span class="what">
					<strong><a href="/people/{encodeURIComponent(report.about)}">{report.about}</a></strong>
					<span class="reason">{REASON[report.reason]}</span>
					{#if report.note}<span class="note">{report.note}</span>{/if}
					<span class="from">From {report.from}, {prettyDate(report.at)}</span>
				</span>
				<button class="btn small" onclick={() => setHandled(report, !report.handled_at)}>
					{report.handled_at ? 'Open again' : 'Done'}
				</button>
			</li>
		{/each}
	</ul>
{/if}

<style>
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	li {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		padding: 14px 18px;
	}

	li.done {
		opacity: 0.6;
	}

	.what {
		display: flex;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
	}

	.what strong a {
		color: var(--text);
		font-size: 0.9375rem;
		font-weight: 600;
		text-decoration: none;
	}

	.reason,
	.note {
		color: var(--text-dim);
		font-size: 0.8125rem;
	}

	.from {
		color: var(--text-faint);
		font-size: 0.75rem;
	}
</style>
