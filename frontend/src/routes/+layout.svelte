<script lang="ts">
	import { backCloses } from '#lib/layers.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import '../app.css';
	import { goto, onNavigate } from '$app/navigation';
	import { navigating, page } from '$app/state';
	import AccountMenu from '#lib/components/AccountMenu.svelte';
	import PullToRefresh from '#lib/components/PullToRefresh.svelte';
	import CommandPalette from '#lib/components/CommandPalette.svelte';
	import ContextMenu from '#lib/components/ContextMenu.svelte';
	import Logo from '#lib/components/Logo.svelte';
	import { NAME, applyBrand } from '#lib/brand';
	import Spinner from '#lib/components/Spinner.svelte';
	import Toasts from '#lib/components/Toasts.svelte';
	import BadgeCard from '#lib/components/BadgeCard.svelte';
	import UpdateBanner from '#lib/components/UpdateBanner.svelte';
	import InstallGuide from '#lib/components/InstallGuide.svelte';
	import { install } from '#lib/install.svelte';
	import ConfirmEmail from '#lib/components/ConfirmEmail.svelte';
	import WhenWatched from '#lib/components/WhenWatched.svelte';
	import PeoplePicker from '#lib/components/PeoplePicker.svelte';
	import { showCutOffText } from '#lib/cutoff';
	import { showFrom } from '#lib/menu.svelte';
	import { inbox } from '#lib/inbox.svelte';
	import { bookshelf } from '#lib/bookshelf.svelte';
	import { reachable } from '#lib/people.svelte';
	import { offline } from '#lib/offline.svelte';
	import { keepSubscribed } from '#lib/push';
	import SignInSheet from '#lib/components/SignInSheet.svelte';
	import SiteFooter from '#lib/components/SiteFooter.svelte';
	import { isOpen } from '#lib/open-pages';
	import { isIPad, paletteKey } from '#lib/platform';
	import { api } from '#lib/api';
	import { session } from '#lib/session.svelte';
	import { MAX_TABS, NAV_PAGES, settings } from '#lib/settings.svelte';
	import type { IconName } from '#lib/components/Icon.svelte';
	import { untrack, type Snippet } from 'svelte';

	// The browser offers installing once, early: caught here, offered later.
	install.start();

	applyBrand();

	let { children }: { children: Snippet } = $props();

	// Their own screens, without the bar: signing in or up, and the links that
	// come by email.
	const AUTH = ['/login', '/signup', '/join', '/reset', '/verify'];
	const isAuthScreen = (path: string) => AUTH.some((p) => path.startsWith(p));
	/** A reset or confirmation link may be for someone else, so being signed in does not skip it. */
	const isReset = (path: string) => path.startsWith('/reset') || path.startsWith('/verify');

	// Drawn at once for someone this browser remembers; the server's answer
	// follows either way.
	let checked = $state(session.ready);
	void session.refresh().then(() => (checked = true));
	// A visitor's front page came with its heading under the mark: that
	// stays until the page under it is drawn, which takes the heading over.
	const splash = document.getElementById('splash');
	// The server's copy of the page, for readers without scripts: the app
	// draws the page itself from here.
	document.getElementById('prerender')?.remove();
	// A title's page came with its backdrop under the mark: the page lets it
	// go once its own is drawn (`lib/held.ts`), and this is only in case it
	// never is.
	const heldByTitle = !!splash?.classList.contains('title');
	if (!splash?.classList.contains('front') && !heldByTitle) splash?.remove();
	$effect(() => {
		if (!checked) return;
		if (!heldByTitle) splash?.remove();
		else setTimeout(() => splash?.remove(), 8000);
	});
	const shortcut = paletteKey(navigator.platform);
	let palette: CommandPalette | undefined = $state();

	$effect(() => {
		settings.apply();
	});

	$effect(() => showCutOffText());

	$effect(() => {
		if (session.authenticated) void offline.register();
	});

	// This browser's notifications, sent back once a session is known, in case
	// the server let them go.
	$effect(() => {
		if (session.authenticated) void keepSubscribed(session.status?.username ?? null);
	});

	// An iPad says it is one: its Safari names itself a Mac.
	$effect(() => {
		if (session.authenticated && isIPad(navigator.platform, navigator.maxTouchPoints))
			void api.setDeviceForm('tablet').catch(() => {});
	});

	// The bell's number, kept fresh while signed in.
	$effect(() => {
		if (session.authenticated) void bookshelf.refresh();
		if (session.authenticated) return inbox.watch();
	});

	// Whether there is anyone to recommend to, so a button with nobody behind it is not drawn.
	$effect(() => {
		if (!session.authenticated) return;
		reachable.check('recommend');
		reachable.check('together');
	});

	// Preferences live on the server, so they load once there is a session.
	$effect(() => {
		if (session.authenticated && !settings.loaded) void settings.load();
	});

	// Route guard. Re-runs on every navigation because `page.url` is reactive.
	$effect(() => {
		if (!session.ready) return;
		const path = page.url.pathname;
		const auth = isAuthScreen(path);

		// Signing in navigates on its own as well; whichever navigation loses
		// is aborted, which is expected and not an error. A new instance has
		// no front page to show: it needs its owner first.
		if (session.needsSetup && !path.startsWith('/login')) {
			goto('/login', { replaceState: true }).catch(() => {});
		} else if (!session.authenticated && !auth && !isOpen(path) && page.route.id) {
			// No route means no page: the not-found page shows, not sign-in.
			goto(`/login?next=${encodeURIComponent(path + page.url.search)}`, {
				replaceState: true
			}).catch(() => {});
		} else if (session.authenticated && session.confirmed && auth && !isReset(path)) {
			// Only on the server's word: a remembered account whose session
			// ran out was sent to Home and straight back here, under the
			// hands of whoever was already typing a password.
			const next = page.url.searchParams.get('next') ?? '';
			// Only a path on this site; never somewhere a link chose for you.
			const local = next.startsWith('/') && !next.startsWith('//') ? next : '';
			goto(local || settings.current.landingPage || '/', { replaceState: true }).catch(() => {});
		}
	});

	onNavigate((navigation) => {
		// SvelteKit writes the new address, waits for this hook, and only then
		// draws the page, without asking whether a newer navigation finished in
		// the meantime. Back pressed while a title was still opening came back
		// first (a step within the library waits for nothing here), and the
		// title was then drawn over the library under the library's address.
		// Such a navigation ends aborted: draw what the address says.
		navigation.complete.catch(() => {
			if (page.url.pathname === location.pathname) return;
			void goto(location.pathname + location.search + location.hash, {
				replace: true,
				reset: false
			}).catch(() => {});
		});

		if (!document.startViewTransition) return;
		// A step on the same page (a filter, a menu opening) is not a new page.
		if (navigation.from?.url.pathname === navigation.to?.url.pathname) return;

		// Into a shelf the bookcase zooms in on it; out of one it zooms back
		// out (app.css). Every other page crossfades.
		const shelf = /^\/shelves\/\d+$/;
		const from = navigation.from?.url.pathname ?? '';
		const to = navigation.to?.url.pathname ?? '';
		const zoom =
			from === '/shelves' && shelf.test(to)
				? 'in'
				: shelf.test(from) && to === '/shelves'
					? 'out'
					: '';

		return new Promise((resolve) => {
			// A page that draws no frames (in the background, or busy) would
			// never start the transition, and the navigation would wait on it.
			if (document.hidden) return resolve();
			const fallback = setTimeout(resolve, 600);
			const root = document.documentElement;
			if (zoom) root.dataset.zoom = zoom;
			else delete root.dataset.zoom;
			try {
				held = true;
				const transition = document.startViewTransition(async () => {
					clearTimeout(fallback);
					resolve();
					// Interrupted navigations reject here too, and nothing else
					// would catch it.
					// Never longer than a moment: a frozen picture covers the page.
					await Promise.race([
						navigation.complete.catch(() => {}),
						new Promise((r) => setTimeout(r, 1000))
					]);
				});
				// Interrupting one navigation with another rejects these; that is
				// normal and must not surface as an uncaught error.
				transition.finished
					.catch(() => {})
					.finally(() => {
						if (root.dataset.zoom === zoom) delete root.dataset.zoom;
					});
				// The capsules leave once the new page is being drawn (see `held`).
				transition.ready.catch(() => {}).finally(release);
			} catch {
				release();
				resolve();
			}
		});
	});

	type Page = (typeof NAV_PAGES)[number];

	/** Pages in the order chosen in Settings; anything new goes at the end. */
	const ordered = $derived.by(() => {
		const order = settings.current.navOrder;
		const known = order
			.map((href) => NAV_PAGES.find((p) => p.href === href))
			.filter((p): p is Page => !!p);
		return [...known, ...NAV_PAGES.filter((p) => !order.includes(p.href))];
	});

	/** Signed out, the bar offers what can be read without an account. */
	const GUEST: Page[] = [
		{ href: '/search', label: 'Search', icon: 'search', fixed: true },
		{ href: '/calendar', label: 'Airing', icon: 'calendar', fixed: true }
	];

	/** A visitor's tab bar on a phone: what they may open, nothing of their own. */
	const GUEST_TABS: Page[] = [
		{ href: '/', label: 'Home', icon: 'home', fixed: true },
		...GUEST,
		{ href: '/about', label: 'About', icon: 'info', fixed: true }
	];

	const nav = $derived(
		session.authenticated
			? ordered.filter((p) => p.fixed || !settings.current.navHidden.includes(p.href))
			: GUEST
	);

	/* The sections that fit across the bar; the rest go under its More, so a
	   narrow window never scrolls the bar or cuts a name in half. Each link's
	   width is kept from when it last showed, since a folded one has none. */
	let barEl = $state<HTMLElement>();
	let linksEl = $state<HTMLElement>();
	let fit = $state(Infinity);
	const widths: Record<string, number> = {};
	/** The More button and the gap before it. */
	const MORE_W = 80;
	const LINK_GAP = 2;

	function measure() {
		const bar = barEl;
		const links = linksEl;
		if (!bar || !links || !links.offsetParent) return;
		for (const a of links.querySelectorAll<HTMLElement>('a[data-href]')) {
			if (a.offsetWidth) widths[a.dataset.href ?? ''] = a.offsetWidth;
		}
		// Everything on the bar but the sections, which the sections must leave room for.
		const others = bar.offsetWidth - links.offsetWidth;
		const room = document.documentElement.clientWidth - 28 - others;
		const each = nav.map((l) => (widths[l.href] ?? 90) + LINK_GAP);
		if (each.reduce((a, b) => a + b, 0) <= room) {
			fit = Infinity;
			return;
		}
		let used = 0;
		let n = 0;
		for (const w of each) {
			if (used + w > room - MORE_W) break;
			used += w;
			n++;
		}
		fit = n;
	}

	/* Where you are is one capsule that travels between the sections, not a
	   background each link wears in turn: a background can only appear and
	   disappear, and the page transition moving a whole link made its name
	   jump with it. It stands under the current link, or under More when the
	   page is folded away there. */
	let glider = $state({ x: 0, w: 0, on: false });
	/** Off until it has stood somewhere, so it never slides in from the corner. */
	let glides = $state(false);
	/** The phone's tabs are equal columns: which one, of how many. */
	let tabGlide = $state({ at: -1, of: 1 });
	/* A page transition holds the screen still from the click until the new
	   page is ready to draw. A capsule that set off at the click spent the
	   first half of its slide behind that still picture and then appeared
	   halfway across, which read as a hop. So both wait for the transition
	   to start drawing and travel their whole way in view. */
	let held = false;

	function release() {
		if (!held) return;
		held = false;
		place();
	}

	function place() {
		if (held) return;
		tabGlide = tabWant;
		const at = linksEl?.querySelector<HTMLElement>('a.active:not(.folded), .folded-more.active');
		if (!at || !at.offsetWidth) {
			if (glider.on) glider = { ...glider, on: false };
			return;
		}
		// Coming back from nowhere it appears in place; only a move slides.
		if (!glider.on) glides = false;
		if (glider.on && glider.x === at.offsetLeft && glider.w === at.offsetWidth) return;
		glider = { x: at.offsetLeft, w: at.offsetWidth, on: true };
	}

	$effect(() => {
		void current;
		void fit;
		void nav.length;
		void session.authenticated;
		void tabWant;
		untrack(place);
	});

	$effect(() => {
		if (!glider.on || glides) return;
		const frame = requestAnimationFrame(() => (glides = true));
		return () => cancelAnimationFrame(frame);
	});

	$effect(() => {
		void nav.length;
		// Everything shows first, so each link's width is known.
		fit = Infinity;
		const again = () => {
			measure();
			place();
		};
		const frame = requestAnimationFrame(again);
		void document.fonts?.ready.then(again);
		addEventListener('resize', again);
		return () => {
			cancelAnimationFrame(frame);
			removeEventListener('resize', again);
		};
	});

	const folded = $derived(nav.slice(fit));

	function openFolded(e: MouseEvent) {
		showFrom(
			e.currentTarget as HTMLElement,
			{
				items: () =>
					folded.map((l) => ({
						label: l.label,
						icon: l.icon as IconName,
						checked: isActive(l.href),
						run: () => void goto(l.href)
					}))
			},
			e
		);
	}

	/** What fits across a phone; everything else lives under More. */
	const tabs = $derived(
		ordered.filter((p) => settings.current.navTabs.includes(p.href)).slice(0, MAX_TABS)
	);
	const more = $derived([
		...ordered.filter((p) => !tabs.includes(p)),
		{ href: '/people', label: 'People', icon: 'users' },
		{ href: '/import', label: 'Import & export', icon: 'upload' },
		{ href: '/whats-new', label: "What's new", icon: 'sparkle' },
		// Only an administrator can do anything there, so only they see it.
		...(session.status?.is_admin
			? [{ href: '/admin', label: 'Administration', icon: 'shield' }]
			: []),
		{ href: '/about', label: 'About', icon: 'info' }
	]);

	let moreOpen = $state(false);
	backCloses(
		() => moreOpen,
		() => (moreOpen = false)
	);
	const inMore = $derived(more.some((p) => isActive(p.href)));
	const tabWant = $derived(
		session.authenticated
			? {
					at: moreOpen || inMore ? tabs.length : tabs.findIndex((l) => isActive(l.href)),
					of: tabs.length + 1
				}
			: { at: GUEST_TABS.findIndex((l) => isActive(l.href)), of: GUEST_TABS.length }
	);

	const current = $derived(page.url.pathname);

	// Navigating anywhere closes the More sheet.
	$effect(() => {
		void current;
		moreOpen = false;
	});
	const isActive = (href: string) =>
		href === '/'
			? current === '/'
			: current.startsWith(href) ||
				// The Bookshelf is the Library's other half, switched to on its page.
				(href === '/library' && current.startsWith('/bookshelf'));

	/** Escape closes the More sheet, like every other sheet and dialog. */
	function closeMore(event: KeyboardEvent) {
		if (event.key === 'Escape' && moreOpen) moreOpen = false;
	}
	const showChrome = $derived(!isAuthScreen(current));
	// The rating deck fills the screen; a footer under it would let the deck
	// scroll away beneath the bar mid-swipe.
	const showFooter = $derived(showChrome && current !== '/rate');
	/** Where signing in from the bar comes back to. */
	const back = $derived(
		current === '/' ? '' : `?next=${encodeURIComponent(current + page.url.search)}`
	);

	const version = $derived(session.status?.version ?? '');
	const updated = $derived(
		!!version && settings.loaded && settings.current.lastSeenVersion !== version
	);
