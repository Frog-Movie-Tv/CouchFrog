<script lang="ts">
	import { NAME, pageTitle } from '#lib/brand';
	import { addFrom, chooseStatus } from '#lib/add';
	import { api, img } from '#lib/api';
	import Avatar from '#lib/components/Avatar.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import Icon, { type IconName } from '#lib/components/Icon.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import LoadMore from '#lib/components/LoadMore.svelte';
	import Logo from '#lib/components/Logo.svelte';
	import Spinner from '#lib/components/Spinner.svelte';
	import { failure, type Failure } from '#lib/failure';
	import { relativeDate } from '#lib/format';
	import { inbox } from '#lib/inbox.svelte';
	import { avatarOf, personName, reachable } from '#lib/people.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import { toasts } from '#lib/toast.svelte';
	import {
		statusLabel,
		type FollowRequest,
		type Notice,
		type NoticeKinds,
		type NoticeWants,
		type Recommendation,
		type Status
	} from '#lib/types';

	/*
	 * Everything Frog told this account, newest first, and the titles people
	 * recommended to it. For you only appears once somebody has recommended
	 * something; until then the page is Everything, with no tabs.
	 */

	let items = $state<Notice[]>([]);
	let forYou = $state<Recommendation[]>([]);
	/** Who waits for your yes, above everything until answered. */
	let requests = $state<FollowRequest[]>([]);
	let next = $state<number | null>(null);
	let loading = $state(true);
	let more = $state(false);
	let failed = $state<Failure | null>(null);
	let tab = $state<'for-you' | 'all'>('all');
	let opened = false;
	// The Unread chip narrows Everything to what was new when the page opened.
	let onlyUnread = $state(false);

	async function load() {
		loading = true;
		failed = null;
		try {
			const r = await api.notifications();
			items = r.items;
			forYou = r.for_you ?? [];
			requests = r.follow_requests ?? [];
			next = r.next;
			// Something waiting for an answer: that is what the page opens on.
			// Read again after a change, it stays where it is.
			if (!opened) tab = forYou.some((x) => !x.answered && !x.title.status) ? 'for-you' : 'all';
			opened = true;
			inbox.set(r.unread);
			// Seeing them is reading them.
			const unseen = items.filter((i) => !i.read).map((i) => i.id);
			if (unseen.length) inbox.set((await api.markRead(unseen)).unread);
		} catch (e) {
			failed = failure(e, {
				title: 'Could not load your notifications',
				hint: 'Try again in a minute.'
			});
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		void load();
	});

	async function loadMore() {
		if (!next || more) return;
		more = true;
		try {
			const r = await api.notifications(next);
			const seen = new Set(items.map((i) => i.id));
			items = [...items, ...r.items.filter((i) => !seen.has(i.id))];
			next = r.next;
			const unseen = r.items.filter((i) => !i.read).map((i) => i.id);
			if (unseen.length) inbox.set((await api.markRead(unseen)).unread);
		} catch (e) {
			toasts.error(e);
		} finally {
			more = false;
		}
	}

	async function markAll() {
		try {
			inbox.set((await api.markRead()).unread);
			items = items.map((i) => ({ ...i, read: true }));
		} catch (e) {
			toasts.error(e);
		}
	}

	/** Into your library with the status you choose, and the recommendation answered. */
	async function add(rec: Recommendation, e: MouseEvent) {
		const done = await addFrom(rec.title, e.currentTarget as HTMLElement, e, load);
		if (!done) return;
		try {
			await api.answerRecommendation(rec.id, 'added');
			forYou = forYou.map((r) =>
				r.id === rec.id
					? { ...r, answered: 'added', title: { ...r.title, status: done.status } }
					: r
			);
		} catch (err) {
			toasts.error(err);
		}
	}

	async function dismiss(rec: Recommendation) {
		try {
			await api.answerRecommendation(rec.id, 'dismissed');
			forYou = forYou.filter((r) => r.id !== rec.id);
			toasts.undoable(`Dismissed ${rec.title.name}`, async () => {
				await api.answerRecommendation(rec.id, rec.answered);
				await load();
			});
		} catch (e) {
			toasts.error(e);
		}
	}

	/** Someone says you watched it with them: into your own diary, or not you at all. */
	async function together(n: Notice, action: 'add' | 'not_me', e?: MouseEvent) {
		try {
			let status: Status | undefined;
			if (action === 'add' && n.title && !n.title.status && e) {
				const chosen = await chooseStatus(n.title, e.currentTarget as HTMLElement, { event: e });
				if (!chosen) return;
				status = chosen;
			}
			const r = await api.answerTogether(n.id, action, status);
			if (action === 'not_me') {
				items = items.filter((i) => i.id !== n.id);
				toasts.push('Taken off');
			} else {
				items = items.map((i) =>
					i.id === n.id ? { ...i, payload: { ...(i.payload ?? {}), answered: 'added' } } : i
				);
				toasts.push(r.copied ? `Added to your diary` : 'Already in your diary');
			}
		} catch (err) {
			toasts.error(err);
		}
	}

	async function answerFollow(asker: FollowRequest, accept: boolean) {
		const before = requests;
		requests = requests.filter((r) => r.username !== asker.username);
		try {
			await api.answerFollow(asker.username, accept);
			// Its line is answered with it.
			items = items.filter(
				(n) => !(n.kind === 'follow_request' && n.actor?.username === asker.username)
			);
			toasts.push(accept ? `${personName(asker)} now follows you` : 'Request declined');
		} catch (e) {
			requests = before;
			toasts.error(e);
		}
	}

	/**
	 * Off the page, with Undo. A recommendation's line goes, the
	 * recommendation stays in For you to answer.
	 */
	async function remove(n: Notice) {
		const before = items;
		items = items.filter((i) => i.id !== n.id);
		try {
			const r = await api.removeNotice(n.id);
			inbox.set(r.unread);
			toasts.undoable('Notification removed', async () => {
				inbox.set((await api.restoreNotices(r.ids)).unread);
				await load();
			});
		} catch (e) {
			items = before;
			toasts.error(e);
		}
	}

	async function clearAll() {
		const before = { items, next };
		items = [];
		next = null;
		try {
			const r = await api.clearNotices();
			inbox.set(r.unread);
			toasts.undoable('Notifications cleared', async () => {
				inbox.set((await api.restoreNotices(r.ids)).unread);
				await load();
			});
		} catch (e) {
			({ items, next } = before);
			toasts.error(e);
		}
	}

	// A line swiped sideways on a touch screen follows the finger, and goes
	// once it has travelled far enough.
	let swiping = $state<{ id: number; x: number; y: number; dx: number; sideways: boolean } | null>(
		null
	);
	const SWIPE_AWAY = 0.35;

	function swipeStart(e: PointerEvent, n: Notice) {
		if (e.pointerType !== 'touch') return;
		swiping = { id: n.id, x: e.clientX, y: e.clientY, dx: 0, sideways: false };
	}

	function swipeMove(e: PointerEvent) {
		if (!swiping) return;
		const dx = e.clientX - swiping.x;
		const dy = e.clientY - swiping.y;
		if (!swiping.sideways) {
			// Up and down is a scroll, and leaves the line alone.
			if (Math.abs(dy) > 10 && Math.abs(dy) > Math.abs(dx)) {
				swiping = null;
				return;
			}
			if (Math.abs(dx) < 10) return;
			swiping.sideways = true;
			try {
				(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
			} catch {
				// A pointer the browser no longer knows: the line follows it anyway.
			}
		}
		swiping.dx = dx;
	}

	function swipeEnd(e: PointerEvent, n: Notice) {
		if (!swiping) return;
		const { dx, sideways } = swiping;
		swiping = null;
		if (!sideways) return;
		const width = (e.currentTarget as HTMLElement).offsetWidth || 1;
		if (Math.abs(dx) / width >= SWIPE_AWAY) void remove(n);
	}

	/** A swipe ends in a click on the link under the finger: not one to follow. */
	let swiped = false;

	/** Today, This week, Earlier: by the day here. */
	function bucket(iso: string): 'Today' | 'This week' | 'Earlier' {
		const then = new Date(iso);
		const now = new Date();
		const start = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
		if (then.getTime() >= start) return 'Today';
		if (then.getTime() >= start - 6 * 86_400_000) return 'This week';
		return 'Earlier';
	}

	const unreadCount = $derived(items.filter((i) => !i.read).length);
	/** Still to answer, so it stands at the top and not a second time in the list. */
	const waits = (n: Notice) =>
		n.kind === 'follow_request' && requests.some((r) => r.username === n.actor?.username);
	const shown = $derived(items.filter((i) => !(onlyUnread && i.read) && !waits(i)));

	const groups = $derived.by(() => {
		const out: { name: string; items: Notice[] }[] = [];
		for (const item of shown) {
			const name = bucket(item.created_at);
			const last = out.at(-1);
			if (last?.name === name) last.items.push(item);
			else out.push({ name, items: [item] });
		}
		return out;
	});

	const unread = $derived(items.some((i) => !i.read) || inbox.unread > 0);

	/** The recommendation behind a notice that still waits for an answer. */
	function waiting(n: Notice) {
		if (n.kind !== 'recommendation' || !n.title) return undefined;
		return forYou.find((r) => r.title.id === n.title!.id && !r.answered && !r.title.status);
	}

	/** The side panel's switches: the same choices as Settings, saved the same way. */
	let wants = $state<NoticeWants | null>(null);
	void api
		.noticeWants()
		.then((w) => (wants = w))
		.catch(() => {});

	const TOLD: { key: keyof NoticeKinds; label: string }[] = [
		{ key: 'releases', label: 'New episodes and films' },
		{ key: 'recommendations', label: 'Recommendations' },
		{ key: 'badges', label: 'Badges' },
		{ key: 'follows', label: 'New followers' },
		{ key: 'together', label: 'Watched with you' }
	];

	async function setWant(key: keyof NoticeKinds, on: boolean) {
		if (!wants) return;
		const before = wants;
		wants = { ...wants, [key]: on };
		try {
			wants = await api.setNoticeWants(wants);
			reachable.forget();
		} catch (e) {
			wants = before;
			toasts.error(e);
		}
	}

	/** A Monday note's figures, for the ones that carry them. */
	function week(n: Notice) {
		const p = (n.payload ?? {}) as Record<string, unknown>;
		if (n.kind !== 'digest' || typeof p.episodes !== 'number') return null;
		const num = (k: string) => (typeof p[k] === 'number' ? (p[k] as number) : 0);
		const figures: { n: string; label: string }[] = [];
		const add = (count: number, one: string, many: string) => {
			if (count > 0) figures.push({ n: String(count), label: count === 1 ? one : many });
		};
		add(num('episodes'), 'episode', 'episodes');
		add(num('films'), 'film', 'films');
		add(num('chapters'), 'chapter', 'chapters');
		add(num('pages'), 'page', 'pages');
		const minutes = num('minutes');
		if (minutes > 0) {
			const [h, m] = [Math.floor(minutes / 60), minutes % 60];
			figures.push({ n: h ? (m ? `${h}h ${m}m` : `${h}h`) : `${m}m`, label: 'watched' });
		}
		const top = p.top as { id: number; name: string; poster_path: string | null } | null;
		return { figures, top: top && typeof top.name === 'string' ? top : null };
	}

	/** What one line says, and where it leads. */
	function line(n: Notice): { text: string; detail?: string; href: string | null; icon: IconName } {
		const who = n.actor ? personName(n.actor) : 'Someone';
		const name = n.title?.name ?? 'A title';
		const titleHref = n.title ? `/t/${n.title.id}` : null;
		const p = (n.payload ?? {}) as Record<string, unknown>;
		const text = (k: string) => (typeof p[k] === 'string' ? (p[k] as string) : undefined);
		switch (n.kind) {
			case 'recommendation':
				return {
					text: `${who} recommended ${name}`,
					detail: text('note'),
					href: titleHref,
					icon: 'share'
				};
			case 'added':
				return { text: `${who} added ${name}`, href: titleHref, icon: 'check' };
			case 'episode':
				return { text: name, detail: text('body'), href: titleHref, icon: 'tv' };
			case 'film':
				return { text: `${name} is out today`, href: titleHref, icon: 'film' };
			case 'badge':
				if (p.earned) {
					const count = typeof p.count === 'number' ? p.count : 1;
					const names = Array.isArray(p.names) ? (p.names as string[]) : [];
					// Steps up a ladder: the same badge, climbing.
					const up = typeof p.up === 'number' ? p.up : 0;
					return {
						text:
							count === 1
								? up
									? `Your badge went up to ${text('name') ?? 'its next step'}`
									: `You earned ${text('name') ?? 'a badge'}`
								: up === count
									? `${count} of your badges went up`
									: `You earned ${count} badges`,
						detail: count === 1 ? undefined : names.join(', '),
						href: text('username')
							? `/people/${encodeURIComponent(text('username')!)}/badges`
							: null,
						icon: 'crown'
					};
				}
				return {
					text: 'You were given a badge',
					detail: text('name'),
					href: text('username') ? `/people/${encodeURIComponent(text('username')!)}/badges` : null,
					icon: 'crown'
				};
			case 'update':
				return {
					text: `${NAME} is now ${text('version') ?? 'up to date'}`,
					detail: "See what's new",
					href: '/whats-new',
					icon: 'sparkle'
				};
			case 'ops':
				return {
					text: text('title') ?? 'Something on the server failed',
					detail: text('body'),
					href: '/admin#server',
					icon: 'server'
				};
			case 'together':
				return {
					text: text('text') ?? `${who} watched ${name} with you`,
					href: titleHref,
					icon: 'users'
				};
			case 'event':
				return {
					text: text('text') ?? name,
					detail: text('body'),
					href: text('slug') ? `/events/${encodeURIComponent(text('slug')!)}` : titleHref,
					icon: 'ticket'
				};
			case 'follow':
				return {
					text: `${who} followed you`,
					href: n.actor ? `/people/${encodeURIComponent(n.actor.username)}` : null,
					icon: 'user-plus'
				};
			case 'follow_request':
				return {
					text: `${who} asked to follow you`,
					href: n.actor ? `/people/${encodeURIComponent(n.actor.username)}` : null,
					icon: 'user-plus'
				};
			case 'follow_accepted':
				return {
					text: `${who} accepted your request`,
					href: n.actor ? `/people/${encodeURIComponent(n.actor.username)}` : null,
					icon: 'user-plus'
				};
			case 'report':
				return {
					text: `${text('username') ?? who} was reported`,
					href: '/admin#reports',
					icon: 'shield'
				};
			case 'warning':
				return {
					text: 'A warning from the moderators',
					detail: text('text'),
					href: null,
					icon: 'shield'
				};
			case 'digest':
				return {
					text: 'Your week',
					// A week written before its figures were kept says it in words.
					detail: week(n) ? undefined : text('body'),
					href: '/stats',
					icon: 'calendar'
				};
		}
		return { text: name, href: titleHref, icon: 'bell' };
	}
</script>

<svelte:head>
	<title>{pageTitle('Notifications')}</title>
</svelte:head>

<div class="page">
	<PhoneHead title="Notifications" back="/" />
	<div class="layout">
		<div class="main">
			<div class="page-head">
				<div class="left">
					<h1>Notifications</h1>
					{#if !loading && !failed && (items.length || forYou.length)}
						<div class="chips" role="group" aria-label="Show">
							<button
								class="chip"
								class:on={tab === 'all' && !onlyUnread}
								onclick={() => {
									tab = 'all';
									onlyUnread = false;
								}}
							>
								All
							</button>
							<button
								class="chip"
								class:on={tab === 'all' && onlyUnread}
								onclick={() => {
									tab = 'all';
									onlyUnread = true;
								}}
							>
								Unread{#if unreadCount}&nbsp;{unreadCount}{/if}
							</button>
							{#if forYou.length}
								<button class="chip" class:on={tab === 'for-you'} onclick={() => (tab = 'for-you')}>
									For you
								</button>
							{/if}
						</div>
					{/if}
				</div>
				{#if !loading && (unread || (tab === 'all' && items.length))}
					<div class="actions">
						{#if unread}
							<button class="btn mark" onclick={markAll}>
								<Icon name="check" size={16} /> Mark all read
							</button>
						{/if}
						{#if tab === 'all' && items.length}
							<button class="btn ghost mark" onclick={clearAll}>Clear all</button>
						{/if}
					</div>
				{/if}
			</div>

			{#if requests.length}
				<section class="group">
					<h2>Follow requests</h2>
					<ul class="notices">
						{#each requests as asker (asker.username)}
							<li class="asks">
								<a class="notice" href="/people/{encodeURIComponent(asker.username)}">
									<span class="art">
										<Avatar src={avatarOf(asker)} name={personName(asker)} size={40} />
									</span>
									<span class="words">
										<strong>{personName(asker)}</strong>
										<time class="faint" datetime={asker.created_at}
											>{relativeDate(asker.created_at)}</time
										>
									</span>
								</a>
								<div class="end">
									<button class="btn primary" onclick={() => answerFollow(asker, true)}>
										Accept
									</button>
									<button class="btn ghost" onclick={() => answerFollow(asker, false)}>
										Decline
									</button>
								</div>
							</li>
						{/each}
					</ul>
				</section>
			{/if}

			{#if loading && !items.length && !forYou.length}
				<Spinner label="Loading notifications" />
			{:else if failed}
				<LoadFailed {failed} onretry={load} />
			{:else if tab === 'for-you' && forYou.length}
				<ul class="recs">
					{#each forYou as rec (rec.id)}
						<li class="rec card">
							<a class="poster" href="/t/{rec.title.id}" aria-label={rec.title.name}>
								{#if rec.title.poster_path}
									<img src={img(rec.title.poster_path, 'w185')} alt="" loading="lazy" />
								{/if}
							</a>
							<div class="body">
								<a class="name" href="/t/{rec.title.id}">
									{rec.title.name}{#if rec.title.year}<span class="faint">
											· {rec.title.year}</span
										>{/if}
								</a>
								<span class="from faint">
									<Avatar src={avatarOf(rec.from)} name={personName(rec.from)} size={18} />
									{personName(rec.from)} · {relativeDate(rec.created_at)}
								</span>
								{#if rec.note}<p class="note">“{rec.note}”</p>{/if}
								<div class="answer">
									{#if rec.title.status}
										<span class="pill status-tag" data-status={rec.title.status}>
											{statusLabel(rec.title.status, rec.title.kind)}
										</span>
									{:else}
										<button
											class="btn primary small"
											aria-haspopup="menu"
											onclick={(e) => add(rec, e)}
										>
											<Icon name="plus" size={14} /> Add
										</button>
									{/if}
									<button class="btn ghost small" onclick={() => dismiss(rec)}>Dismiss</button>
								</div>
							</div>
						</li>
					{/each}
				</ul>
			{:else if !items.length && !requests.length}
				<Empty
					art="rest"
					title="Nothing yet"
					hint="New episodes, badges and recommendations land here."
				>
					<a class="btn primary" href="/library">Open library</a>
				</Empty>
			{:else if items.length && !shown.length && !requests.length}
				<Empty art="rest" title="All caught up" hint="Nothing unread." />
			{:else}
				{#each groups as group (group.name)}
					<section class="group">
						<h2>{group.name}</h2>
						<ul class="notices">
							{#each group.items as n (n.id)}
								{@const said = line(n)}
								{@const figures = week(n)}
								{@const rec = waiting(n)}
								{@const asks = n.kind === 'together' && n.payload?.answered !== 'added'}
								<li
									class:unread={!n.read}
									class:asks
									class:moving={swiping?.id === n.id && swiping.sideways}
									style:translate={swiping?.id === n.id && swiping.sideways
										? `${swiping.dx}px 0`
										: undefined}
									onpointerdown={(e) => swipeStart(e, n)}
									onpointermove={swipeMove}
									onpointerup={(e) => {
										swiped = !!swiping?.sideways;
										swipeEnd(e, n);
									}}
									onpointercancel={() => (swiping = null)}
									onclickcapture={(e) => {
										if (swiped) {
											e.preventDefault();
											e.stopPropagation();
										}
										swiped = false;
									}}
								>
									<svelte:element this={said.href ? 'a' : 'div'} class="notice" href={said.href}>
										<span
											class="art"
											class:mark={n.kind === 'digest'}
											class:cover={n.kind !== 'badge' && !!n.title?.poster_path}
										>
											{#if n.kind === 'digest'}
												<Logo size={30} />
											{:else if n.kind === 'badge' && typeof n.payload?.picture === 'string'}
												<img class="badge-art" src={n.payload.picture} alt="" loading="lazy" />
											{:else if n.title?.poster_path}
												<img src={img(n.title.poster_path, 'w92')} alt="" loading="lazy" />
											{:else if n.actor}
												<Avatar src={avatarOf(n.actor)} name={personName(n.actor)} size={40} />
											{:else}
												<Icon name={said.icon} size={18} />
											{/if}
										</span>
										<span class="words">
											<strong>{said.text}</strong>
											{#if said.detail}<span class="detail">{said.detail}</span>{/if}
											{#if figures}
												<span class="figures">
													{#each figures.figures as f (f.label)}
														<span class="figure"><b>{f.n}</b> {f.label}</span>
													{/each}
												</span>
												{#if figures.top}
													<span class="top">
														{#if figures.top.poster_path}
															<img
																src={img(figures.top.poster_path, 'w92')}
																alt=""
																loading="lazy"
															/>
														{/if}
														<span>Most watched <b>{figures.top.name}</b></span>
													</span>
												{/if}
											{/if}
											<time class="faint" datetime={n.created_at}>{relativeDate(n.created_at)}</time
											>
										</span>
									</svelte:element>
									{#if rec}
										<div class="end">
											<button class="btn primary" aria-haspopup="menu" onclick={(e) => add(rec, e)}>
												<Icon name="plus" size={16} /> Add
											</button>
										</div>
									{:else if asks}
										<div class="end">
											<button
												class="btn"
												aria-haspopup={n.title?.status ? undefined : 'menu'}
												onclick={(e) => together(n, 'add', e)}
											>
												Add to my diary
											</button>
											<button class="btn ghost" onclick={() => together(n, 'not_me')}>
												Not me
											</button>
										</div>
									{/if}
									<button
										class="remove hit"
										aria-label="Remove notification: {said.text}"
										title="Remove"
										onclick={() => remove(n)}
									>
										<Icon name="x" size={12} />
									</button>
								</li>
							{/each}
						</ul>
					</section>
				{/each}
				<LoadMore more={!!next} loading={more} onmore={loadMore} />
			{/if}
		</div>

		<aside class="panel card" aria-label="What you are told">
			<h2>What you are told</h2>
			{#if wants}
				{#each TOLD as kind (kind.key)}
					<label class="told">
						<span>{kind.label}</span>
						<input
							type="checkbox"
							class="toggle-switch"
							checked={wants[kind.key]}
							onchange={(e) => setWant(kind.key, e.currentTarget.checked)}
						/>
					</label>
				{/each}
			{/if}
			<a class="more" href="/settings#account">Email and more in Settings</a>
		</aside>
	</div>
</div>

<style>
	/* The list takes the left 820 of the 1280, the panel the right 420. */
	.layout {
		display: grid;
		grid-template-columns: minmax(0, 820px) 420px;
		gap: 40px;
		align-items: start;
	}

	.main {
		min-width: 0;
	}

	.page-head {
		align-items: center;
		margin-bottom: 10px;
	}

	.left {
		display: flex;
		align-items: center;
		gap: 18px;
		min-width: 0;
	}

	.group {
		margin-bottom: 10px;
	}

	h2 {
		margin-bottom: 10px;
		font-size: 0.875rem;
		font-weight: 600;
		color: var(--text-dim);
	}

	.notices {
		display: grid;
		gap: 10px;
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.notices li {
		position: relative;
		display: flex;
		align-items: center;
		touch-action: pan-y;
		background: var(--bg-elev);
		border: 1px solid var(--line);
		border-radius: 18px;
	}

	/* What was new when the page opened. */
	.notices li.unread {
		background: color-mix(in srgb, var(--accent) 10%, transparent);
		border-color: color-mix(in srgb, var(--accent) 30%, transparent);
	}

	.notices li.moving {
		z-index: 1;
		opacity: 0.85;
	}

	.notices li:not(.moving) {
		transition: translate 180ms var(--ease);
	}

	.notice {
		display: flex;
		flex: 1;
		align-items: center;
		gap: 12px;
		min-width: 0;
		padding: 10px 14px;
		border-radius: 18px;
		color: inherit;
		text-decoration: none;
	}

	.end {
		display: flex;
		flex: none;
		align-items: center;
		gap: 8px;
		padding-right: 14px;
	}

	.end .btn {
		min-height: 36px;
		min-width: 0;
	}

	/* The x: on hover or focus on a computer, in the row's corner. A phone
	   swipes the line away instead. */
	.remove {
		position: absolute;
		top: 4px;
		right: 4px;
		display: grid;
		place-items: center;
		width: 20px;
		height: 20px;
		border: 0;
		border-radius: 50%;
		background: var(--bg-float);
		color: var(--text-dim);
		cursor: pointer;
		opacity: 0;
		transition: opacity var(--fast) var(--ease);
	}

	.notices li:hover .remove,
	.notices li:focus-within .remove {
		opacity: 1;
	}

	.remove:hover {
		color: var(--text);
	}

	@media (hover: none) {
		.remove {
			display: none;
		}
	}

	.art {
		flex: none;
		display: grid;
		place-items: center;
		width: 40px;
		height: 40px;
		border-radius: 50%;
		background: var(--bg-elev-2);
		color: var(--text-dim);
		overflow: hidden;
	}

	/* A title's cover is a small portrait, not a circle. */
	.art.cover {
		height: 60px;
		border-radius: 6px;
	}

	.art img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	/* A badge is round artwork on its own: drawn whole, never cropped. */
	.art:has(.badge-art) {
		background: none;
	}

	.art .badge-art {
		object-fit: contain;
	}

	.words {
		display: flex;
		flex-direction: column;
		gap: 2px;
		flex: 1;
		min-width: 0;
	}

	.words strong {
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 1.25;
	}

	.detail {
		font-size: 0.8125rem;
		color: var(--text-dim);
	}

	time {
		font-size: 0.78125rem;
		line-height: 1.25;
	}

	/* The Monday note: the mascot, then the week's figures as a row of
	   small tiles and the title watched most. */
	.art.mark {
		background: color-mix(in srgb, var(--accent) 14%, var(--bg-elev-2));
	}

	.figures {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin-top: 6px;
	}

	.figure {
		padding: 4px 10px;
		border: 1px solid var(--line);
		border-radius: var(--radius-pill);
		background: var(--bg-elev-2);
		font-size: 0.78rem;
		color: var(--text-dim);
		font-variant-numeric: tabular-nums;
	}

	.figure b {
		color: var(--text);
		font-weight: 700;
	}

	.top {
		display: flex;
		align-items: center;
		gap: 8px;
		margin-top: 8px;
		font-size: 0.8rem;
		color: var(--text-dim);
		min-width: 0;
	}

	.top img {
		flex: none;
		width: 22px;
		height: 33px;
		border-radius: 4px;
		object-fit: cover;
	}

	.top b {
		color: var(--text);
		font-weight: 600;
	}

	/* What you are told: the same choices as Settings, beside the list. */
	.panel {
		display: flex;
		flex-direction: column;
		gap: 4px;
		margin-top: 66px;
		padding: 16px;
		border-radius: var(--radius);
	}

	.panel h2 {
		margin-bottom: 4px;
		font-size: 1rem;
		font-weight: 700;
		color: var(--text);
	}

	.told {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		padding: 7px 0;
		font-size: 0.875rem;
		font-weight: 500;
		cursor: pointer;
	}

	.more {
		margin-top: 4px;
		font-size: 0.8125rem;
		font-weight: 600;
		color: var(--accent);
		text-decoration: none;
	}

	.more:hover {
		text-decoration: underline;
	}

	@media (max-width: 1099px) {
		.layout {
			grid-template-columns: minmax(0, 1fr);
		}

		.panel {
			display: none;
		}
	}

	@media (max-width: 760px) {
		/* The phone's header already names the page. */
		.page-head h1 {
			display: none;
		}

		.page-head {
			flex-wrap: nowrap;
			margin-bottom: 14px;
		}

		.actions {
			gap: 14px;
		}

		/* Mark all read is a quiet link on a phone. */
		.btn.mark {
			min-width: 0;
			min-height: 36px;
			padding: 0;
			border: 0;
			background: none;
			color: var(--accent);
			font-size: 0.8125rem;
		}

		.btn.mark.ghost {
			color: var(--text-faint);
		}

		.btn.mark :global(.icon) {
			display: none;
		}

		.end .btn {
			padding: 0 16px;
		}

		/* A watch together's two answers go under the line. */
		.notices li.asks {
			flex-wrap: wrap;
		}

		.notices li.asks .end {
			flex-basis: 100%;
			padding: 0 14px 12px 66px;
		}
	}

	.recs {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 12px;
	}

	.rec {
		display: flex;
		gap: 14px;
		padding: 12px;
	}

	.poster {
		flex: none;
		width: 72px;
		aspect-ratio: 2 / 3;
		border-radius: var(--radius-sm);
		background: var(--bg-elev-2);
		overflow: hidden;
	}

	.poster img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.body {
		display: flex;
		flex-direction: column;
		gap: 4px;
		min-width: 0;
		flex: 1;
	}

	.name {
		font-weight: 650;
		color: inherit;
		text-decoration: none;
	}

	.from {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 0.8rem;
	}

	.note {
		margin: 2px 0;
		font-size: 0.86rem;
		color: var(--text-dim);
	}

	.answer {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
		margin-top: auto;
		padding-top: 6px;
	}
</style>
