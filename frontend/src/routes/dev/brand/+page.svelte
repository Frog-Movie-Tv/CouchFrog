<script lang="ts">
	/*
	 * The wordmark in every candidate face, in every theme, at the size the
	 * bar draws it and at hero size, so one can be picked by eye. The pick is
	 * one line in brand.json ("wordmark"). Temporary: it goes once the face
	 * is chosen.
	 */
	import { onMount } from 'svelte';
	import { FONTS, NAME, TONE, WORDMARK, family, pageTitle } from '#lib/brand';
	import Logo from '#lib/components/Logo.svelte';
	import { THEMES } from '#lib/settings.svelte';

	// What a panel needs to look like its theme. Themes are tokens on the
	// page's root, so each panel is handed its theme's values directly.
	const TOKENS = [
		'--bg',
		'--room',
		'--bg-elev',
		'--bg-bar',
		'--line',
		'--shine',
		'--text',
		'--text-dim',
		'--text-faint',
		'--accent',
		'--brand-frog'
	];

	let looks = $state<Record<string, string>>({});
	let tone = $state<'one' | 'two'>(TONE);

	onMount(() => {
		const root = document.documentElement;
		const was = root.dataset.theme;
		const found: Record<string, string> = {};
		for (const t of THEMES) {
			root.dataset.theme = t.id;
			const css = getComputedStyle(root);
			found[t.id] = TOKENS.map((k) => `${k}: ${css.getPropertyValue(k).trim()}`).join('; ');
		}
		if (was) root.dataset.theme = was;
		else delete root.dataset.theme;
		looks = found;
	});
</script>

<svelte:head>
	<title>{pageTitle('Brand')}</title>
</svelte:head>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Brand</h1>
			<p class="sub">
				{NAME} in each face, in every theme. In use now: <strong>{WORDMARK.family}</strong>.
			</p>
		</div>
		<div class="segmented" role="group" aria-label="Colour">
			<button class:on={tone === 'two'} aria-pressed={tone === 'two'} onclick={() => (tone = 'two')}
				>Two colours</button
			>
			<button class:on={tone === 'one'} aria-pressed={tone === 'one'} onclick={() => (tone = 'one')}
				>One colour</button
			>
		</div>
	</div>

	<div class="faces">
		{#each FONTS as font (font.id)}
			<section class="face" class:current={font.id === WORDMARK.id}>
				<header>
					<h2 style:font-family={family(font)} style:font-weight={font.weight}>{font.family}</h2>
					<code>"wordmark": "{font.id}"</code>
				</header>

				{#each THEMES as t (t.id)}
					<div class="panel" style={looks[t.id]} data-tone={t.tone}>
						<span class="theme">{t.label}</span>
						<div class="bar">
							<Logo size={28} word {font} {tone} />
							<span class="links"><b>Home</b><span>Library</span><span>Calendar</span></span>
						</div>
						<div class="hero">
							<Logo size={56} word {font} {tone} />
							<p
								class="headline"
								style:font-family={family(font)}
								style:font-weight={font.weight}
								style:letter-spacing="{font.tracking}em"
							>
								Every film, show, anime, manga and book.
							</p>
							<p class="body">The body stays in the app's own type, as it is today.</p>
						</div>
					</div>
				{/each}
			</section>
		{/each}
	</div>
</div>

<style>
	.faces {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 340px), 1fr));
		gap: 20px;
		align-items: start;
	}

	.face {
		display: grid;
		gap: 12px;
		min-width: 0;
	}

	.face header {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 10px;
		flex-wrap: wrap;
	}

	.face h2 {
		font-size: 1.4rem;
	}

	.face.current h2::after {
		content: ' · in use';
		font-size: 0.8rem;
		color: var(--text-faint);
		font-family: var(--font);
		font-weight: 500;
	}

	code {
		font-size: 0.78rem;
		color: var(--text-faint);
	}

	.panel {
		position: relative;
		overflow: hidden;
		border-radius: var(--radius);
		border: 1px solid var(--line);
		background: var(--room);
		color: var(--text);
		padding: 14px;
		display: grid;
		gap: 18px;
	}

	.theme {
		position: absolute;
		top: 10px;
		right: 14px;
		font-size: 0.72rem;
		color: var(--text-faint);
	}

	.bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		padding: 8px 14px;
		margin-top: 18px;
		border-radius: var(--radius-pill);
		background: var(--bg-bar);
		border: 1px solid var(--line);
		box-shadow: inset 0 1px 0 var(--shine);
		min-width: 0;
	}

	.links {
		display: flex;
		gap: 12px;
		font-size: 0.82rem;
		color: var(--text-dim);
		white-space: nowrap;
		overflow-wrap: normal;
		min-width: 0;
		overflow: hidden;
	}

	/* A phone's bar has no room for links; the real one folds them too. */
	@media (max-width: 480px) {
		.links {
			display: none;
		}
	}

	.links b {
		color: var(--text);
		font-weight: 600;
	}

	.hero {
		display: grid;
		gap: 10px;
		padding: 18px 6px 8px;
		min-width: 0;
		overflow: hidden;
	}

	.headline {
		font-size: 1.7rem;
		line-height: 1.1;
	}

	.body {
		color: var(--text-dim);
		font-size: 0.9rem;
	}
</style>
