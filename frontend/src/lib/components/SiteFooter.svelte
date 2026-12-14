<script lang="ts">
	/**
	 * The foot of every page: the pages about the site, where its data comes
	 * from (TMDB's terms ask for their notice and logo), and the status page,
	 * the API guide and the calendar app once their addresses are set, and the
	 * code on GitHub, since it is open source.
	 */
	import { NAME, REPOSITORY } from '#lib/brand';
	import { session } from '#lib/session.svelte';

	const links = $derived(session.status?.links);
	const version = $derived(session.status?.version ?? '');
</script>

<footer class="site-footer">
	<!-- Two groups, the site's own pages and the places beside it, so a
	     phone shows two even rows instead of one row wrapping wherever it
	     runs out of room. -->
	<nav aria-label="About {NAME}">
		<span class="group">
			<a href="/about">About</a>
			<a href="/privacy">Privacy</a>
			<a href="/terms">Terms</a>
			<a href="/whats-new"
				>What's new{#if version}&nbsp;<span class="version faint">{version}</span>{/if}</a
			>
		</span>
		<span class="group">
			{#if links?.status}<a href={links.status} rel="noopener">Status</a>{/if}
			{#if links?.api}<a href={links.api} rel="noopener">API</a>{/if}
			{#if links?.calendar}<a href={links.calendar} rel="noopener">Calendar app</a>{/if}
			<a href={REPOSITORY} target="_blank" rel="noopener">GitHub</a>
		</span>
	</nav>
	<p class="credits faint">
		<a class="tmdb" href="https://www.themoviedb.org" target="_blank" rel="noreferrer noopener"
			><img src="/tmdb.svg" alt="TMDB" width="122" height="9" /></a
		>
		This product uses the TMDB API but is not endorsed or certified by TMDB. Data also from AniList, TVmaze,
		Open Library and Wikidata. <a href="/about#credits">Credits</a>
	</p>
</footer>

<style>
	.site-footer {
		display: grid;
		justify-items: center;
		gap: 10px;
		padding: 32px var(--page-pad) 36px;
		text-align: center;
	}

	nav,
	.group {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 0 18px;
	}

	nav {
		font-size: 0.82rem;
		font-weight: 600;
		/* Frog's own short words: never broken letter by letter. */
		overflow-wrap: normal;
	}

	.version {
		font-weight: 500;
		font-variant-numeric: tabular-nums;
	}

	nav a {
		color: var(--text-dim);
		/* Tall enough for a finger, and each row clear of the next: the
		   padding is the space between rows. */
		padding-block: 5px;
	}

	nav a:hover {
		color: var(--text);
	}

	/* TMDB's own logo, as their terms ask, unaltered and smaller than ours. */
	.tmdb {
		display: block;
		width: fit-content;
		margin: 2px auto 8px;
	}

	.tmdb img {
		display: block;
		height: 9px;
		width: auto;
	}

	.credits {
		max-width: min(64ch, 100%);
		margin: 0;
		padding: 10px 20px;
		border: 1px solid var(--line);
		border-radius: 18px;
		background: var(--bg-elev);
		background-image: var(--grain);
		font-size: 0.75rem;
		line-height: 1.5;
	}

	.credits a {
		text-decoration: underline;
	}

	/* Clear of the tab bar a phone draws over the foot of every page. */
	@media (max-width: 760px) {
		.site-footer {
			padding-bottom: calc(104px + env(safe-area-inset-bottom));
		}

		/* One group a row. */
		nav {
			flex-direction: column;
			align-items: center;
		}
	}
</style>
