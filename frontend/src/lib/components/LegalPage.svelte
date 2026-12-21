<script lang="ts">
	/**
	 * Privacy and Terms: one page with a switch between the two, its
	 * sections with a contents list beside them on a wide screen (a row that
	 * opens on a phone), the few things to know in short, and a way to ask.
	 * Sections are the page's own `<h2>`s, named and listed here as it draws.
	 */
	import type { Snippet } from 'svelte';
	import { pageTitle } from '#lib/brand';
	import Icon from '#lib/components/Icon.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import { session } from '#lib/session.svelte';

	interface Props {
		title: string;
		updated: string;
		/** The few things to know, beside the detail. */
		summary: string[];
		/** What the contact card asks about: "your privacy", "these terms". */
		about: string;
		children: Snippet;
	}

	let { title, updated, summary, about, children }: Props = $props();

	const PAGES = [
		{ href: '/privacy', label: 'Privacy' },
		{ href: '/terms', label: 'Terms' }
	];

	const contact = $derived(session.status?.links?.contact ?? null);

	let body: HTMLElement | undefined = $state();
	let sections = $state<{ id: string; label: string }[]>([]);
	/** The section being read: the last one whose heading has passed the top. */
	let reading = $state('');
	/** A phone's contents row, open. */
	let listed = $state(false);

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
		mark();
	});

	function mark() {
		if (!body) return;
		// A heading counts once it is in the screen's upper third.
		const line = window.innerHeight / 3;
		let at = '';
		for (const h of body.querySelectorAll('h2')) {
			if (at && h.getBoundingClientRect().top > line) break;
			at = h.id;
		}
		reading = at;
	}
</script>

<svelte:head>
	<title>{pageTitle(title)}</title>
</svelte:head>

<svelte:window onscroll={mark} onresize={mark} />

