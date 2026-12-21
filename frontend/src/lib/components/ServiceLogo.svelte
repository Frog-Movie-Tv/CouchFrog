<script lang="ts">
	/*
	 * The mark of a service an import reads, drawn here as a small square in
	 * the service's own colours, so nothing is fetched from another site.
	 * Each is the service's logo simplified to read at 40 px.
	 */
	import Icon from './Icon.svelte';

	interface Props {
		id: string;
		size?: number;
	}

	let { id, size = 40 }: Props = $props();

	const DRAWN = [
		'netflix',
		'letterboxd',
		'imdb',
		'trakt',
		'mal',
		'tvtime',
		'goodreads',
		'storygraph',
		'anilist'
	];
</script>

{#if DRAWN.includes(id)}<svg
		class="logo"
		width={size}
		height={size}
		viewBox="0 0 40 40"
		aria-hidden="true"
		data-service={id}
	>
		{#if id === 'netflix'}
			<rect width="40" height="40" rx="9" fill="#000" />
			<path
				d="M13 8h5l4 13V8h5v24c-1.7-.2-3.4-.3-5-.3L18 19v13.3c-1.7.2-3.4.4-5 .7z"
				fill="#e50914"
			/>
			<path d="M18 8l9 24c-1.6-.2-3.3-.3-5-.3L13 8z" fill="#b1060f" opacity=".55" />
		{:else if id === 'letterboxd'}
			<rect width="40" height="40" rx="9" fill="#202830" />
			<circle cx="11.5" cy="20" r="6.5" fill="#ff8000" />
			<circle cx="28.5" cy="20" r="6.5" fill="#40bcf4" />
			<circle cx="20" cy="20" r="6.5" fill="#00e054" />
			<path d="M15.75 15.08a6.5 6.5 0 0 1 0 9.84 6.5 6.5 0 0 1 0-9.84z" fill="#fff" opacity=".9" />
			<path d="M24.25 15.08a6.5 6.5 0 0 1 0 9.84 6.5 6.5 0 0 1 0-9.84z" fill="#fff" opacity=".9" />
		{:else if id === 'imdb'}
			<rect width="40" height="40" rx="9" fill="#f5c518" />
			<text x="20" y="24.5" text-anchor="middle" class="word" font-size="12.5" fill="#000"
				>IMDb</text
			>
		{:else if id === 'trakt'}
			<rect width="40" height="40" rx="9" fill="#ed1c24" />
			<circle cx="20" cy="20" r="11" fill="none" stroke="#fff" stroke-width="2.4" />
			<path
				d="M13.6 18.6l5 5 10-10"
				fill="none"
				stroke="#fff"
				stroke-width="2.8"
				stroke-linecap="round"
				stroke-linejoin="round"
			/>
		{:else if id === 'mal'}
			<rect width="40" height="40" rx="9" fill="#2e51a2" />
			<text x="20" y="24.5" text-anchor="middle" class="word" font-size="12.5" fill="#fff">MAL</text
			>
		{:else if id === 'tvtime'}
			<rect width="40" height="40" rx="9" fill="#ffd400" />
			<text x="20" y="19" text-anchor="middle" class="word" font-size="10" fill="#000">tv</text>
			<text x="20" y="29" text-anchor="middle" class="word" font-size="10" fill="#000">time</text>
		{:else if id === 'goodreads'}
			<rect width="40" height="40" rx="9" fill="#f4f1ea" />
			<text x="20" y="27" text-anchor="middle" class="serif" font-size="24" fill="#372213">g</text>
		{:else if id === 'storygraph'}
			<rect width="40" height="40" rx="9" fill="#14919b" />
			<rect x="10" y="20" width="4.4" height="10" rx="1.4" fill="#fff" />
			<rect x="17.8" y="13" width="4.4" height="17" rx="1.4" fill="#fff" />
			<rect x="25.6" y="16.5" width="4.4" height="13.5" rx="1.4" fill="#fff" />
		{:else if id === 'anilist'}
			<rect width="40" height="40" rx="9" fill="#0b1622" />
			<path d="M24 9h-4.6L11 31h4.8l2-5.4h8.1l2.1 5.4h4.8zm-5 12.4 2.8-7.4 2.8 7.4z" fill="#fff" />
			<path d="M23.6 9h4.4v15.4h1.7l1.8 4.6h-7.9z" fill="#02a9ff" />
		{/if}
	</svg>
{:else}
	<span class="own" style:width="{size}px" style:height="{size}px" aria-hidden="true"
		><Icon name="database" size={Math.round(size * 0.5)} /></span
	>
{/if}

<style>
	.logo {
		flex: none;
		display: block;
		border-radius: 9px;
		box-shadow: 0 0 0 1px rgb(0 0 0 / 0.08);
	}

	.word {
		font-family: var(--font, system-ui), system-ui, sans-serif;
		font-weight: 800;
		letter-spacing: -0.02em;
	}

	.serif {
		font-family: Georgia, 'Times New Roman', serif;
		font-weight: 700;
	}

	.own {
		flex: none;
		display: grid;
		place-items: center;
		border-radius: 9px;
		background: var(--accent-soft);
		color: var(--accent);
	}
</style>
