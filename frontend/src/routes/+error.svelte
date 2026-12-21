<script lang="ts">
	import { pageTitle } from '#lib/brand';
	import { page } from '$app/state';
	import Mascot from '#lib/components/Mascot.svelte';

	const missing = $derived(page.status === 404);
</script>

<svelte:head>
	<title>{pageTitle(missing ? 'Not found' : 'Something went wrong')}</title>
</svelte:head>

<div class="page lost">
	<section class="message">
		<span class="pip-box"><Mascot pose={missing ? 'lost' : 'dizzy'} size={132} /></span>
		{#if missing}
			<h1>Nothing here</h1>
			<p>This address leads nowhere. It may have moved.</p>
			<div class="actions">
				<a class="btn primary" href="/">Go home</a>
				<a class="btn" href="/search">Search</a>
			</div>
		{:else}
			<h1>Something went wrong</h1>
			<p>Reload the page to try again.</p>
			<div class="actions">
				<button class="btn primary" onclick={() => location.reload()}>Reload</button>
				<a class="btn" href="/">Go home</a>
			</div>
		{/if}
	</section>
</div>

<style>
	/* The message stands in the middle of the screen, over the footer: the
	   page is as tall as what the footer leaves (84px on a computer). */
	.lost {
		display: grid;
		place-items: center;
		min-height: calc(100dvh - 84px);
		padding-bottom: 0;
	}

	.message {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 14px;
		/* The bar takes the page's top, so the middle of what is left is
		   lower than the screen's: lifted back to it. */
		margin-top: calc((var(--header-h) + 32px) * -1);
		text-align: center;
	}

	/* Pip sits on a pad wider than the frog: drawn a size up and let over
	   the edge of its 110px place, so the frog is the size the frame has. */
	.pip-box {
		display: block;
		margin: -11px 0;
		line-height: 0;
	}

	h1 {
		font-size: 2.5rem;
		line-height: 48px;
	}

	p {
		max-width: 460px;
		margin: 0;
		color: var(--text-dim);
		font-size: 1rem;
		line-height: 19px;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 10px;
	}

	.actions .btn {
		min-height: 46px;
	}

	/* A phone: the page is as tall as the screen over the tab bar's room,
	   so the footer starts under the fold, and the message stands a little
	   over the middle, where the frame has it. */
	@media (max-width: 760px) {
		.lost {
			min-height: calc(100dvh - 100px - env(safe-area-inset-bottom));
			padding-bottom: 80px;
		}

		.message {
			margin-top: 0;
		}

		.pip-box {
			margin: -8px 0;
		}

		.pip-box :global(.pip) {
			width: 100px;
			height: 100px;
		}

		h1 {
			font-size: 1.75rem;
			line-height: 34px;
		}

		p {
			font-size: 0.875rem;
			line-height: 17px;
		}
	}
</style>
