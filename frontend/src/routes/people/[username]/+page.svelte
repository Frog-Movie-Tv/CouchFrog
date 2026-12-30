<script lang="ts">
	import { img } from '#lib/api';
	import Badges from '#lib/components/Badges.svelte';
	import Score from '#lib/components/Score.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import Poster from '#lib/components/Poster.svelte';
	import ProfileShell from '#lib/components/ProfileShell.svelte';
	import Rail from '#lib/components/Rail.svelte';
	import { episodeCode, longRuntime, plural } from '#lib/format';
	import { titleHref } from '#lib/titles';
	import { isReading, type Profile, type ProfileCard, StepWord, stepWord } from '#lib/types';

	function tiles(p: Profile) {
		if (!p.stats) return [];
		return [
			{ label: 'Time watched', value: longRuntime(p.stats.minutes) },
			{ label: 'Films', value: String(p.stats.films) },
			{
				label: 'Episodes',
				value: String(p.stats.episodes),
				sub: plural(p.stats.shows, 'show')
			},
			...(p.stats.chapters
				? [{ label: 'Chapters', value: p.stats.chapters.toLocaleString() }]
				: []),
			...(p.stats.pages ? [{ label: 'Pages', value: p.stats.pages.toLocaleString() }] : []),
			{
				label: 'Library',
				value: String(p.stats.library),
				sub: `${p.stats.completed} finished`
			},
			{
				label: 'Average rating',
				value: '',
				rating: p.stats.mean_rating,
				sub: plural(p.stats.favourites, 'favourite')
			},
			{
				label: 'Streak',
				value: plural(p.stats.streak, 'day'),
				sub: `best ${plural(p.stats.longest_streak, 'day')}`
			}
		];
	}
</script>

