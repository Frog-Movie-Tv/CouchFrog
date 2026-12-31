<script lang="ts">
	import { titleRel } from '#lib/titles';
	import type { Accolade } from '#lib/types';

	/**
	 * What a film, a show or a person won and was nominated for: one group
	 * per award body, wins first. On a title each line names who it went to,
	 * on a person the work it was for.
	 */
	let { list }: { list: Accolade[] } = $props();

	/** A show can hold a hundred lines: the first few, then the rest when asked. */
	const SHOWN = 9;
	let all = $state(false);

	const count = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`;
	const tally = $derived.by(() => {
		const wins = list.filter((a) => a.won).length;
		return [
			wins ? count(wins, 'win') : null,
			list.length > wins ? count(list.length - wins, 'nomination') : null
		]
			.filter(Boolean)
			.join(' · ');
	});

	/** The server sends a body's lines together, so a new body is a new group. */
	const groups = $derived.by(() => {
		const out: { body: string; lines: Accolade[] }[] = [];
		for (const a of all ? list : list.slice(0, SHOWN)) {
			const last = out.at(-1);
			if (last?.body === a.body) last.lines.push(a);
			else out.push({ body: a.body, lines: [a] });
		}
		return out;
	});

	function hrefOf(w: Accolade['with'][number]): string | null {
		if (!w.kind || !w.id) return null;
		return w.kind === 'person' ? `/person/${w.id}` : `/title/${w.kind}/${w.id}`;
	}
</script>

<div class="section-head">
	<h2 id="awards-title">Awards</h2>
	<span class="tally">{tally}</span>
</div>
<div class="bodies">
	<!-- Keyed by place: a provider's names are never trusted to be unique. -->
	{#each groups as group, g (g)}
		<div class="group">
			<h3 class="eyebrow">{group.body}</h3>
			<ul>
				{#each group.lines as a, l (l)}
					<li>
						<span class="what">
							<strong>{a.category || a.body}</strong>
							{#if a.with.length}
								<span class="with">
									{#each a.with as w, i (i)}{@const href = hrefOf(w)}{i ? ', ' : ''}{#if href}<a
												{href}
												rel={titleRel(href)}>{w.name}</a
											>{:else}{w.name}{/if}{/each}
								</span>
							{/if}
						</span>
						<span class="how" class:won={a.won}>
							{a.won ? 'Won' : 'Nominated'}{a.year ? ` · ${a.year}` : ''}
						</span>
					</li>
				{/each}
			</ul>
		</div>
	{/each}
</div>
{#if list.length > SHOWN}
	<button class="chip show-all" onclick={() => (all = !all)}>
		{all ? 'Show fewer' : `Show all ${list.length}`}
	</button>
{/if}

<style>
	.tally {
		font-size: 0.875rem;
		color: var(--text-dim);
		/* Frog's own words: never broken letter by letter in a narrow column. */
		overflow-wrap: normal;
		white-space: nowrap;
	}

	.bodies {
		display: grid;
		gap: 28px;
		min-width: 0;
		text-align: left;
	}

	.eyebrow {
		display: block;
		margin-bottom: 10px;
	}

	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		/* Two across where there is room, one in a person's side column. */
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 300px), 1fr));
		gap: 12px 32px;
	}

	li {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 14px;
		min-width: 0;
		font-size: 0.9rem;
	}

	.what {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}

	.with {
		font-size: 0.8rem;
		color: var(--text-dim);
	}

	.with a {
		color: inherit;
		text-decoration: none;
	}

	.with a:hover {
		color: var(--accent);
	}

	.how {
		flex: none;
		font-size: 0.8rem;
		color: var(--text-dim);
		white-space: nowrap;
	}

	.how.won {
		font-weight: 650;
		color: var(--text);
	}

	.show-all {
		margin-top: 16px;
	}
</style>
