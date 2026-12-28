<script lang="ts">
	import { activityAmount, activityLine } from '#lib/activity';
	import { img } from '#lib/api';
	import { relativeDate } from '#lib/format';
	import { titleHref } from '#lib/titles';
	import { session } from '#lib/session.svelte';
	import Avatar from './Avatar.svelte';
	import type { ActivityItem } from '#lib/types';

	interface Props {
		item: ActivityItem;
		/** One line across on a plain panel, as Activity lists them: who and
		 *  what, then the cover. Its day stands over it, so it says none. */
		row?: boolean;
	}

	let { item, row = false }: Props = $props();

	const name = $derived(item.who.display_name || item.who.username);
	const poster = $derived(img(item.title.poster_path, 'w185'));
	/** The title's own picture behind the card; a book or manga with none
	 *  has its cover there, blurred. */
	const backdrop = $derived(img(item.title.backdrop_path ?? null, 'w300'));
	const amount = $derived(activityAmount(item));
	/** "watched 6 episodes of": the line up to the title, which a row sets apart. */
	const did = $derived.by(() => {
		const line = activityLine(item);
		return line.endsWith(item.title.name)
			? line.slice(0, line.length - item.title.name.length).trimEnd()
			: line;
	});

	/** "With Sam", "With you and Ana": who they watched it with that day. */
	const company = $derived.by(() => {
		const me = session.status?.username;
		const names = (item.with ?? []).map((p) =>
			p.username === me ? 'you' : p.display_name || p.username
		);
		// You first, as people say it.
		names.sort((a, b) => Number(b === 'you') - Number(a === 'you'));
		if (!names.length) return '';
		const last = names.pop()!;
		return `With ${names.length ? `${names.join(', ')} and ${last}` : last}`;
	});
</script>

{#if row}
	<a class="row" href={titleHref(item.title)}>
		<Avatar src={item.who.avatar} name={item.who.username} size={36} />
		<span class="words">
			<span class="did">{name} {did}</span>
			<strong class="title">{item.title.name}</strong>
			{#if company}<span class="with">{company}</span>{/if}
		</span>
		<span class="cover" aria-hidden="true">
			{#if poster}<img src={poster} alt="" loading="lazy" decoding="async" />{/if}
		</span>
	</a>
{:else}
	<a class="card" href={titleHref(item.title)}>
		<span class="room" aria-hidden="true">
			<!-- Its colour, not its picture: a logo or a face read through the
			     words, as the Activity page's rows never let it. -->
			{#if poster || backdrop}
				<img class="back blurred" src={poster ?? backdrop} alt="" loading="lazy" decoding="async" />
			{/if}
			<span class="shade"></span>
		</span>
		<span class="poster" aria-hidden="true">
			{#if poster}<img src={poster} alt="" loading="lazy" decoding="async" />{/if}
		</span>
		<span class="words">
			<span class="who">
				<Avatar src={item.who.avatar} name={item.who.username} size={24} />
				<strong>{name}</strong>
				{#if amount}<span
						class="amount"
						class:done={item.did === 'finished' || item.finished_season != null}>{amount}</span
					>{/if}
			</span>
			<span class="line">{activityLine(item)}</span>
			<span class="foot">
				<span>{relativeDate(item.at)}</span>
				{#if company}<span class="with">· {company}</span>{/if}
			</span>
		</span>
	</a>
{/if}

<style>
	/* Over the title's own picture, under a shade of the theme's page thick
	   enough that the theme's own words read on it. */
	.card {
		position: relative;
		isolation: isolate;
		display: flex;
		gap: 12px;
		min-width: 0;
		height: 100%;
		padding: 10px;
		overflow: hidden;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
		color: var(--text);
		text-decoration: none;
		box-shadow: var(--lift);
	}

	/* A row is words on the page's own panel, nothing behind them: a page of
	   covers' colours was hard to look at. Its day's panel draws the edges. */
	.row {
		display: flex;
		align-items: center;
		gap: 14px;
		min-width: 0;
		min-height: 76px;
		padding: 10px 16px;
		color: var(--text);
		text-decoration: none;
		transition: background-color var(--fast) var(--ease);
	}

	.row:hover {
		background: color-mix(in srgb, var(--text) 4%, transparent);
	}

	.row:focus-visible {
		outline-offset: -3px;
	}

	.card .back.blurred {
		filter: blur(32px) saturate(1.8);
	}

	.row .words {
		gap: 3px;
		text-shadow: none;
	}

	.did,
	.title,
	.row .with {
		line-height: 1.25;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.did {
		font-size: 0.8125rem;
		color: var(--text-dim);
	}

	.title {
		font-size: 0.9375rem;
		font-weight: 600;
	}

	.row .with {
		font-size: 0.75rem;
		color: var(--text-faint);
	}

	.cover {
		flex: none;
		width: 38px;
		height: 57px;
		border-radius: 6px;
		overflow: hidden;
		background: var(--bg-elev-2);
	}

	.cover img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.room {
		position: absolute;
		inset: 0;
		z-index: -1;
	}

	.back {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: center 30%;
		transition: transform 600ms var(--ease);
	}

	.back.blurred {
		inset: -20px;
		width: calc(100% + 40px);
		height: calc(100% + 40px);
		filter: blur(18px) saturate(1.2);
	}

	.card:hover .back {
		transform: scale(1.05);
	}

	.shade {
		position: absolute;
		inset: 0;
		background: linear-gradient(
			90deg,
			color-mix(in srgb, var(--bg) 92%, transparent) 0%,
			color-mix(in srgb, var(--bg) 84%, transparent) 55%,
			color-mix(in srgb, var(--bg) 60%, transparent) 100%
		);
		transition: background var(--fast) var(--ease);
	}

	.card:hover .shade {
		background: linear-gradient(
			90deg,
			color-mix(in srgb, var(--bg) 88%, transparent) 0%,
			color-mix(in srgb, var(--bg) 78%, transparent) 55%,
			color-mix(in srgb, var(--bg) 52%, transparent) 100%
		);
	}

	.poster {
		flex: none;
		width: 58px;
		aspect-ratio: 2 / 3;
		border-radius: var(--radius-sm);
		background: var(--bg-elev-2);
		overflow: hidden;
		box-shadow: 0 6px 16px -6px rgb(0 0 0 / 0.7);
	}

	.poster img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.words {
		display: flex;
		flex-direction: column;
		gap: 5px;
		min-width: 0;
		flex: 1;
		text-shadow: 0 1px 8px color-mix(in srgb, var(--bg) 60%, transparent);
	}

	.who {
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
	}

	.who strong {
		min-width: 0;
		font-size: 0.95rem;
		font-weight: 700;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	/* How much, as a figure of its own beside the name. */
	.amount {
		flex: none;
		margin-left: auto;
		padding: 2px 8px;
		border-radius: 999px;
		background: color-mix(in srgb, var(--bg) 40%, color-mix(in srgb, var(--text) 24%, transparent));
		font-size: 0.72rem;
		font-weight: 700;
		white-space: nowrap;
		text-shadow: none;
	}

	.amount.done {
		background: var(--status-completed);
		color: var(--status-completed-ink, var(--status-on));
	}

	.line {
		font-size: 0.86rem;
		line-height: 1.3;
		color: color-mix(in srgb, var(--text) 88%, transparent);
		display: -webkit-box;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		overflow: hidden;
	}

	.foot {
		display: flex;
		gap: 4px;
		min-width: 0;
		margin-top: auto;
		font-size: 0.74rem;
		color: var(--text-dim);
		white-space: nowrap;
	}

	.with {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
