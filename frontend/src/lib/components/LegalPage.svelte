<script lang="ts">
	/**
	 * Privacy and Terms: a short summary first, then numbered sections with a
	 * contents list beside them on a wide screen, and a way to ask at the end.
	 * Sections are the page's own `<h2>`s, named and listed here as it draws.
	 */
	import type { Snippet } from 'svelte';
	import { pageTitle } from '#lib/brand';
	import Icon from '#lib/components/Icon.svelte';
	import { session } from '#lib/session.svelte';

	interface Props {
		title: string;
		updated: string;
		/** The few things to know, before the detail. */
		summary: string[];
		/** What the contact card asks about: "your privacy", "these terms". */
		about: string;
		children: Snippet;
	}

	let { title, updated, summary, about, children }: Props = $props();

	const contact = $derived(session.status?.links?.contact ?? null);

	let body: HTMLElement | undefined = $state();
	let sections = $state<{ id: string; label: string }[]>([]);

	$effect(() => {
		if (!body) return;
		sections = [...body.querySelectorAll('h2')].map((h) => {
			const label = h.textContent?.trim() ?? '';
			h.id ||= label
				.toLowerCase()
				.replace(/[^a-z0-9]+/g, '-')
				.replace(/^-|-$/g, '');
			return { id: h.id, label };
		});
	});
</script>

<svelte:head>
	<title>{pageTitle(title)}</title>
</svelte:head>

<div class="page legal">
	<header>
		<h1>{title}</h1>
		<p class="faint updated">Last updated {updated}</p>
	</header>

	<section class="card summary" aria-label="In short">
		<h2 class="summary-title">In short</h2>
		<ul>
			{#each summary as line (line)}
				<li><Icon name="check" size={16} /> <span>{line}</span></li>
			{/each}
		</ul>
	</section>

	<div class="layout">
		{#if sections.length}
			<nav class="contents" aria-label="On this page">
				<strong class="faint">On this page</strong>
				<ol>
					{#each sections as s (s.id)}
						<li><a href="#{s.id}">{s.label}</a></li>
					{/each}
				</ol>
			</nav>
		{/if}

		<article class="body" bind:this={body}>
			{@render children()}
		</article>
	</div>

	<section class="card ask">
		<span class="ask-icon"><Icon name="envelope" size={22} /></span>
		<div>
			<strong>Questions about {about}?</strong>
			{#if contact}
				<p class="muted">Write to us and a person reads it.</p>
			{:else}
				<p class="muted">Ask the people who run this site.</p>
			{/if}
		</div>
		{#if contact}
			<a class="btn primary" href="mailto:{contact}">{contact}</a>
		{/if}
	</section>
</div>

<style>
	.legal {
		max-width: 1040px;
		margin-inline: auto;
		display: grid;
		gap: 24px;
	}

	header h1 {
		margin: 8px 0 4px;
	}

	.updated {
		margin: 0;
		font-size: 0.85rem;
	}

	.summary {
		padding: 20px 24px;
	}

	.summary-title {
		margin: 0 0 10px;
		font-size: 1rem;
	}

	.summary ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
		gap: 10px 24px;
	}

	.summary li {
		display: flex;
		gap: 10px;
		align-items: flex-start;
		line-height: 1.45;
	}

	.summary li :global(svg) {
		flex: none;
		margin-top: 3px;
		color: var(--accent);
	}

	.layout {
		display: grid;
		grid-template-columns: 220px minmax(0, 1fr);
		gap: 40px;
		align-items: start;
	}

	.contents {
		position: sticky;
		top: 96px;
		display: grid;
		gap: 10px;
		font-size: 0.86rem;
	}

	.contents strong {
		font-size: 0.72rem;
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}

	.contents ol {
		margin: 0;
		padding-left: 20px;
		display: grid;
		gap: 6px;
		color: var(--text-dim);
	}

	.contents a {
		color: var(--text-dim);
	}

	.contents a:hover {
		color: var(--text);
	}

	/* Sections count themselves, so the contents list and the headings agree. */
	.body {
		max-width: 720px;
		line-height: 1.65;
		counter-reset: section;
	}

	.body :global(h2) {
		counter-increment: section;
		margin: 32px 0 10px;
		padding-top: 24px;
		border-top: 1px solid var(--line);
		font-size: 1.15rem;
		scroll-margin-top: 96px;
	}

	.body :global(h2:first-child) {
		margin-top: 0;
		padding-top: 0;
		border-top: 0;
	}

	.body :global(h2)::before {
		content: counter(section) '. ';
		color: var(--accent);
	}

	.body :global(p),
	.body :global(ul) {
		margin: 0 0 12px;
		color: var(--text-dim);
	}

	.body :global(strong) {
		color: var(--text);
	}

	.body :global(li) {
		margin-bottom: 6px;
	}

	.body :global(a) {
		text-decoration: underline;
	}

	.ask {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 16px;
		padding: 20px 24px;
	}

	.ask > div {
		flex: 1 1 240px;
	}

	.ask p {
		margin: 2px 0 0;
	}

	.ask-icon {
		display: grid;
		place-items: center;
		width: 44px;
		height: 44px;
		border-radius: 14px;
		background: var(--accent-soft);
		color: var(--accent);
	}

	@media (max-width: 860px) {
		.layout {
			grid-template-columns: minmax(0, 1fr);
		}

		.contents {
			display: none;
		}
	}
</style>
