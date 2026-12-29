<!--
	A title as a row: a small poster, its name, one quiet line, and at the
	end where it stands in the library: a tick, or a + that puts it there.
	For a phone's lists, where a name reads better beside its picture than
	under a third of the screen. The link is the row; the button stands
	beside it, never inside it.
-->
<script lang="ts">
	import { img } from '#lib/api';
	import { contextMenu, type MenuSource } from '#lib/menu.svelte';
	import { titleHref, type TitleRef, titleRel } from '#lib/titles';
	import type { HTMLAnchorAttributes, MouseEventHandler } from 'svelte/elements';
	import type { Kind, Status } from '#lib/types';
	import { KIND_ICON, statusLabel } from '#lib/types';
	import Icon from './Icon.svelte';

	interface Props extends HTMLAnchorAttributes {
		kind: Kind;
		/** Which title: by Frog's id, or as a provider names it. */
		ref: TitleRef;
		name: string;
		posterPath: string | null;
		/** A backdrop to crop when there is no poster. */
		fallbackPath?: string | null;
		/** The quiet line under the name: "Film · 2012". */
		line?: string | null;
		/** Where it stands in the library; null when it is not in it. */
		status?: Status | null;
		/** What a right-click, or a hold, offers. Unset, the row has no menu. */
		menu?: MenuSource;
		/** One of a list's first rows: its picture is asked for at once. */
		first?: boolean;
		/** The + is at work: it waits. */
		busy?: boolean;
		/** The +, for a title not in the library. Unset, the row has none. */
		onadd?: MouseEventHandler<HTMLButtonElement>;
		/** The tick, for one that is. Unset, the tick is a mark and no button. */
		onkept?: MouseEventHandler<HTMLButtonElement>;
	}

	let {
		kind,
		ref,
		name,
		posterPath,
		fallbackPath = null,
		line = null,
		status = null,
		menu,
		first = false,
		busy = false,
		onadd,
		onkept,
		class: extra,
		...rest
	}: Props = $props();

	// The row's picture is 46 across, so the smaller poster fills it on any screen.
	const src = $derived(img(posterPath, 'w185') ?? img(fallbackPath, 'w300'));
	const href = $derived(titleHref({ ...ref, kind }));
	const kept = $derived(status ? statusLabel(status, kind) : null);

	/** A picture that will not come: the row says what it is with its icon. */
	let failed = $state(false);
</script>

<div class="title-row">
	<a
		{...rest}
		class={['link', extra]}
		href={href ?? undefined}
		rel={titleRel(href)}
		title={name}
		use:contextMenu={menu}
	>
		<span class="art">
			{#if src && !failed}
				<img
					{src}
					alt=""
					loading={first ? 'eager' : 'lazy'}
					decoding="async"
					onerror={() => (failed = true)}
				/>
			{:else}
				<Icon name={KIND_ICON[kind]} size={18} />
			{/if}
		</span>
		<span class="words">
			<span class="name">{name}</span>
			{#if line}<span class="line">{line}</span>{/if}
		</span>
	</a>

	{#if kept && onkept}
		<button
			class="btn act kept"
			title={kept}
			aria-label="{name}: {kept}"
			aria-haspopup="menu"
			onclick={onkept}
		>
			<Icon name="check" size={20} />
		</button>
	{:else if kept}
		<span class="act kept mark" role="img" title={kept} aria-label="{name}: {kept}">
			<Icon name="check" size={20} />
		</span>
	{:else if onadd}
		<button
			class="btn act"
			disabled={busy}
			title="Add to your library"
			aria-label="Add {name} to your library"
			onclick={onadd}
		>
			<Icon name="plus" size={20} />
		</button>
	{/if}
</div>

<style>
	.title-row {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 8px 10px 8px 8px;
		border: 1px solid var(--line);
		border-radius: var(--radius-sm);
		background: var(--bg-elev);
	}

	/* The name's column may shrink, so one long word never widens the row. */
	.link {
		flex: 1;
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
	}

	/* A poster's shape, its corners set inside the row's own. */
	.art {
		flex: none;
		display: grid;
		place-items: center;
		width: 46px;
		aspect-ratio: 2 / 3;
		border-radius: calc(var(--radius-sm) - 6px);
		overflow: hidden;
		background: var(--bg-elev-2);
		color: var(--text-faint);
	}

	.art img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.words {
		display: flex;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
	}

	.name {
		font-size: 0.95rem;
		font-weight: 650;
		line-height: 1.25;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	.line {
		overflow: hidden;
		font-size: 0.8rem;
		color: var(--text-dim);
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	/* A finger's square, whatever the button's own padding would make it. */
	.act {
		flex: none;
		width: 44px;
		height: 44px;
		padding: 0;
	}

	/* In the library: filled quietly, so the + of the rows around it is
	   what reads as something to press. */
	.act.kept {
		border-color: transparent;
		background: var(--accent-soft);
		color: var(--accent);
	}

	.mark {
		display: grid;
		place-items: center;
		border-radius: var(--radius-btn);
	}
</style>