<div class="page legal">
	<PhoneHead {title} back="/" />

	<header class="page-head">
		<div class="names">
			<h1>{title}</h1>
			<nav class="segmented" aria-label="Privacy and Terms">
				{#each PAGES as p (p.href)}
					<a
						href={p.href}
						class:on={p.label === title}
						aria-current={p.label === title ? 'page' : undefined}>{p.label}</a
					>
				{/each}
			</nav>
		</div>
		<p class="updated">Last updated {updated}</p>
	</header>

	<div class="layout">
		{#if sections.length}
			<nav class="contents" aria-label="On this page">
				<!-- A phone folds the list into one row; a computer shows it whole. -->
				<button class="fold" aria-expanded={listed} onclick={() => (listed = !listed)}>
					<strong>On this page</strong>
					<span>{sections.length} parts</span>
					<Icon name="chevron-right" size={16} />
				</button>
				<strong class="label">On this page</strong>
				<ol class:listed>
					{#each sections as s (s.id)}
						<li>
							<a
								href="#{s.id}"
								class:on={reading === s.id}
								aria-current={reading === s.id ? 'location' : undefined}
								onclick={() => (listed = false)}>{s.label}</a
							>
						</li>
					{/each}
				</ol>
			</nav>
		{/if}

		<div class="column">
			<article class="body" bind:this={body}>
				{@render children()}
			</article>

			<section class="panel summary" aria-labelledby="in-short">
				<strong id="in-short">In short</strong>
				<ul>
					{#each summary as line (line)}
						<li><Icon name="check" size={16} /> <span>{line}</span></li>
					{/each}
				</ul>
			</section>

			<section class="panel ask">
				<div>
					<strong>Questions about {about}?</strong>
					{#if contact}
						<p>Write to us and a person reads it.</p>
					{:else}
						<p>Ask the people who run this site.</p>
					{/if}
				</div>
				{#if contact}
					<a class="btn primary" href="mailto:{contact}">{contact}</a>
				{/if}
			</section>
		</div>
	</div>
</div>

<style>
	.page-head {
		align-items: center;
		margin-bottom: 36px;
	}

	.names {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 12px 18px;
	}

	.updated {
		margin: 0;
		color: var(--text-faint);
		font-size: 0.8125rem;
	}

	/* The frame's columns: the contents 240 wide, the words 760. */
	.layout {
		display: grid;
		grid-template-columns: 240px minmax(0, 760px);
		gap: 60px;
		align-items: start;
	}

	.contents {
		position: sticky;
		top: calc(var(--header-h) + 16px);
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.fold {
		display: none;
	}

	.label {
		color: var(--text-faint);
		font-size: 0.6875rem;
		font-weight: 600;
		line-height: 13px;
		letter-spacing: 0.07em;
		text-transform: uppercase;
	}

	.contents ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.contents a {
		display: flex;
		align-items: center;
		min-height: 33px;
		padding: 4px 12px;
		border-radius: 10px;
		color: var(--text-dim);
		font-size: 0.875rem;
		font-weight: 500;
		line-height: 17px;
	}

	.contents a:hover {
		color: var(--text);
	}

	.contents a.on {
		background: color-mix(in srgb, var(--text) 10%, transparent);
		color: var(--text);
		font-weight: 600;
	}

	.column {
		display: flex;
		flex-direction: column;
		gap: 28px;
	}

	.body {
		display: flex;
		flex-direction: column;
		gap: 14px;
		color: var(--text-dim);
		font-size: 0.875rem;
		line-height: 1.6;
	}

	.body :global(h2) {
		color: var(--text);
		scroll-margin-top: calc(var(--header-h) + 16px);
	}

	.body :global(p),
	.body :global(ul) {
		margin: 0;
	}

	.body :global(ul) {
		display: flex;
		flex-direction: column;
		gap: 6px;
		padding-left: 20px;
	}

	.body :global(strong) {
		color: var(--text);
		font-weight: 600;
	}

	.body :global(a) {
		text-decoration: underline;
	}

	.panel {
		padding: 16px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
		font-size: 0.875rem;
	}

	.panel strong {
		font-size: 1rem;
		font-weight: 700;
		line-height: 19px;
	}

	.summary {
		display: flex;
		flex-direction: column;
		gap: 10px;
	}

	.summary ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 8px 24px;
		color: var(--text-dim);
	}

	.summary li {
		display: flex;
		gap: 10px;
		align-items: flex-start;
		line-height: 1.45;
	}

	.summary li :global(svg) {
		flex: none;
		margin-top: 2px;
		color: var(--accent-tint);
	}

	.ask {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 12px 16px;
	}

	.ask > div {
		flex: 1 1 240px;
	}

	.ask p {
		margin: 4px 0 0;
		color: var(--text-dim);
		font-size: 0.8125rem;
	}

	/* No room for two columns: the contents become the row a phone has. */
	@media (max-width: 1000px) {
		.layout {
			grid-template-columns: minmax(0, 1fr);
			gap: 12px;
		}

		.contents {
			position: static;
			gap: 0;
			border: 1px solid var(--line);
			border-radius: 18px;
			background: var(--bg-elev);
		}

		.label {
			display: none;
		}

		.fold {
			display: flex;
			align-items: center;
			gap: 12px;
			width: 100%;
			min-height: 41px;
			padding: 0 14px;
			border: 0;
			border-radius: 18px;
			background: none;
			color: var(--text);
			font: inherit;
			font-size: 0.875rem;
			text-align: left;
			cursor: pointer;
		}

		.fold strong {
			font-weight: 600;
		}

		.fold span {
			color: var(--text-faint);
			font-size: 0.8125rem;
		}

		.fold :global(.icon) {
			margin-left: auto;
			color: var(--text-dim);
			transition: rotate var(--fast) var(--ease);
		}

		.fold[aria-expanded='true'] :global(.icon) {
			rotate: 90deg;
		}

		.contents ol {
			display: none;
			padding: 0 6px 6px;
		}

		.contents ol.listed {
			display: flex;
		}

		/* Every part reads the same in the folded list: it closes on a choice. */
		.contents a.on {
			background: none;
			color: var(--text-dim);
			font-weight: 500;
		}

		.contents a {
			min-height: 40px;
		}
	}

	@media (max-width: 760px) {
		/* The phone's header names the page; the switch and the date stay. */
		.page-head {
			margin-bottom: 12px;
		}

		.page-head h1 {
			display: none;
		}

		.updated {
			font-size: 0.75rem;
		}

		.column {
			gap: 20px;
		}

		.body {
			gap: 12px;
		}

		.summary ul {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
