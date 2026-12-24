<script lang="ts">
	import { api, type Report } from '#lib/api';
	import Icon from '#lib/components/Icon.svelte';
	import { prettyDate } from '#lib/format';
	import { showFrom, type MenuEntry } from '#lib/menu.svelte';
	import { toasts } from '#lib/toast.svelte';

	/** Administration → Reports: what members reported, open ones first. */

	let reports = $state<Report[]>([]);
	let loading = $state(true);
	let {
		onopen,
		actions,
		onchange
	}: {
		/** Tells the page's head how many reports nobody has handled; null while loading. */
		onopen?: (count: number | null) => void;
		/**
		 * What this moderator may do about the account a report names, none when
		 * they may do nothing. `done` is called once something was done, and
		 * with false when it was taken back.
		 */
		actions: (report: Report, done: (stands: boolean) => void) => MenuEntry[];
		/** Something was written to the log. */
		onchange?: () => void;
	} = $props();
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
			onchange?.();
		} catch (e) {
			toasts.error(e);
		}
	}

	/** Acting on a report closes it, and every report of that account shows how it stands now. */
	async function acted(report: Report, stands: boolean) {
		await setHandled(report, stands);
		try {
			reports = (await api.reports()).reports;
		} catch (e) {
			toasts.error(e);
		}
	}

	/** Why they were reported, and how that account stands. */
	function standing(report: Report): string {
		const parts = [REASON[report.reason]];
		if (report.warnings === 1) parts.push('Warned once');
		else if (report.warnings) parts.push(`Warned ${report.warnings} times`);
		if (report.about_disabled) parts.push('Switched off');
		return parts.join(' · ');
	}

	function menuFor(report: Report): MenuEntry[] {
		return actions(report, (stands) => void acted(report, stands));
	}
</script>

{#if reports.length}
	<ul class="list-pane">
		{#each reports as report (report.id)}
			<li class:done={report.handled_at}>
				<span class="what">
					<strong><a href="/people/{encodeURIComponent(report.about)}">{report.about}</a></strong>
					<span class="reason">{standing(report)}</span>
					{#if report.note}<span class="note">{report.note}</span>{/if}
					<span class="from">From {report.from}, {prettyDate(report.at)}</span>
				</span>
				<span class="do">
					<button class="btn small" onclick={() => setHandled(report, !report.handled_at)}>
						{report.handled_at ? 'Open again' : 'Done'}
					</button>
					{#if menuFor(report).length}
						<button
							class="btn small"
							aria-haspopup="menu"
							aria-label="Act on {report.about}"
							onclick={(e) =>
								showFrom(e.currentTarget, { title: report.about, items: () => menuFor(report) }, e)}
						>
							Act <Icon name="chevron-down" size={13} />
						</button>
					{/if}
				</span>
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

	li.done .what {
		opacity: 0.6;
	}

	.do {
		flex: none;
		display: flex;
		gap: 8px;
	}

	@media (max-width: 600px) {
		li {
			flex-direction: column;
			align-items: stretch;
			gap: 12px;
		}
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