{#snippet rail(title: string, cards: ProfileCard[])}
	{#if cards.length}
		<Rail {title}>
			{#each cards as card (card.id)}
				<Poster
					kind={card.kind}
					ref={card}
					name={card.name}
					posterPath={card.poster_path}
					rating={card.rating}
				/>
			{/each}
		</Rail>
	{/if}
{/snippet}

{#snippet underWay(heading: string, list: ProfileCard[])}
	{#if list.length}
		<!-- Where they are in each title, the way AniList lists what someone
		     is watching or reading: what comes next and how far through. -->
		<section class="block">
			<div class="section-head"><h2>{heading}</h2></div>
			<ul class="watching">
				{#each list as card (card.id)}
					{@const src = img(card.poster_path, 'w185')}
					{@const done = card.progress?.total
						? Math.min(100, (card.progress.watched / card.progress.total) * 100)
						: 0}
					<li>
						<a href={titleHref(card) ?? `/t/${card.id}`} class="now card">
							<span class="cover"
								>{#if src}<img {src} alt="" loading="lazy" />{/if}</span
							>
							<span class="now-body">
								<strong>{card.name}</strong>
								{#if card.next}
									<span class="ep">
										On {episodeCode(card.next.season, card.next.episode)}
										{#if card.next.name}<span class="faint">· {card.next.name}</span>{/if}
									</span>
								{:else if card.kind === 'movie'}
									<span class="ep faint">Film</span>
								{:else if isReading(card.kind) && card.progress}
									<span class="ep"
										>{StepWord(card.kind, card.progress.by_page)}
										{card.progress.watched + (card.progress.by_page ? 0 : 1)}</span
									>
								{/if}
								{#if card.progress && card.progress.total > 0}
									<span class="bar"><i style:width="{done}%"></i></span>
									<span class="faint count">
										{card.progress.watched} of {card.progress.total}
										{isReading(card.kind)
											? `${stepWord(card.kind, card.progress.by_page)}s`
											: 'episodes'}
									</span>
								{/if}
							</span>
						</a>
					</li>
				{/each}
			</ul>
		</section>
	{/if}
{/snippet}

<ProfileShell tab="overview">
	{#snippet children(profile: Profile)}
		{@const base = `/people/${encodeURIComponent(profile.username)}`}
		{@const most = Math.max(1, ...profile.genres.map((g) => g.titles))}
		<div class="room">
			<div class="overview">
				<div class="main">
					{#if profile.pinned.length}
						<section class="block">
							<div class="section-head"><h2>Pinned</h2></div>
							<div class="pins">
								{#each profile.pinned as card (card.id)}
									<Poster
										kind={card.kind}
										ref={card}
										name={card.name}
										posterPath={card.poster_path}
										rating={card.rating}
									/>
								{/each}
							</div>
						</section>
					{/if}

					{#if profile.recent.length}
						<section class="block">
							<div class="section-head">
								<h2>Lately</h2>
								{#if !profile.hidden?.includes('library')}
									<a class="see" href="{base}/library">Library</a>
								{/if}
							</div>
							<div class="pins">
								{#each profile.recent.slice(0, 10) as card (card.id)}
									<Poster
										kind={card.kind}
										ref={card}
										name={card.name}
										posterPath={card.poster_path}
										rating={card.rating}
									/>
								{/each}
							</div>
						</section>
					{/if}

					{@render underWay('Watching now', profile.watching)}
					{@render underWay('Reading now', profile.reading ?? [])}

					{#if !profile.pinned.length && !profile.watching.length && !profile.reading?.length && !profile.favourites.length && !profile.recent.length}
						{#if profile.hidden?.includes('library')}
							<Empty
								art="rest"
								title="Private library"
								hint="Only {profile.display_name || profile.username} sees what is in it."
							/>
						{:else}
							<Empty art="rest" title="Nothing here yet" />
						{/if}
					{/if}

					{@render rail('Favourites', profile.favourites)}
				</div>

				<aside class="side">
					<div class="tiles" hidden={!profile.stats}>
						{#each tiles(profile) as t, i (t.label)}
							<div class="tile card" style="--i: {i}">
								<strong
									>{#if 'rating' in t}<Score
											value={t.rating}
											empty="-"
										/>{:else}{t.value}{/if}</strong
								>
								<span class="what">{t.label}</span>
								{#if t.sub}<span class="faint">{t.sub}</span>{/if}
							</div>
						{/each}
					</div>

					{#if profile.genres.length}
						<section class="card panel">
							<h2>Favourite genres</h2>
							<ul class="genres">
								{#each profile.genres as g (g.name)}
									<li>
										<span class="genre">{g.name}</span>
										<span class="track"><i style:width="{(g.titles / most) * 100}%"></i></span>
										<strong>{g.titles}</strong>
									</li>
								{/each}
							</ul>
						</section>
					{/if}

					{#if profile.badges?.length}
						<section class="card panel">
							<div class="panel-head">
								<h2>Badges</h2>
								<a class="see" href="{base}/badges">All badges</a>
							</div>
							<Badges badges={profile.badges} size={48} most={5} tally={false} />
						</section>
					{/if}
				</aside>
			</div>
		</div>
	{/snippet}
</ProfileShell>

<style>
	/* What they watch on the left, their figures in a column beside it, when
	   the page has the room: measured on the page's own width, since a tall
	   banner takes a column of its own beside it. */
	.room {
		container-type: inline-size;
	}

	.overview {
		display: grid;
		gap: 28px 40px;
	}

	.main,
	.side {
		min-width: 0;
	}

	@container (min-width: 960px) {
		.overview {
			grid-template-columns: minmax(0, 840fr) minmax(0, 400fr);
			align-items: start;
		}
	}

	/* Without the column, the panels stand side by side under the rest. */
	@container (min-width: 640px) and (max-width: 959.98px) {
		.side {
			display: grid;
			grid-template-columns: repeat(2, minmax(0, 1fr));
			gap: 0 16px;
			align-items: start;
		}

		.side .tiles {
			grid-column: 1 / -1;
		}
	}

	/* As many figures across as fit whole: a word never breaks letter by
	   letter in a narrow one. */
	.tiles {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(112px, 1fr));
		gap: 12px;
		margin-bottom: 16px;
		overflow-wrap: normal;
	}

	.panel {
		margin-bottom: 16px;
		padding: 16px;
	}

	.panel h2 {
		margin-bottom: 12px;
		font-size: 1rem;
		font-weight: 700;
	}

	.panel-head {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 12px;
	}

	.see {
		font-size: 0.8125rem;
		font-weight: 600;
		color: var(--accent-tint);
		text-decoration: none;
	}

	.see:hover {
		text-decoration: underline;
		text-underline-offset: 3px;
	}

	/* In the profile's own colour, the figures carry a touch of it. */
	:global(.coloured) .tile {
		background: color-mix(in srgb, var(--accent) 8%, var(--bg-elev));
		border-color: color-mix(in srgb, var(--accent) 22%, var(--line));
	}

	.tile {
		padding: 14px 16px;
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
		animation: tile-in 420ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
		animation-delay: calc(var(--i) * 45ms);
	}

	@keyframes tile-in {
		from {
			opacity: 0;
			transform: translateY(8px) scale(0.98);
		}
	}

	.tile strong {
		font-size: 1.375rem;
		font-weight: 700;
		white-space: nowrap;
	}

	.tile .what {
		font-size: 0.8125rem;
		color: var(--text-dim);
	}

	.tile .faint {
		font-size: 0.75rem;
	}

	/* A genre, a bar of how much of it, and the count. */
	.genres {
		list-style: none;
		display: grid;
		gap: 10px;
		margin: 0;
		padding: 0;
	}

	.genres li {
		display: grid;
		grid-template-columns: 110px minmax(0, 1fr) 28px;
		align-items: center;
		gap: 10px;
		font-size: 0.8125rem;
	}

	.genre {
		color: var(--text-dim);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.track i {
		display: block;
		height: 6px;
		min-width: 6px;
		border-radius: var(--radius-pill);
		background: var(--fill, var(--accent));
	}

	.block {
		margin-bottom: 32px;
	}

	/* Fixed widths, as on every rail: one pin never stretches across. */
	.pins {
		display: grid;
		grid-template-columns: repeat(auto-fill, 150px);
		gap: 14px;
	}

	.watching {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 320px), 1fr));
		gap: 12px;
	}

	.now {
		display: flex;
		gap: 14px;
		padding: 10px;
		align-items: center;
		color: inherit;
		text-decoration: none;
		transition:
			transform var(--fast) var(--ease),
			border-color var(--fast) var(--ease);
	}

	.now:hover {
		transform: translateY(-2px);
		border-color: var(--line-strong);
	}

	.cover {
		flex: none;
		width: 56px;
		aspect-ratio: 2 / 3;
		border-radius: var(--radius-sm);
		overflow: hidden;
		background: var(--bg-elev-2);
	}

	.cover img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.now-body {
		display: grid;
		gap: 4px;
		min-width: 0;
		flex: 1;
	}

	.now-body strong {
		font-size: 0.95rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.ep {
		font-size: 0.84rem;
		font-weight: 600;
		color: var(--accent);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.ep .faint {
		font-weight: 400;
	}

	.bar {
		display: block;
		height: 4px;
		border-radius: 999px;
		background: var(--line-strong);
		overflow: hidden;
	}

	.bar i {
		display: block;
		height: 100%;
		background: var(--accent);
		transition: width var(--slow) var(--ease);
	}

	.count {
		font-size: 0.76rem;
	}

	@media (max-width: 600px) {
		.tile {
			padding: 12px;
		}

		.tile strong {
			font-size: 1.25rem;
		}

		/* Three covers to a row, the screen's width shared between them. */
		.pins {
			grid-template-columns: repeat(3, minmax(0, 1fr));
			gap: 12px 10px;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.tile {
			animation: none;
		}
	}
</style>
