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
	<nav aria-label="About {NAME}">
		<a href="/about">About</a>
		<a href="/privacy">Privacy</a>
		<a href="/terms">Terms</a>
		{#if links?.status}<a href={links.status} rel="noopener">Status</a>{/if}
		{#if links?.api}<a href={links.api} rel="noopener">API</a>{/if}
		{#if links?.calendar}<a href={links.calendar} rel="noopener">Calendar app</a>{/if}
		<a href={REPOSITORY} target="_blank" rel="noopener">GitHub</a>
		<a href="/whats-new">What's new{version ? ` · ${version}` : ''}</a>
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

	nav {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 4px 18px;
		font-size: 0.82rem;
		font-weight: 600;
	}

	nav a {
		color: var(--text-dim);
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
		font-size: 0.7rem;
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
	}
</style>
