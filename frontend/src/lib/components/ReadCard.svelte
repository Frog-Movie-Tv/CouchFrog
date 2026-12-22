<!--
	One volume or issue of what is read part by part: its cover as a book, all
	of them one size, whether it is read on the cover's foot, and its number.
	Pressing it reads up to its end; without `onpress` it only stands there.
-->
<script lang="ts">
	import BookCover from './BookCover.svelte';
	import Icon from './Icon.svelte';

	interface Props {
		src: string | null;
		srcset?: string;
		/** What it is called under its cover: "Volume 3", "#12". */
		name: string;
		/** What a cover with no picture says, beside `name`. */
		title: string;
		/** A line under the name: its year, its month. */
		sub?: string | number | null;
		read?: boolean;
		/** The first one not read yet. */
		next?: boolean;
		/** What a press does, for a pointer that rests on it. */
		hint?: string;
		/** Finds this card in its row. */
		place: string | number;
		/** As thin as an issue is, not a volume. */
		thin?: boolean;
		onpress?: () => void;
	}

	let {
		src,
		srcset,
		name,
		title,
		sub = null,
		read = false,
		next = false,
		hint,
		place,
		thin = false,
		onpress
	}: Props = $props();
</script>

{#snippet drawn()}
	<span class="stand">
		<BookCover
			card
			{src}
			{srcset}
			sizes="260px"
			name={title}
			author={name}
			pages={thin ? 32 : null}
		/>
		{#if onpress}
			<span class="over" aria-hidden="true">
				{#if next}<span class="next-tag">Next</span>{/if}
				<span class="tick"><Icon name="check" size={16} /></span>
			</span>
		{/if}
	</span>
	<span class="name">{name}</span>
	{#if sub}<span class="sub">{sub}</span>{/if}
{/snippet}

{#if onpress}
	<button
		class="read-card can"
		class:read
		data-place={place}
		aria-pressed={read}
		aria-label="{name} read"
		title={hint}
		onclick={onpress}
	>
		{@render drawn()}
	</button>
{:else}
	<div class="read-card" data-place={place}>{@render drawn()}</div>
{/if}

<style>
	.read-card {
		display: flex;
		flex-direction: column;
		width: 100%;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
	}
	.can {
		cursor: pointer;
	}
	.can:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 4px;
		border-radius: 4px;
	}
	.stand {
		position: relative;
		display: block;
		margin-bottom: 14px;
	}
	.read .stand :global(.front img) {
		opacity: 0.45;
	}
	.name {
		font-size: 0.82rem;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}
	.sub {
		color: var(--text-faint);
		font-size: 0.75rem;
	}
	/* On the cover's foot: whether it is read, and which is next. */
	.over {
		position: absolute;
		inset: auto 0 0;
		display: flex;
		align-items: flex-end;
		justify-content: space-between;
		padding: 7px;
		pointer-events: none;
	}
	.next-tag {
		margin-bottom: 4px;
		padding: 3px 7px;
		border-radius: var(--radius-btn, 8px);
		background: var(--bg-float);
		box-shadow: 0 0 0 1px var(--border);
		color: var(--text);
		font-size: 0.72rem;
		font-weight: 700;
		letter-spacing: 0.02em;
		text-transform: uppercase;
	}
	.tick {
		display: grid;
		place-items: center;
		width: 30px;
		height: 30px;
		margin-left: auto;
		border-radius: var(--radius-btn, 8px);
		background: var(--bg-float);
		box-shadow: 0 0 0 1px var(--border);
		color: var(--text-dim);
	}
	.can:hover .tick {
		color: var(--text);
	}
	.read .tick {
		background: var(--accent);
		box-shadow: none;
		color: var(--accent-ink, #fff);
	}
</style>
