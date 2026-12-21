<script lang="ts">
	import { untrack } from 'svelte';
	import { api } from '#lib/api';
	import type { VolumeSets } from '#lib/types';
	import Poster from '#lib/components/Poster.svelte';
	import Rail from '#lib/components/Rail.svelte';

	/*
	 * A manga's collected volumes, one row per edition: the plain volumes,
	 * then a deluxe or omnibus run. AniList keeps a manga as one title, so
	 * its books come from Hardcover, asked apart from the page: the page
	 * never waits for them, and nothing shows when there are none.
	 */
	let { titleId }: { titleId: number } = $props();

	/** When to ask again while the server is still looking. */
	const AGAIN = [2000, 4000, 8000];

	let found = $state<VolumeSets['sets']>([]);

	$effect(() => {
		const id = titleId;
		let gone = false;
		let timer: ReturnType<typeof setTimeout> | undefined;
		untrack(() => (found = []));
		const ask = (tries: number) => {
			api
				.volumes(id)
				.then((res) => {
					if (gone) return;
					found = res.sets.filter((set) => set.books.length > 0);
					if (res.pending && tries < AGAIN.length) {
						timer = setTimeout(() => ask(tries + 1), AGAIN[tries]);
					}
				})
				.catch(() => {
					// An extra: the page is whole without it.
				});
		};
		ask(0);
		return () => {
			gone = true;
			clearTimeout(timer);
		};
	});

	/** "Volume 3", or "Volumes 1-3" kept as the book's own name says it. */
	const place = (position: number | null) =>
		position === null
			? undefined
			: `Volume ${Number.isInteger(position) ? position : position.toFixed(1)}`;
</script>

{#each found as set (set.name)}
	<section class="volumes">
		<Rail title={set.name}>
			{#each set.books as book (book.hardcover_id)}
				<Poster
					kind="book"
					ref={{ hardcover_id: book.hardcover_id }}
					name={book.name}
					posterPath={book.cover}
					year={book.year}
					note={place(book.position)}
				/>
			{/each}
		</Rail>
	</section>
{/each}

<style>
	.volumes {
		margin-bottom: var(--section-gap);
	}
</style>
