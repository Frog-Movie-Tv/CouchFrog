<script lang="ts">
	import { img } from '#lib/api';
	import Score from './Score.svelte';
	import Icon from './Icon.svelte';
	import BookCover from './BookCover.svelte';
	import { formatScore } from '#lib/format';
	import { contextMenu, type MenuSource } from '#lib/menu.svelte';
	import { morph as opened } from '#lib/morph.svelte';
	import { settings } from '#lib/settings.svelte';
	import { withLine } from '#lib/together';
	import { titleHref, type TitleRef, titleRel } from '#lib/titles';
	import { untrack } from 'svelte';
	import type { HTMLAnchorAttributes } from 'svelte/elements';
	import type { Kind, Mate, Status } from '#lib/types';
	import { isReading, KIND_ICON, KIND_LABEL, STATUS_ICON, statusLabel } from '#lib/types';

	interface Props extends HTMLAnchorAttributes {
		kind: Kind;
		/** Which title: by Frog's id, or as a provider names it. */
		ref: TitleRef;
		name: string;
		posterPath: string | null;
		year?: string | number | null;
		/** A word under the name that is always shown: "Sequel", "Side story". */
		note?: string | null;
		status?: Status | null;
		rating?: number | null;
		watched?: number;
		total?: number;
		/** Enables the shared-element morph into the title page. */
		morph?: boolean;
		/** Show a Film / Show badge, for mixed result lists. */
		kindBadge?: boolean;
		size?: string;
		/** A backdrop to crop when TMDB has no poster, as small titles often do. */
		fallbackPath?: string | null;
		/** Library's edit mode: ticked or not. Unset, the card has no tick. */
		selected?: boolean;
		/** Watched again this many times, said beside the status. */
		rewatches?: number;
		/** What a right-click, or a hold, offers. Unset, the card has no menu. */
		menu?: MenuSource;
		/** Who it was watched with, said under its name. */
		together?: Mate[];
		/** The picture alone, for a shelf whose edge carries the words. */
		bare?: boolean;
		/** A word on the picture's corner: "1 new", "2 to watch". */
		tag?: string | null;
		/** Where you are in it, under the name: "17/28 · Next S02E05". */
		where?: string | null;
		/**
		 * One of the first cards of a list that is the page: its picture is
		 * asked for at once, ahead of the rest. A lazy picture waits for
		 * layout before it is even asked for, and the first row is what the
		 * page is judged by.
		 */
		first?: boolean;
		/**
		 * The Library's card: the name stands on the cover's foot under the
		 * status, and `line` is the one line under the cover. The score and the
		 * corner's word are left to that line.
		 */
		cover?: boolean;
		/** What a `cover` card says under its picture: "S2 · E4 next · 6 left". */
		line?: string | null;
		/**
		 * Its status as a label on the cover. Only Search's cards carry one
		 * (the owners' call, 2026-12-21): there it says what is already
		 * yours among strangers; anywhere else the page already says it.
		 */
		labelled?: boolean;
	}

	let {
		kind,
		ref,
		name,
		posterPath,
		year = null,
		note = null,
		status = null,
		rating = null,
		watched = 0,
		total = 0,
		morph = false,
		kindBadge = false,
		size = 'w342',
		fallbackPath = null,
		selected,
		rewatches = 0,
		menu,
		together = [],
		bare = false,
		tag = null,
		where = null,
		first = false,
		cover = false,
		line = null,
		labelled = false,
		...rest
	}: Props = $props();

	/**
	 * Asked for by its one address, with no sizes to choose from. A browser
	 * can say a picture failed while it was still choosing between sizes,
	 * before it asked for any (Safari did, for every lazy picture with
	 * `sizes="auto"`), so a first failure only drops the choice and asks
	 * again; the second one is the picture's own.
	 */
	let plain = $state(false);

	/**
	 * What is read is drawn as the book it is (`BookCover`), in every list.
	 * It carries nothing on its cover but edit mode's tick: no badge, tag or
	 * bar, and its score stands under its name.
	 */
	const book = $derived(isReading(kind));

	const src = $derived(img(posterPath, size));
	// The same picture a size down beside it, and the browser takes the one
	// its card and screen need: a phone's card is 104 across, where the
	// larger picture was three times the bytes for nothing seen. Data saver
	// has chosen the smaller one already.
	const srcset = $derived(
		size === 'w342' && posterPath && !settings.current.dataSaver && !plain
			? `${img(posterPath, 'w185')} 185w, ${img(posterPath, 'w342')} 342w`
			: undefined
	);
	/**
	 * How wide a card is drawn: about a third of a phone's screen, and never
	 * past 180 on anything wider. Written out, not `sizes="auto"`: Safari
	 * takes `auto` on a lazy picture as a failed one, and every card below
	 * the first row then drew its name instead of its cover.
	 */
	const CARD_SIZES = '(max-width: 640px) 30vw, 180px';
	/** A turned book is drawn at an angle, which softens a picture of just its
	 *  size: it asks for one larger. */
	const BOOK_SIZES = '(max-width: 640px) 45vw, 260px';
	const fallback = $derived(posterPath ? null : img(fallbackPath, 'w780'));
	const progress = $derived(total > 0 ? Math.min(100, (watched / total) * 100) : 0);
	const scored = $derived(
		rating === null ? null : formatScore(rating, settings.current.scoreFormat)
	);
	const show = $derived(settings.current);
	const href = $derived(titleHref({ ...ref, kind }));
	// The title page names its poster by Frog's id; a provider's address is
	// only a step on the way there.
	const key = $derived(ref.id ? `t${ref.id}` : `${kind}-${ref.tmdb_id ?? ref.anilist_id}`);
	const named = $derived(morph && opened.key === key);

	/** The picture fades in once it is there, instead of popping in. */
	let loaded = $state(false);

	/* A status that arrives while the card is on screen (Add, a tick
	   elsewhere) lands with a small pop, so the press visibly did something.
	   One the card was drawn with just stands there: a library of six hundred
	   does not pop on opening. */
	const born = untrack(() => status);
	const landed = $derived(status !== null && status !== born);

	/** A picture that will not come (a cover Open Library has lost). */
	let failed = $state(false);

	function missed() {
		if (srcset) plain = true;
		else failed = true;
	}

	/** One the browser already has (Back, a second visit) shows at once. */
	function known(node: HTMLImageElement) {
		if (node.complete && node.naturalWidth > 0) loaded = true;
	}
