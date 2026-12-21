<script lang="ts">
	/**
	 * The foot of every page: one quiet row naming the pages about the site.
	 * Where its data comes from (TMDB's notice and logo), the status page, the
	 * API guide, the calendar app and the code are on About, a step away.
	 */
	import { page } from '$app/state';
	import { NAME } from '#lib/brand';

	/* The welcome is two steps with their own way on; nothing stands under it. */
	const shown = $derived(page.url.pathname !== '/welcome');
</script>

{#if shown}
	<footer class="site-footer">
		<nav aria-label="About {NAME}">
			<a href="/about">About</a>
			<a href="/whats-new">What's new</a>
			<a href="/privacy">Privacy</a>
			<a href="/terms">Terms</a>
		</nav>
	</footer>
{/if}

<style>
	.site-footer {
		padding: 36px var(--page-pad) 32px;
	}

	nav {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 4px 21px;
		font-size: 0.8125rem;
		font-weight: 500;
		line-height: 16px;
		/* Frog's own short words: never broken letter by letter. */
		overflow-wrap: normal;
	}

	nav a {
		color: var(--text-faint);
	}

	nav a:hover {
		color: var(--text);
	}

	/* Clear of the tab bar a phone draws over the foot of every page, and
	   each word tall enough for a finger. */
	@media (max-width: 760px) {
		.site-footer {
			padding-top: 8px;
			padding-bottom: calc(104px + env(safe-area-inset-bottom));
		}

		nav a {
			padding-block: 8px;
		}
	}
</style>
