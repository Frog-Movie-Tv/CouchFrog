<script lang="ts">
	import type { Snippet } from 'svelte';
	import { cameFromInside } from '#lib/came.svelte';
	import Icon from './Icon.svelte';

	interface Props {
		/** The page's name, beside the back button. */
		title?: string;
		/** Where Back leads when this page was opened from outside the app. */
		back?: string;
		/** Icon buttons at the right end (share, more). */
		children?: Snippet;
	}

	let { title = '', back = '/', children }: Props = $props();

	/* Back is the browser's own step back whenever the page before this one
	   was the app's, so a list comes back scrolled where it was left. A page
	   opened from a link elsewhere has nothing behind it: the link's own
	   address stands. */
	function goBack(e: MouseEvent) {
		if (!cameFromInside()) return;
		e.preventDefault();
		history.back();
	}
</script>

<!-- A phone has no top bar: an inner page opens with the way back and its
     name. A computer shows the page's own heading, so this is not drawn there. -->
<div class="phone-head">
	<a class="btn icon back" href={back} aria-label="Back" onclick={goBack}>
		<Icon name="chevron-left" size={18} />
	</a>
	{#if title}<h1>{title}</h1>{/if}
	{#if children}<div class="end">{@render children()}</div>{/if}
</div>

<style>
	.phone-head {
		display: none;
	}

	@media (max-width: 760px) {
		.phone-head {
			display: flex;
			align-items: center;
			gap: 12px;
			min-height: var(--tap);
			/* The page starts 16px under the top; the button stands at 10. */
			margin: -6px 0 16px -2px;
		}

		h1 {
			flex: 1;
			min-width: 0;
			overflow: hidden;
			font-size: 1.125rem;
			line-height: 1.25;
			text-overflow: ellipsis;
			white-space: nowrap;
		}

		/* A plain page's Back: the buttons' ring at a finger's size, not the
		   dark glass of a button over a picture. Named with its row, since
		   app.css's .btn.icon weighs the same and can load after this. */
		.phone-head .back {
			width: var(--tap);
			min-height: var(--tap);
		}

		.end {
			display: flex;
			gap: 10px;
			margin-left: auto;
		}
	}
</style>