</script>

<svelte:window onkeydown={closeMore} />

<!-- A page that takes a moment to come says so, along the top edge. -->
<!-- The phone's tabs are equal columns, so their capsule needs no measuring:
     it is one column wide and moved by whole columns. -->
{#snippet tabGlider()}
	<span
		class="tab-glider"
		class:on={tabGlide.at >= 0}
		style:--at={Math.max(tabGlide.at, 0)}
		style:--of={tabGlide.of}
		aria-hidden="true"
	></span>
{/snippet}

{#if navigating.to}<div class="progress" aria-hidden="true"></div>{/if}

{#if !checked}
	<!-- Nothing over a front page that is already showing its heading. -->
	{#if !splash?.isConnected}<div class="boot"><Spinner label="Starting {NAME}" /></div>{/if}
{:else}
	{#if showChrome}
		<a class="skip btn primary" href="#main">Skip to content</a>
		<header class="bar" class:visitor={!session.authenticated} bind:this={barEl}>
			<a class="brand hit" href="/" aria-label="{NAME}, home">
				<Logo size={28} word />
			</a>

			<nav class="links" aria-label="Sections" bind:this={linksEl}>
				<span
					class="glider"
					class:on={glider.on}
					class:glides
					style:--x="{glider.x}px"
					style:--w="{glider.w}px"
					aria-hidden="true"
				></span>
				{#each nav as link, i (link.href)}
					<a
						href={link.href}
						data-href={link.href}
						class:folded={i >= fit}
						class:active={isActive(link.href)}
						aria-current={isActive(link.href) ? 'page' : undefined}
					>
						{link.label}
						{#if link.href === '/settings' && updated}<i class="dot" aria-label="Updated"></i>{/if}
					</a>
				{/each}
				{#if folded.length}
					<button
						class="folded-more"
						class:active={folded.some((l) => isActive(l.href))}
						aria-label="More sections"
						onclick={openFolded}
					>
						More <Icon name="chevron-down" size={14} />
						{#if updated && folded.some((l) => l.href === '/settings')}<i
								class="dot"
								aria-hidden="true"
							></i>{/if}
					</button>
				{/if}
			</nav>

			<div class="right">
				{#if !session.authenticated}
					<a class="btn ghost guest" href="/login{back}">Sign in</a>
					<a class="btn primary guest" href="/signup{back}">Sign up</a>
				{:else}
					{#if session.status && !session.status.tmdb_configured}
						<a class="pill warn" href="/about">Metadata not connected</a>
					{/if}
					<button
						class="find"
						onclick={() => palette?.show()}
						aria-label="Search and commands, {shortcut}"
						title="Search and commands ({shortcut})"
					>
						<Icon name="search" size={19} />
						<kbd>{shortcut}</kbd>
					</button>
					<a
						class="find bell"
						class:active={isActive('/notifications')}
						href="/notifications"
						aria-label={inbox.unread ? `Notifications, ${inbox.unread} new` : 'Notifications'}
						title="Notifications"
					>
						<Icon name="bell" size={19} />
						{#if inbox.unread}
							<span class="count" aria-hidden="true">{inbox.unread > 9 ? '9+' : inbox.unread}</span>
						{/if}
					</a>
					<AccountMenu />
				{/if}
			</div>
		</header>
	{/if}

	<main id="main" tabindex="-1" class:with-chrome={showChrome}>
		{@render children()}
	</main>
	{#if showChrome}<ConfirmEmail />{/if}

	{#if showChrome && !session.authenticated}
		<nav class="tabs" aria-label="Sections">
			{@render tabGlider()}
			{#each GUEST_TABS as link (link.href)}
				<a href={link.href} class:active={isActive(link.href)}>
					<Icon name={link.icon as IconName} size={22} filled={isActive(link.href)} />
					<small>{link.label}</small>
				</a>
			{/each}
		</nav>
	{:else if showChrome}
		<nav class="tabs" aria-label="Sections">
			{@render tabGlider()}
			{#each tabs as link (link.href)}
				<a href={link.href} class:active={isActive(link.href)}>
					<Icon name={link.icon as IconName} size={22} filled={isActive(link.href)} />
					<small>{link.label}</small>
					{#if link.href === '/settings' && updated}<i class="dot" aria-hidden="true"></i>{/if}
				</a>
			{/each}
			<button
				class="more-tab"
				class:active={inMore || moreOpen}
				aria-expanded={moreOpen}
				aria-haspopup="menu"
				onclick={() => (moreOpen = !moreOpen)}
			>
				<Icon name="more" size={22} />
				<small>More</small>
				{#if updated && !tabs.some((t) => t.href === '/settings')}
					<i class="dot" aria-hidden="true"></i>
				{/if}
			</button>
		</nav>

		{#if moreOpen}
			<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
			<div class="more-scrim" onclick={() => (moreOpen = false)}></div>
			<div class="more-sheet" role="menu" aria-label="More">
				{#each more as link (link.href)}
					<a
						href={link.href}
						role="menuitem"
						class:active={isActive(link.href)}
						onclick={() => (moreOpen = false)}
					>
						<Icon name={link.icon as IconName} size={19} />
						<span>{link.label}</span>
						{#if link.href === '/settings' && updated}<i class="dot inline" aria-hidden="true"
							></i>{/if}
					</a>
				{/each}
			</div>
		{/if}
	{/if}
	{#if showFooter}
		<SiteFooter />
	{/if}
{/if}

<SignInSheet />

{#if session.authenticated}
	<PullToRefresh />
	<CommandPalette bind:this={palette} />
	<UpdateBanner />
	<InstallGuide />
	<PeoplePicker />
{/if}
<!-- A visitor's + and its "when" question too: signing in comes after the choice. -->
<WhenWatched />
<ContextMenu />

<Toasts />
{#if session.authenticated}<BadgeCard />{/if}

<style>
	/* For the keyboard: hidden until Tab reaches it, first on every page. */
	.skip {
		position: fixed;
		top: 12px;
		left: 12px;
		z-index: 200;
		translate: 0 -200%;
	}

	.skip:focus-visible {
		translate: 0 0;
	}

	main:focus {
		outline: none;
	}

	.boot {
		min-height: 100dvh;
		display: grid;
		place-items: center;
	}

	/* Nothing for a page that opens at once: it waits a moment, then creeps
	   most of the way and holds until the page is there. */
	.progress {
		position: fixed;
		inset: 0 0 auto;
		z-index: 300;
		height: 2px;
		background: var(--accent);
		transform-origin: left;
		animation: progress 8s cubic-bezier(0.1, 0.7, 0.1, 1) 180ms both;
		pointer-events: none;
	}

	@keyframes progress {
		from {
			transform: scaleX(0);
		}
		to {
			transform: scaleX(0.9);
		}
	}

	/* The bar is a capsule floating over the page: the logo, the sections,
	   search and you, and nothing else. */
	.bar {
		position: fixed;
		inset: 14px 0 auto;
		width: max-content;
		max-width: calc(100% - 28px);
		height: 58px;
		margin-inline: auto;
		z-index: 40;
		display: flex;
		align-items: center;
		gap: 14px;
		/* The account button (36px) ends the capsule as far from its right
		   edge as from its top and bottom, so it sits in the round end. */
		padding: 0 10px 0 18px;
		border: 1px solid var(--line);
		border-radius: var(--radius-pill);
		background: var(--bg-bar);
		backdrop-filter: var(--frost);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-3);
		/* On its own compositor layer, so it does not repaint with the content
		   scrolling underneath it. */
		isolation: isolate;
		backface-visibility: hidden;
		transform: translateZ(0);
		contain: layout style;
	}

	.brand {
		flex: none;
		display: flex;
	}

	/* Signed out, the bar spans the page: the logo at the left, signing in at
	   the right and the open sections between them. */
	.bar.visitor {
		width: min(1200px, calc(100% - 28px));
		padding-left: 22px;
	}

	.bar.visitor .links {
		flex: 1;
		justify-content: center;
	}

	.bar.visitor .right {
		margin-left: auto;
	}

	/* Eight pages and the account button do not fit every laptop. The links
	   give way (scrolling sideways at worst); search and the account never do. */
	.links {
		position: relative;
		display: flex;
		align-items: center;
		gap: 2px;
		min-width: 0;
		overflow-x: auto;
		scrollbar-width: none;
	}

	/* Where you are: a raised capsule under the page's name, which slides to
	   the next one. `--x` and `--w` are the current link's, from `place`. */
	.glider {
		position: absolute;
		inset-block: 0;
		left: 0;
		width: var(--w);
		height: 40px;
		margin-block: auto;
		border-radius: var(--radius-pill);
		background: var(--seg-on);
		box-shadow:
			0 1px 4px rgba(0, 0, 0, 0.2),
			inset 0 1px 0 var(--shine);
		translate: var(--x) 0;
		opacity: 0;
		pointer-events: none;
	}

	.glider.on {
		opacity: 1;
	}

	@media (prefers-reduced-motion: no-preference) {
		.glider.glides {
			transition:
				translate 420ms var(--glide),
				width 420ms var(--glide),
				opacity 180ms var(--ease);
		}
	}

	.links::-webkit-scrollbar {
		display: none;
	}

	.links a {
		position: relative;
		z-index: 1;
		flex: none;
		display: flex;
		align-items: center;
		height: 40px;
		padding: 0 16px;
		border-radius: var(--radius-pill);
		font-size: 0.9rem;
		font-weight: 600;
		color: var(--text-dim);
		transition:
			background var(--fast) var(--ease),
			color var(--fast) var(--ease);
	}

	.links a.folded {
		display: none;
	}

	.folded-more {
		position: relative;
		z-index: 1;
		flex: none;
		display: flex;
		align-items: center;
		gap: 4px;
		height: 40px;
		padding: 0 14px;
		border: 0;
		border-radius: var(--radius-pill);
		background: transparent;
		color: var(--text-dim);
		font: inherit;
		font-size: 0.9rem;
		font-weight: 600;
		cursor: pointer;
	}

	.folded-more:hover {
		color: var(--text);
		background: color-mix(in srgb, var(--bg-hover) 55%, transparent);
	}

	.links a:hover {
		color: var(--text);
		background: color-mix(in srgb, var(--bg-hover) 55%, transparent);
	}

	/* The current one stands on the capsule, which is its background. */
	.links a.active,
	.links a.active:hover,
	.folded-more.active,
	.folded-more.active:hover {
		color: var(--text);
		background: transparent;
	}

	.links a:active {
		transform: scale(0.96);
	}

	.dot {
		position: absolute;
		top: 6px;
		right: 6px;
		width: 7px;
		height: 7px;
		border-radius: 50%;
		background: var(--accent);
	}

	.right {
		min-width: 0;
		margin-left: 6px;
		flex: 0 1 auto;
		display: flex;
		align-items: center;
		gap: 8px;
	}

	/* Search is a round button, as it is in a phone's toolbar. Where there is
	   a keyboard and room, its shortcut sits beside the glass. */
	.find {
		flex: none;
		display: grid;
		place-items: center;
		width: 42px;
		height: 42px;
		padding: 0;
		border: 0;
		border-radius: 50%;
		background: var(--bg-elev-2);
		color: var(--text);
		cursor: pointer;
		transition: background var(--fast) var(--ease);
	}

	.find:hover {
		background: var(--bg-hover);
	}

	/* The bell is the same round button, always round, with its number on its shoulder. */
	.bell {
		position: relative;
		color: var(--text);
	}

	.bell.active {
		color: var(--accent);
	}

	.count {
		position: absolute;
		top: -3px;
		right: -3px;
		min-width: 18px;
		height: 18px;
		padding: 0 5px;
		border-radius: var(--radius-pill);
		background: var(--accent);
		color: var(--accent-ink);
		font-size: 0.66rem;
		font-weight: 700;
		line-height: 18px;
		text-align: center;
		box-shadow: 0 0 0 2px var(--bg-bar);
	}

	kbd {
		display: none;
		padding: 2px 7px;
		border-radius: var(--radius-pill);
		border: 1px solid var(--line);
		background: var(--bg-elev);
		color: var(--text-dim);
		font-family: var(--font-mono);
		font-size: 0.68rem;
	}

	@media (hover: hover) and (pointer: fine) and (min-width: 1101px) {
		.find {
			display: flex;
			align-items: center;
			gap: 8px;
			width: auto;
			padding: 0 8px 0 12px;
			border-radius: var(--radius-pill);
		}

		kbd {
			display: inline-block;
		}

		.bell {
			display: grid;
			width: 42px;
			padding: 0;
			border-radius: 50%;
		}
	}

	/* Search and the account never give way, so a phone can always reach them. */
	.pill.warn {
		display: block;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		border-color: color-mix(in srgb, var(--warn) 45%, transparent);
		color: var(--warn);
	}

	.tabs {
		display: none;
	}

	.guest {
		flex: none;
		height: 38px;
		padding: 0 16px;
		border-radius: var(--radius-pill);
	}

	/* The footer: a small matte capsule, centred under the page. */
	/* The page fills the window, so on a short page the credits sit at the
	   foot of the column rather than halfway up the screen. */
	:global(body:has(main.with-chrome)) {
		display: flex;
		flex-direction: column;
		min-height: 100dvh;
	}

	main.with-chrome {
		flex: 1 0 auto;
	}

	/* Under 360 across (the narrowest phones, or a larger one zoomed in) the
	   name no longer fits beside search, the bell and you, or beside Sign in
	   and Sign up: the last button was cut off. The mascot stands for it. */
	@media (max-width: 359px) {
		.brand :global(.word) {
			display: none;
		}
	}

	@media (max-width: 1100px) {
		.links a {
			padding: 0 11px;
		}
	}

	@media (max-width: 760px) {
		.links {
			display: none;
		}

		/* The name fits beside search, the bell and you down to 360px, but
		   not beside a warning as well: then the mascot stands for it. */
		.bar:has(.right .warn) .brand :global(.word) {
			display: none;
		}

		/* On a phone the capsule spans the screen: the logo at one end, search
		   and you at the other. */
		.bar,
		.bar.visitor {
			inset: 10px 10px auto;
			width: auto;
			max-width: none;
			height: 54px;
			margin: 0;
			padding-right: 8px;
			justify-content: space-between;
		}

		main.with-chrome {
			padding-bottom: calc(92px + env(safe-area-inset-bottom));
		}

		/* The tab bar floats as a capsule above the bottom edge. */
		.tabs {
			position: fixed;
			inset: auto 12px calc(10px + env(safe-area-inset-bottom));
			z-index: 40;
			display: grid;
			grid-auto-flow: column;
			grid-auto-columns: 1fr;
			overflow: hidden;
			border: 1px solid var(--line);
			border-radius: 30px;
			background: var(--bg-bar);
			backdrop-filter: var(--frost);
			box-shadow:
				inset 0 1px 0 var(--shine),
				var(--shadow-3);
			backface-visibility: hidden;
			transform: translateZ(0);
			contain: layout style;
		}

		/* The same capsule as the bar's, behind the tab you are on. */
		.tab-glider {
			position: absolute;
			inset-block: 5px;
			left: 0;
			width: calc(100% / var(--of));
			padding-inline: 5px;
			translate: calc(var(--at) * 100%) 0;
			opacity: 0;
			pointer-events: none;
		}

		.tab-glider::before {
			content: '';
			display: block;
			height: 100%;
			border-radius: 24px;
			background: color-mix(in srgb, var(--seg-on) 60%, transparent);
			box-shadow: inset 0 1px 0 var(--shine);
		}

		.tab-glider.on {
			opacity: 1;
		}

		@media (prefers-reduced-motion: no-preference) {
			.tab-glider {
				transition:
					translate 420ms var(--glide),
					opacity 180ms var(--ease);
			}
		}

		.tabs a,
		.more-tab {
			position: relative;
			z-index: 1;
			display: flex;
			flex-direction: column;
			align-items: center;
			gap: 3px;
			padding: 9px 0 8px;
			border: 0;
			background: none;
			color: var(--text-faint);
			cursor: pointer;
		}

		.tabs a.active,
		.tabs .more-tab.active {
			color: var(--text);
		}

		.tabs a.active :global(svg) {
			color: var(--accent);
		}

		.tabs small {
			font-size: 0.66rem;
			font-weight: 600;
		}

		.tabs .dot {
			top: 6px;
			right: calc(50% - 18px);
		}

		.more-scrim {
			position: fixed;
			inset: 0;
			z-index: 38;
			background: var(--scrim);
		}

		.more-sheet {
			overflow-wrap: normal;
			position: fixed;
			z-index: 39;
			left: 12px;
			right: 12px;
			bottom: calc(80px + env(safe-area-inset-bottom));
			display: grid;
			grid-template-columns: 1fr 1fr;
			gap: 6px;
			padding: 10px;
			border-radius: var(--radius-lg);
			background: var(--bg-float);
			border: 1px solid var(--line);
			box-shadow:
				inset 0 1px 0 var(--shine),
				var(--shadow-3);
			transform-origin: bottom center;
			animation: pop 180ms var(--spring) backwards;
		}

		.more-sheet a {
			position: relative;
			display: flex;
			align-items: center;
			gap: 11px;
			padding: 13px 14px;
			border-radius: var(--radius-sm);
			background: var(--bg-elev-2);
			color: var(--text-dim);
			font-size: 0.88rem;
			font-weight: 600;
		}

		.more-sheet a.active {
			color: var(--text);
			background: var(--seg-on);
		}

		.more-sheet a.active :global(svg) {
			color: var(--accent);
		}

		.dot.inline {
			position: static;
			margin-left: auto;
		}
	}

	/* A touch screen blurs less (app.css, --frost), so text scrolling under
	   the bar and the tabs read through them: their fill is nearer solid
	   there. Last, so it wins over each one's own fill. */
	@media (pointer: coarse) {
		.bar,
		.tabs {
			background: color-mix(in srgb, var(--bg-bar) 45%, var(--bg-float));
		}
	}
</style>