</script>

<a
	class="poster"
	href={href ?? undefined}
	rel={titleRel(href)}
	title={name}
	style:view-transition-name={named ? `poster-${key}` : undefined}
	use:contextMenu={menu}
	onclick={(e) => {
		if (!morph) return;
		opened.key = key;
		// Named now, before the transition takes its picture of this page.
		e.currentTarget.style.viewTransitionName = `poster-${key}`;
	}}
	{...rest}
>
	{#snippet tick()}
		{#if selected !== undefined}
			<span class="tick" class:on={selected} aria-hidden="true">
				{#if selected}<Icon name="check" size={15} />{/if}
			</span>
		{/if}
	{/snippet}
	{#if book}
		<div class="shelved">
			<BookCover card {first} {src} {srcset} sizes={BOOK_SIZES} {name} author={note} />
			{@render tick()}
		</div>
	{:else}
		<div class="art" class:picked={selected} class:cover>
			{#if src && !failed}
				{#if !loaded}
					<!-- A slow picture (a book's cover takes Open Library a second or
				     two) leaves the card saying what it is, not an empty box. -->
					<div class="placeholder waiting" aria-hidden="true">
						<Icon name={KIND_ICON[kind]} size={26} />
						<span>{name}</span>
					</div>
				{/if}
				<img
					{src}
					{srcset}
					sizes={srcset ? (first ? '(max-width: 640px) 45vw, 180px' : CARD_SIZES) : undefined}
					alt=""
					loading={first ? 'eager' : 'lazy'}
					fetchpriority={first ? 'high' : undefined}
					decoding="async"
					class="art-img"
					class:loaded
					use:known
					onload={() => (loaded = true)}
					onerror={missed}
				/>
			{:else if fallback}
				<img class="cropped" src={fallback} alt="" loading="lazy" decoding="async" />
			{:else}
				<!-- No artwork anywhere: a drawn card rather than an empty box. -->
				<div class="placeholder">
					<Icon name={KIND_ICON[kind]} size={26} />
					<span>{name}</span>
				</div>
			{/if}

			{#if kindBadge}
				<!-- Film or show as a mark in the corner, so the picture keeps its
			     face and the words stay under it. -->
				<span class="kind" title={KIND_LABEL[kind]}>
					<Icon name={KIND_ICON[kind]} size={12} />
					<span class="sr">{KIND_LABEL[kind]}</span>
				</span>
			{/if}

			{#if scored && show.showRating && !cover}
				<span class="score"><Score value={rating} /></span>
			{/if}

			{#if tag && selected === undefined && !cover}
				<span class="tag" class:fresh={tag.endsWith('new')}>{tag}</span>
			{/if}

			<!-- Where it stands in your library, on the cover's foot, so the
			     words under the cover are the name and how far along. -->
			{#snippet state()}
				{#if status && labelled && show.showBadge && selected === undefined}
					<span
						title={statusLabel(status, kind)}
						class="state status-tag"
						class:landed
						class:above={progress > 0 && progress < 100 && show.showProgress}
						class:beside-score={scored && show.showRating && !cover}
						data-status={status}
					>
						<Icon name={STATUS_ICON[status]} size={12} /><span class="state-word"
							>{statusLabel(status, kind)}</span
						>
						{#if rewatches > 0}
							<span
								class="again"
								title={rewatches === 1 ? 'Watched again' : `Watched again ${rewatches} times`}
								>· <Icon name="repeat" size={11} />{rewatches}×</span
							>
						{/if}
					</span>
				{/if}
			{/snippet}
			{#if cover}
				<!-- The status and the name share the cover's foot, over a shade
				     that keeps them readable on any picture. -->
				<div class="foot">
					{@render state()}
					<span class="on-cover">{name}</span>
				</div>
			{:else}
				{@render state()}
			{/if}

			{#if progress > 0 && progress < 100 && show.showProgress}
				<div class="progress"><i style:width="{progress}%"></i></div>
			{/if}

			{@render tick()}
		</div>
	{/if}

	{#if cover && !book}
		{#if line || together.length}
			<div class="meta under">
				{#if line}<span class="line">{line}</span>{/if}
				{#if together.length}
					<span class="with" title={withLine(together)}>
						<Icon name="users" size={11} />{withLine(together)}
					</span>
				{/if}
			</div>
		{/if}
	{:else if !bare}
		<div class="meta">
			<span class="name">{name}</span>
			{#if note}
				<span class="year">{note}{year && show.showYear ? ` · ${year}` : ''}</span>
			{:else if year && show.showYear}<span class="year">{year}</span>{/if}
			{#if where && show.showProgress}
				<span class="where">{where}</span>
			{/if}
			{#if line}<span class="line">{line}</span>{/if}
			{#if book && scored && show.showRating && !cover}
				<span class="year"><Score value={rating} /></span>
			{/if}
			{#if together.length}
				<span class="with" title={withLine(together)}>
					<Icon name="users" size={11} />{withLine(together)}
				</span>
			{/if}
		</div>
	{/if}
</a>

<style>
	.poster {
		display: flex;
		flex-direction: column;
		gap: 8px;
		min-width: 0;
	}

	.art {
		position: relative;
		container: cover / inline-size;
		aspect-ratio: 2 / 3;
		border-radius: var(--radius-sm);
		overflow: hidden;
		background: var(--bg-elev-2);
		/* A small shadow at rest: a deep blurred one under every card of a
		   library cost frames while scrolling. Lifted, it gets the deep one. */
		box-shadow: var(--shadow-1);
		transition:
			transform 260ms var(--ease),
			box-shadow 260ms var(--ease);
	}

	/* A card lifts toward you, as one does under a TV remote. */
	.poster:hover .art,
	.poster:focus-visible .art {
		transform: scale(1.04);
		box-shadow:
			0 24px 50px -18px rgba(0, 0, 0, 0.75),
			0 0 0 1px var(--line-strong);
	}

	/* A book stands in the room a poster takes, every one the same size. */
	.shelved {
		position: relative;
		/* Its shadow falls a little under it, clear of the name. */
		margin-bottom: 6px;
	}

	.art-img {
		position: relative;
		opacity: 0;
		transition: opacity 200ms var(--ease);
	}

	/* Under the picture, and only once it has kept you waiting: a poster that
	   is there in a moment never flashes its name first. */
	.placeholder.waiting {
		position: absolute;
		inset: 0;
		opacity: 0;
		animation: waiting-in 260ms var(--ease) 500ms forwards;
	}

	@keyframes waiting-in {
		to {
			opacity: 1;
		}
	}

	.art-img.loaded {
		opacity: 1;
	}

	/* A soft light passing over the card on hover: the poster as an object. */
	.art::after {
		content: '';
		position: absolute;
		inset: 0;
		pointer-events: none;
		background: linear-gradient(
			115deg,
			transparent 35%,
			rgb(255 255 255 / 0.16) 50%,
			transparent 65%
		);
		transform: translateX(-120%);
		transition: transform 0s;
	}

	.poster:hover .art::after {
		transform: translateX(120%);
		transition: transform 700ms var(--ease);
	}

	img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		display: block;
	}

	/* A landscape backdrop standing in for a poster: cropped to the middle,
	   where the subject usually is. */
	.cropped {
		object-position: center;
	}

	.placeholder {
		width: 100%;
		height: 100%;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 10px;
		padding: 14px;
		text-align: center;
		background:
			radial-gradient(
				120% 70% at 50% 0%,
				color-mix(in srgb, var(--accent) 16%, transparent),
				transparent 70%
			),
			linear-gradient(160deg, var(--bg-elev-2), var(--bg-elev));
		color: var(--text-faint);
	}

	.placeholder span {
		font-family: var(--font-display);
		font-size: 0.86rem;
		font-weight: 650;
		line-height: 1.25;
		color: var(--text-dim);
		display: -webkit-box;
		-webkit-line-clamp: 4;
		line-clamp: 4;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	.kind {
		position: absolute;
		top: 7px;
		right: 7px;
		display: grid;
		place-items: center;
		width: 24px;
		height: 24px;
		border-radius: 50%;
		background: rgba(10, 10, 14, 0.78);
		border: 1px solid rgba(255, 255, 255, 0.16);
		color: #fff;
	}

	.sr {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}

	/* Library's edit mode. Bottom left: the kind keeps the top, the score
	   the bottom right. */
	.tick {
		position: absolute;
		left: 7px;
		bottom: 7px;
		display: grid;
		place-items: center;
		width: 26px;
		height: 26px;
		border-radius: 50%;
		border: 2px solid #fff;
		background: rgba(10, 10, 14, 0.55);
		color: var(--accent-ink);
	}

	.tick.on {
		border-color: var(--accent);
		background: var(--accent);
	}

	.art.picked {
		outline: 3px solid var(--accent);
		outline-offset: 1px;
	}

	.score {
		position: absolute;
		right: 7px;
		bottom: 7px;
		padding: 3px 8px;
		border-radius: var(--radius-pill);
		font-size: 0.72rem;
		font-weight: 700;
		background: rgba(10, 10, 14, 0.8);
		border: 1px solid rgba(255, 255, 255, 0.14);
		color: #fff;
	}

	/* New episodes, or what is left: top left, out of the kind's corner. */
	.tag {
		position: absolute;
		top: 6px;
		left: 6px;
		padding: 1px 6px;
		border-radius: var(--radius-pill);
		font-size: 0.62rem;
		font-weight: 650;
		line-height: 1.5;
		letter-spacing: 0.01em;
		background: rgba(10, 10, 14, 0.55);
		backdrop-filter: blur(8px);
		-webkit-backdrop-filter: blur(8px);
		color: #fff;
		white-space: nowrap;
		font-variant-numeric: tabular-nums;
	}

	.tag.fresh {
		background: var(--accent);
		border-color: transparent;
		color: var(--accent-ink);
	}

	.where {
		overflow: hidden;
		font-size: 0.74rem;
		color: var(--text-dim);
		font-variant-numeric: tabular-nums;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.progress {
		position: absolute;
		inset: auto 0 0 0;
		height: 3px;
		background: rgba(255, 255, 255, 0.18);
	}

	.progress i {
		display: block;
		height: 100%;
		background: var(--accent);
	}

	.meta {
		display: flex;
		flex-direction: column;
		gap: 1px;
		min-width: 0;
	}

	.name {
		font-size: 0.82rem;
		font-weight: 600;
		line-height: 1.3;
		overflow: hidden;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
	}

	.year {
		font-size: 0.75rem;
		color: var(--text-faint);
	}

	@media (prefers-reduced-motion: no-preference) {
		.state.landed {
			animation: state-in 380ms var(--glide) both;
		}

		.state.landed > :global(svg) {
			animation: state-pop 560ms cubic-bezier(0.3, 1.7, 0.5, 1) both;
		}
	}

	@keyframes state-in {
		from {
			opacity: 0;
			translate: 0 -5px;
		}
	}

	@keyframes state-pop {
		from {
			scale: 0.2;
		}
	}

	/* The status is a solid label (`.status-tag` in app.css) on the cover's
	   lower left, clear of the progress line, beside the score on the right. */
	.state {
		position: absolute;
		left: 7px;
		bottom: 7px;
		max-width: calc(100% - 14px);
		overflow: hidden;
		white-space: nowrap;
		box-shadow: 0 2px 8px rgb(0 0 0 / 0.35);
	}

	.state.above {
		bottom: 10px;
	}

	.state-word {
		overflow: hidden;
		text-overflow: ellipsis;
	}

	/* A narrow cover with a score in its other corner keeps the label's
	   icon and colour only; its name is the label's title. */
	@container cover (max-width: 150px) {
		.state.beside-score .state-word,
		.state.beside-score .again {
			display: none;
		}
	}

	.with {
		display: flex;
		align-items: center;
		gap: 4px;
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		font-size: 0.72rem;
		color: var(--text-faint);
	}

	.with :global(svg) {
		flex: none;
	}

	.again {
		display: inline-flex;
		align-items: center;
		gap: 3px;
		opacity: 0.75;
	}

	/* The Library's card: status and name on the cover, one line under it. */
	.poster:has(> .art.cover) {
		gap: 6px;
	}

	.art.cover {
		border-radius: 10px;
	}

	.foot {
		position: absolute;
		inset: auto 0 0 0;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 5px;
		padding: 44px 7px 12px;
		/* Dark in every theme: the words on it are always light. */
		background: linear-gradient(to top, rgb(5 6 11 / 0.86) 12%, rgb(5 6 11 / 0.5) 58%, transparent);
		pointer-events: none;
	}

	.foot .state {
		position: static;
		max-width: 100%;
		pointer-events: auto;
	}

	.on-cover {
		font-size: 0.9375rem;
		font-weight: 700;
		line-height: 1.2;
		color: rgb(255 255 255 / 0.92);
		overflow: hidden;
		display: -webkit-box;
		-webkit-line-clamp: 3;
		line-clamp: 3;
		-webkit-box-orient: vertical;
	}

	/* The name is on the cover already: a drawn card keeps only its mark. */
	.art.cover .placeholder span {
		display: none;
	}

	.art.cover .progress {
		z-index: 1;
		height: 4px;
		background: color-mix(in srgb, var(--bg) 60%, transparent);
	}

	/* Edit mode's tick moves up: the foot is the name's. */
	.art.cover .tick,
	.shelved .tick {
		top: 7px;
		bottom: auto;
	}

	.line {
		overflow: hidden;
		font-size: 0.75rem;
		line-height: 1.25;
		color: var(--text-faint);
		font-variant-numeric: tabular-nums;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
