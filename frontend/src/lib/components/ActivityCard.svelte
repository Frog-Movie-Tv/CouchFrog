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
		/** One line across, as Activity lists them: who and what, then the cover. */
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
		<span class="room" aria-hidden="true">
			{#if poster}
				<img class="back blurred" src={poster} alt="" loading="lazy" decoding="async" />
			{:else if backdrop}
				<img class="back blurred" src={backdrop} alt="" loading="lazy" decoding="async" />
			{/if}
			<span class="shade"></span>
		</span>
		<Avatar src={item.who.avatar} name={item.who.username} size={40} />
		<span class="words">
			<span class="did">{name} {did}</span>
			<strong class="title">{item.title.name}</strong>
			<span class="foot">
				{#if amount}<span>{amount} ·</span>{/if}
				<span>{relativeDate(item.at)}</span>
				{#if company}<span class="with">· {company}</span>{/if}
			</span>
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
	/* Over the title's own picture, under a shade dark enough in every theme
	   that the words are always light on it. */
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
		color: #fff;
		text-decoration: none;
		box-shadow: var(--lift);
	}

	/* A row is the title's own colour coming in from the right: its cover,
	   blurred, under a shade that is dark at the words' side in every theme. */
	.row {
		position: relative;
		isolation: isolate;
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
		min-height: 82px;
		padding: 10px 14px;
		overflow: hidden;
		border: 1px solid var(--line);
		border-radius: 18px;
		background: rgb(18 19 26);
		color: #fff;
		text-decoration: none;
	}

	.row .shade,
	.row:hover .shade {
		background: linear-gradient(
			90deg,
			rgb(18 19 26) 0%,
			rgb(18 19 26 / 0.55) 55%,
			rgb(18 19 26 / 0.12) 100%
		);
	}

	.row .back.blurred,
	.card .back.blurred {
		filter: blur(32px) saturate(1.8);
	}

	.row .words {
		gap: 3px;
		text-shadow: none;
	}

	.did {
		font-size: 0.8125rem;
		line-height: 1.25;
		color: rgb(255 255 255 / 0.76);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.title {
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 1.25;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.row .foot {
		margin-top: 0;
		font-size: 0.75rem;
		line-height: 1.25;
		color: rgb(255 255 255 / 0.6);
	}

	.cover {
		flex: none;
		width: 40px;
		height: 60px;
		border-radius: 6px;
		overflow: hidden;
		background: rgb(255 255 255 / 0.08);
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
			rgb(8 9 14 / 0.9) 0%,
			rgb(8 9 14 / 0.78) 55%,
			rgb(8 9 14 / 0.5) 100%
		);
		transition: background var(--fast) var(--ease);
	}

	.card:hover .shade {
		background: linear-gradient(
			90deg,
			rgb(8 9 14 / 0.84) 0%,
			rgb(8 9 14 / 0.68) 55%,
			rgb(8 9 14 / 0.38) 100%
		);
	}

	.poster {
		flex: none;
		width: 58px;
		aspect-ratio: 2 / 3;
		border-radius: var(--radius-sm);
		background: rgb(255 255 255 / 0.08);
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
		text-shadow: 0 1px 8px rgb(0 0 0 / 0.5);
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
		background: rgb(255 255 255 / 0.14);
		font-size: 0.72rem;
		font-weight: 700;
		white-space: nowrap;
		text-shadow: none;
	}

	.amount.done {
		background: color-mix(in srgb, var(--status-completed, #3fb950) 70%, transparent);
	}

	.line {
		font-size: 0.86rem;
		line-height: 1.3;
		color: rgb(255 255 255 / 0.86);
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
		color: rgb(255 255 255 / 0.66);
		white-space: nowrap;
	}

	.with {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
