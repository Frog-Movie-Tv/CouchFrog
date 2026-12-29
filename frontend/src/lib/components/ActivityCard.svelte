<script lang="ts">
	import { activityLine } from '#lib/activity';
	import { img } from '#lib/api';
	import { titleHref } from '#lib/titles';
	import { session } from '#lib/session.svelte';
	import Avatar from './Avatar.svelte';
	import type { ActivityItem } from '#lib/types';

	interface Props {
		item: ActivityItem;
	}

	let { item }: Props = $props();

	const name = $derived(item.who.display_name || item.who.username);
	const poster = $derived(img(item.title.poster_path, 'w185'));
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

<!-- Its day stands over it, so it says none. -->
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

<style>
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

	.words {
		display: flex;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
		flex: 1;
	}

	.did,
	.title,
	.with {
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

	.with {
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
</style>
