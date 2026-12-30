<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import Icon from '#lib/components/Icon.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { session } from '#lib/session.svelte';
	import { settings } from '#lib/settings.svelte';

	interface Group {
		title: string;
		items: string[];
	}

	interface Release {
		version: string;
		codename: string;
		date: string;
		intro: string;
		groups: Group[];
	}

	let releases = $state<Release[]>([]);
	let loading = $state(true);

	$effect(() => {
		void fetch('/changelog.json')
			.then((r) => (r.ok ? r.json() : []))
			.then((r: Release[]) => (releases = r))
			.catch(() => (releases = []))
			.finally(() => (loading = false));
	});

	// Opening this page is what clears the dot in the navigation.
	$effect(() => {
		const version = session.status?.version;
		if (version && settings.loaded && settings.current.lastSeenVersion !== version) {
			settings.set('lastSeenVersion', version);
		}
	});

	const current = $derived(session.status?.version ?? '');

	/**
	 * Render one changelog line.
	 *
	 * Everything is escaped first, then a small allowlist of inline tags is
	 * put back. Escaping only `<` left `&lt;kbd>` behind, because the closing
	 * angle bracket was never escaped and so never matched on the way out.
	 */
	function render(item: string): string {
		return (
			item
				.replace(/&/g, '&amp;')
				.replace(/</g, '&lt;')
				.replace(/>/g, '&gt;')
				// A quote in a link's address would close its href and add attributes.
				.replace(/"/g, '&quot;')
				.replace(/&lt;(\/?)(kbd|em|strong|code)&gt;/g, '<$1$2>')
				.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>')
				.replace(/`([^`]+)`/g, '<code>$1</code>')
				.replace(
					/\[([^\]]+)\]\(([^)]+)\)/g,
					'<a href="$2" rel="noreferrer noopener" target="_blank">$1</a>'
				)
		);
	}

	/** The newest two are open; the ones before them are rows that open. */
	const OPEN = 2;
	let opened = $state<Record<string, boolean>>({});

	/** The list beside the notes names the newest few until asked for all. */
	const FEW = 4;
	let all = $state(false);
	const listed = $derived(all ? releases : releases.slice(0, FEW));

	/** A release's day, the month in full; a phone's panel has no room for the year. */
	function when(release: Release, year = true): string {
		const date = new Date(release.date);
		if (Number.isNaN(date.getTime())) return release.date;
		return date.toLocaleDateString(undefined, {
			day: 'numeric',
			month: 'long',
			year: year ? 'numeric' : undefined
		});
	}

	/** From the list: opens a release that is still a row, and goes to it. */
	function go(event: MouseEvent, version: string) {
		event.preventDefault();
		opened[version] = true;
		const place = document.getElementById(`v${version}`);
		history.replaceState(history.state, '', `#v${version}`);
		// After the row has opened, so the release is where it will stay.
		requestAnimationFrame(() => place?.scrollIntoView({ block: 'start', behavior: 'smooth' }));
	}
</script>

<svelte:head>
	<title>{pageTitle("What's new")}</title>
</svelte:head>

{#snippet notes(release: Release)}
	{#each release.groups as group (group.title)}
		<section class="group">
			<h3>{group.title}</h3>
			<ul>
				{#each group.items as item, i (i)}
					<!-- eslint-disable-next-line svelte/no-at-html-tags -->
					<li>{@html render(item)}</li>
				{/each}
			</ul>
		</section>
	{/each}
{/snippet}

<div class="page">
	<PhoneHead title="What's new" back="/" />

	<div class="columns">
		<div class="main">
			<header class="page-head">
				<h1>What's new</h1>
			</header>

			{#if loading}
				<Spinner label="Reading the notes" />
			{:else if !releases.length}
				<p class="muted">No release notes are bundled with this build.</p>
			{:else}
				<ol class="releases">
					{#each releases as release, at (release.version)}
						<li class="release" id="v{release.version}">
							{#if at < OPEN}
								<article class="open">
									<div class="top">
										<h2>{release.version}</h2>
										{#if release.codename}<span class="tag">{release.codename}</span>{/if}
										{#if release.version === current}<span class="tag now">Installed</span>{/if}
										{#if release.date}
											<time class="date" datetime={release.date}>
												<span class="long">{when(release)}</span>
												<span class="short">{when(release, false)}</span>
											</time>
										{/if}
									</div>
									{@render notes(release)}
								</article>
							{:else}
								<details class="older" bind:open={opened[release.version]}>
									<summary>
										<strong>{release.version}</strong>
										<span class="about">
											{release.codename}{#if release.codename && release.date}<span class="long"
													>&nbsp;&nbsp;·&nbsp;&nbsp;</span
												>{/if}{#if release.date}<span class="long">{when(release)}</span>{/if}
										</span>
										{#if release.version === current}<span class="tag now">Installed</span>{/if}
										<Icon name="chevron-right" size={16} />
									</summary>
									<div class="folded">
										{@render notes(release)}
									</div>
								</details>
							{/if}
						</li>
					{/each}
				</ol>
			{/if}
		</div>

		{#if releases.length}
			<nav class="versions" aria-label="Versions">
				<h2>Versions</h2>
				<ul>
					{#each listed as release (release.version)}
						<li>
							<a
								href="#v{release.version}"
								class:on={release.version === current}
								onclick={(e) => go(e, release.version)}
							>
								<span>{release.version}</span>
								<small>{when(release)}</small>
							</a>
						</li>
					{/each}
				</ul>
				{#if releases.length > FEW}
					<button class="all" aria-expanded={all} onclick={() => (all = !all)}>
						{all ? 'Newest only' : 'All versions'}
					</button>
				{/if}
			</nav>
		{/if}
	</div>
</div>

<style>
	/* The frame's two columns: the notes, and the list of versions beside
	   them from where their first panel starts. */
	.columns {
		display: grid;
		grid-template-columns: minmax(0, 820fr) minmax(0, 420fr);
		gap: 40px;
		align-items: start;
	}

	.page-head {
		margin-bottom: 14px;
	}

	.releases {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 14px;
	}

	.release {
		scroll-margin-top: calc(var(--header-h) + 16px);
	}

	.open,
	.folded {
		display: flex;
		flex-direction: column;
		gap: 10px;
	}

	.open {
		padding: 22px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
	}

	.top {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 29px;
	}

	.top h2 {
		font-size: 1.5rem;
		line-height: 29px;
		font-variant-numeric: tabular-nums;
	}

	/* A release's name, and "Installed" on the one that is running. */
	.tag {
		flex: none;
		padding: 3px 8px;
		border-radius: 8px;
		background: color-mix(in srgb, var(--accent) 20%, transparent);
		color: var(--accent-tint);
		font-size: 0.6875rem;
		font-weight: 600;
		line-height: 13px;
		white-space: nowrap;
	}

	.tag.now {
		background: var(--bg-elev-2);
		color: var(--text-dim);
	}

	.date {
		margin-left: auto;
		color: var(--text-faint);
		font-size: 0.75rem;
		white-space: nowrap;
	}

	.short {
		display: none;
	}

	.group {
		display: flex;
		flex-direction: column;
		gap: 10px;
	}

	.group h3 {
		color: var(--text-faint);
		font-family: inherit;
		font-size: 0.6875rem;
		font-weight: 600;
		line-height: 13px;
		letter-spacing: 0.07em;
		text-transform: uppercase;
	}

	.group ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 10px;
	}

	/* A hanging bullet: every line of a note starts under its first word. */
	.group li {
		position: relative;
		padding-left: 16px;
		color: var(--text-dim);
		font-size: 0.875rem;
		line-height: 21px;
	}

	.group li::before {
		content: '';
		position: absolute;
		left: 3px;
		top: 8.5px;
		width: 5px;
		height: 5px;
		border-radius: 50%;
		background: var(--text-faint);
	}

	.group li :global(strong) {
		color: var(--text);
		font-weight: 600;
	}

	.group li :global(code) {
		font-family: var(--font-mono);
		font-size: 0.88em;
		background: var(--bg-elev-2);
		padding: 1px 5px;
		border-radius: 4px;
	}

	.group li :global(kbd) {
		display: inline-block;
		padding: 1px 6px;
		border-radius: 5px;
		border: 1px solid var(--line-strong);
		background: var(--bg-elev-2);
		font-family: var(--font-mono);
		font-size: 0.82em;
	}

	.group li :global(a) {
		color: var(--accent);
		text-decoration: underline;
	}

	/* An earlier release: a row that opens into its notes. */
	.older {
		border: 1px solid var(--line);
		border-radius: 18px;
		background: var(--bg-elev);
	}

	.older summary {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 43px;
		padding: 0 14px;
		border-radius: 18px;
		list-style: none;
		cursor: pointer;
	}

	.older summary::-webkit-details-marker {
		display: none;
	}

	.older summary strong {
		font-size: 1rem;
		font-weight: 600;
		line-height: 19px;
		font-variant-numeric: tabular-nums;
	}

	.about {
		min-width: 0;
		overflow: hidden;
		color: var(--text-faint);
		font-size: 0.8125rem;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.older summary :global(.icon) {
		flex: none;
		margin-left: auto;
		color: var(--text-dim);
		transition: rotate var(--fast) var(--ease);
	}

	.older[open] summary :global(.icon) {
		rotate: 90deg;
	}

	.folded {
		padding: 6px 22px 22px;
	}

	.versions {
		position: sticky;
		top: calc(var(--header-h) + 16px);
		display: flex;
		flex-direction: column;
		gap: 2px;
		max-height: calc(100dvh - var(--header-h) - 32px);
		/* Level with the first panel, under the page's name. */
		margin-top: 66px;
		padding: 16px;
		overflow-y: auto;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
	}

	.versions h2 {
		font-size: 1rem;
		line-height: 19px;
	}

	.versions ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.versions a {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		min-height: 31px;
		color: var(--text-dim);
		font-size: 0.875rem;
		font-weight: 500;
		font-variant-numeric: tabular-nums;
	}

	.versions a:hover,
	.versions a.on {
		color: var(--text);
	}

	.versions a.on {
		font-weight: 600;
	}

	.versions small {
		color: var(--text-faint);
		font-size: 0.8125rem;
		font-weight: 400;
	}

	.all {
		align-self: flex-start;
		padding: 0;
		border: 0;
		background: none;
		color: var(--accent);
		font: inherit;
		font-size: 0.8125rem;
		font-weight: 600;
		line-height: 16px;
		cursor: pointer;
	}

	.all:hover {
		text-decoration: underline;
	}

	/* One column: the notes alone, which name every version themselves. */
	@media (max-width: 1000px) {
		.columns {
			grid-template-columns: minmax(0, 1fr);
		}

		.versions {
			display: none;
		}
	}

	@media (max-width: 760px) {
		/* The phone's header names the page. */
		.page-head {
			display: none;
		}

		.releases {
			gap: 10px;
		}

		.open {
			padding: 16px;
		}

		.top {
			min-height: 24px;
		}

		.top h2 {
			font-size: 1.25rem;
			line-height: 24px;
		}

		.long {
			display: none;
		}

		.short {
			display: inline;
		}

		.group li {
			font-size: 0.8125rem;
			line-height: 19px;
		}

		.group li::before {
			top: 7.5px;
		}

		.folded {
			padding: 4px 16px 16px;
		}
	}
</style>
