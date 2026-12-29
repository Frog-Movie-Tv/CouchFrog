<script lang="ts">
	import { MediaQuery } from 'svelte/reactivity';
	import { BRAND, NAME, REPOSITORY, TONE, WORDMARK, pageTitle, wordParts } from '#lib/brand';
	import Icon from '#lib/components/Icon.svelte';
	import PhoneHead from '#lib/components/PhoneHead.svelte';
	import { offline } from '#lib/offline.svelte';
	import { session } from '#lib/session.svelte';

	// The running release's name comes from the release notes, as What's new
	// reads them, so it is never one release behind.
	let codenames = $state<Record<string, string>>({});
	$effect(() => {
		void fetch('/changelog.json')
			.then((r) => (r.ok ? r.json() : []))
			.then((releases: { version: string; codename: string }[]) => {
				codenames = Object.fromEntries(releases.map((r) => [r.version, r.codename]));
			})
			.catch(() => {});
	});
	const links = $derived(session.status?.links);
	const codename = $derived(codenames[session.status?.version ?? ''] ?? '');

	const authors = [
		{
			name: 'Mihai Constantin',
			role: 'Design and development',
			href: 'https://github.com/MihCons'
		},
		{
			name: 'Zjef Schaeken',
			role: 'Design and development',
			href: 'https://github.com/zschaeken'
		}
	];

	const credits = [
		{
			name: 'TMDB',
			role: 'Films, shows, artwork and episode data',
			href: 'https://www.themoviedb.org'
		},
		{ name: 'Phosphor', role: 'Icons, MIT', href: 'https://phosphoricons.com' },
		{
			name: 'Inter',
			role: 'Interface type, SIL Open Font Licence',
			href: 'https://rsms.me/inter/'
		},
		{
			name: 'Outfit',
			role: 'Display type, SIL Open Font Licence',
			href: 'https://github.com/Outfitio/Outfit-Fonts'
		},
		{
			name: WORDMARK.family,
			role: 'The wordmark, SIL Open Font Licence',
			href: `https://fontsource.org/fonts/${WORDMARK.id === 'bricolage' ? 'bricolage-grotesque' : WORDMARK.id}`
		},
		{
			name: 'Newsreader',
			role: 'Serif option, SIL Open Font Licence',
			href: 'https://github.com/productiontype/Newsreader'
		},
		{
			name: 'League Gothic',
			role: 'Titles on Home, SIL Open Font Licence',
			href: 'https://github.com/theleagueof/league-gothic'
		},
		{
			name: 'JetBrains Mono',
			role: 'Monospace, SIL Open Font Licence',
			href: 'https://www.jetbrains.com/lp/mono/'
		},
		{ name: 'Svelte', role: 'Interface framework, MIT', href: 'https://svelte.dev' },
		{ name: 'Axum', role: 'HTTP server, MIT', href: 'https://github.com/tokio-rs/axum' },
		{ name: 'SQLx', role: 'Database access, MIT', href: 'https://github.com/launchbadge/sqlx' },
		{ name: 'SQLite', role: 'Storage, public domain', href: 'https://sqlite.org' },
		{
			name: 'fflate',
			role: 'Reading ZIP exports, MIT',
			href: 'https://github.com/101arrowz/fflate'
		}
	];

	/** The name as the logo writes it: its second half in the brand's tint. */
	const [first, second] = wordParts(NAME);

	/** Who made it and who tried it first, one row each. */
	const people = [
		...authors.map((a) => ({ ...a })),
		{ name: 'Daan Vangompel', role: 'Playtesting', href: '' }
	];
	const initials = (name: string) =>
		name
			.split(' ')
			.map((w) => w[0])
			.slice(0, 2)
			.join('');

	/** Built with: the first few, the rest one press away. */
	const FEW = 6;
	let allCredits = $state(false);
	const shownCredits = $derived(allCredits ? credits : credits.slice(0, FEW));

	/* A phone lists the page's parts as rows that open in place; a computer
	   shows them all, so there a part's name is only a heading. A link to
	   `#credits` (the footer's old notice, other sites) opens Data. */
	const phone = new MediaQuery('(max-width: 760px)');
	let open = $state<string | null>(location.hash === '#credits' ? 'data' : null);
	const shut = (id: string) => phone.current && open !== id;
</script>

<svelte:head>
	<title>{pageTitle('About')}</title>
</svelte:head>

{#snippet heading(id: string, title: string)}
	<h2>
		{#if phone.current}
			<button
				class="toggle"
				aria-expanded={open === id}
				aria-controls="about-{id}"
				onclick={() => (open = open === id ? null : id)}
			>
				<span>{title}</span>
				<Icon name="chevron-right" size={16} />
			</button>
		{:else}
			{title}
		{/if}
	</h2>
{/snippet}

<div class="page about">
	<PhoneHead title="About" back="/" />

	<div class="main">
		<header class="head">
			<h1 class="wordmark">
				{first}{#if second}<span class:frog={TONE === 'two'}>{second}</span>{/if}
			</h1>
		</header>

		<p class="lede">
			{BRAND.tagline} Free, open source, with no ads and no trackers. What you keep is yours, and others
			see only what you choose to show.
		</p>

		<section class="places-block">
			<h2>Status and developers</h2>
			<ul class="places">
				{#if links?.status}
					<li>
						<a class="place" href={links.status} target="_blank" rel="noopener">
							<Icon name="check-circle" size={20} filled />
							<strong>Status</strong>
							<span class="what">Whether {NAME} and what it reads from are up.</span>
						</a>
					</li>
				{/if}
				{#if links?.api}
					<li>
						<a class="place" href={links.api} target="_blank" rel="noopener">
							<Icon name="book-open" size={20} />
							<strong>API</strong>
							<span class="what"
								>Read your own library and log what you watch from your scripts.</span
							>
						</a>
					</li>
				{/if}
				{#if links?.calendar}
					<li>
						<a class="place" href={links.calendar} target="_blank" rel="noopener">
							<Icon name="calendar" size={20} />
							<strong>Calendar app</strong>
							<span class="what">What airs this week, in a window of its own.</span>
						</a>
					</li>
				{/if}
				<li>
					<a class="place" href={REPOSITORY} target="_blank" rel="noopener">
						<Icon name="book-open" size={20} />
						<strong>Source code</strong>
						<span class="what">Everything here is open to read.</span>
					</a>
				</li>
			</ul>
		</section>

		<section class="part data" id="credits">
			{@render heading('data', 'Data')}
			<div class="inside" id="about-data" hidden={shut('data')}>
				<a class="tmdb" href="https://www.themoviedb.org" target="_blank" rel="noreferrer noopener"
					><img src="/tmdb.svg" alt="TMDB" width="196" height="14" /></a
				>
				<p>
					Films, shows, artwork and episode listings come from
					<a href="https://www.themoviedb.org" target="_blank" rel="noreferrer noopener">TMDB</a>
					and are cached locally. This product uses the TMDB API but is not endorsed or certified by TMDB.
				</p>
				<p>
					Air times come from
					<a href="https://www.tvmaze.com" target="_blank" rel="noreferrer noopener">TVmaze</a>,
					under
					<a
						href="https://creativecommons.org/licenses/by-sa/4.0/"
						target="_blank"
						rel="noreferrer noopener">CC BY-SA</a
					>, and from
					<a href="https://anilist.co" target="_blank" rel="noreferrer noopener">AniList</a> for anime.
				</p>
				<p>
					Books come from
					<a href="https://hardcover.app" target="_blank" rel="noreferrer noopener">Hardcover</a>
					and
					<a href="https://openlibrary.org" target="_blank" rel="noreferrer noopener"
						>Open Library</a
					>, and what a film or show was based on from
					<a href="https://www.wikidata.org" target="_blank" rel="noreferrer noopener">Wikidata</a>.
					Manga and anime relations come from
					<a href="https://anilist.co" target="_blank" rel="noreferrer noopener">AniList</a>, and
					which chapters a volume holds from
					<a href="https://en.wikipedia.org" target="_blank" rel="noreferrer noopener">Wikipedia</a
					>'s chapter lists, shared under
					<a
						href="https://creativecommons.org/licenses/by-sa/4.0/"
						target="_blank"
						rel="noreferrer noopener">CC BY-SA 4.0</a
					>.
				</p>
				<p>
					Book covers are uploaded by the readers of those sites. If a picture shown here is yours
					and you want it taken down, write to the address on the <a href="/privacy">Privacy</a> page
					and we remove it.
				</p>
				<p>
					Scores from other sites come from
					<a href="https://mdblist.com" target="_blank" rel="noreferrer noopener">MDBList</a>.
					Comics, their issues and universes come from
					<a href="https://metron.cloud" target="_blank" rel="noreferrer noopener">Metron</a>,
					shared under
					<a
						href="https://creativecommons.org/licenses/by-sa/4.0/"
						target="_blank"
						rel="noreferrer noopener">CC BY-SA 4.0</a
					>.
				</p>
			</div>
		</section>

		<div class="more">
			<a class="btn" href="/whats-new">What's new</a>
			<a class="btn" href={REPOSITORY} target="_blank" rel="noreferrer noopener">
				Source code <Icon name="book-open" size={18} />
			</a>
			<span class="version">
				Version {session.status?.version ?? '—'}{codename ? ` · ${codename}` : ''}
			</span>
		</div>
	</div>

	<div class="side">
		<section class="part">
			{@render heading('made', 'Made by')}
			<ul class="inside people" id="about-made" hidden={shut('made')}>
				{#each people as person (person.name)}
					<li>
						<span class="initials" aria-hidden="true">{initials(person.name)}</span>
						<span class="who">
							{#if person.href}
								<a href={person.href} target="_blank" rel="noreferrer noopener">{person.name}</a>
							{:else}
								<strong>{person.name}</strong>
							{/if}
							<span>{person.role}</span>
						</span>
					</li>
				{/each}
			</ul>
		</section>

		<section class="part">
			{@render heading('built', 'Built with')}
			<div class="inside" id="about-built" hidden={shut('built')}>
				<ul class="credits">
					{#each shownCredits as credit (credit.name)}
						<li>
							<a href={credit.href} target="_blank" rel="noreferrer noopener">{credit.name}</a>
							<span>{credit.role}</span>
						</li>
					{/each}
				</ul>
				{#if credits.length > FEW}
					<button class="btn ghost small all" onclick={() => (allCredits = !allCredits)}>
						{allCredits ? 'Fewer' : `All ${credits.length}`}
					</button>
				{/if}
			</div>
		</section>

		<section class="part">
			{@render heading('licence', 'Licence')}
			<p class="inside" id="about-licence" hidden={shut('licence')}>
				{NAME} is open source under the MIT licence. The frog is original artwork, drawn from geometry
				that lives in the repository.
			</p>
		</section>

		<!-- What a visitor would read as jargon is for the people signed in, and
		     what only matters to running the site is for administrators. -->
		{#if session.authenticated}
			<section class="part">
				{@render heading('app', 'This app')}
				<div class="inside" id="about-app" hidden={shut('app')}>
					<dl class="facts">
						<div>
							<dt>Signed in as</dt>
							<dd>{session.status?.username ?? '—'}</dd>
						</div>
						<div>
							<dt>Version</dt>
							<dd>{session.status?.version ?? '—'}</dd>
						</div>
						{#if session.status?.is_admin}
							<div>
								<dt>Region</dt>
								<dd>{session.status?.region ?? '—'}</dd>
							</div>
							<div>
								<dt>Metadata</dt>
								<dd class={session.status?.tmdb_configured ? 'ok' : 'bad'}>
									{session.status?.tmdb_configured ? 'Connected' : 'Not configured'}
								</dd>
							</div>
						{/if}
						<div>
							<dt>Offline mode</dt>
							<dd class={offline.ready ? 'ok' : 'warn'}>
								{offline.state.status === 'ready'
									? 'Active'
									: offline.state.status === 'pending'
										? 'Starting'
										: 'Unavailable'}
							</dd>
						</div>
					</dl>

					{#if offline.state.status === 'unavailable'}
						<p class="notice">
							<Icon name="info" size={16} />
							<span>
								{offline.state.reason}
								{#if offline.state.detail}
									<details class="faint">
										<summary>Details</summary>
										{offline.state.detail}
									</details>
								{/if}
							</span>
						</p>
					{/if}
				</div>
			</section>
		{/if}
	</div>
</div>

<style>
	/* The frame's two columns: the site itself on the left, the people and
	   the parts it is made of on the right. */
	.about {
		display: grid;
		grid-template-columns: minmax(0, 820fr) minmax(0, 420fr);
		gap: 0 40px;
		align-items: start;
		padding-top: calc(var(--header-h) + 36px);
	}

	.about > :global(.phone-head) {
		grid-column: 1 / -1;
	}

	.main,
	.side {
		display: flex;
		flex-direction: column;
		gap: 14px;
	}

	/* The panels start level with the page's first words. */
	.side {
		margin-top: 68px;
	}

	.head {
		display: flex;
		align-items: center;
		gap: 11px;
		height: 52px;
	}

	h1 {
		font-size: 2.375rem;
		line-height: 46px;
	}

	.frog {
		color: var(--brand-frog);
	}

	.lede {
		max-width: 780px;
		margin: 0;
		color: var(--text-dim);
		font-size: 1rem;
		line-height: 24px;
	}

	h2 {
		font-size: 1.25rem;
		line-height: 24px;
	}

	.places-block {
		display: flex;
		flex-direction: column;
		gap: 14px;
	}

	.places {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		align-items: stretch;
		gap: 16px;
	}

	/* Every card as tall as the tallest, whatever its words. */
	.places > li {
		display: flex;
	}

	.place {
		flex: 1;
		display: grid;
		align-content: start;
		justify-items: start;
		gap: 6px;
		padding: 16px;
		border: 1px solid var(--line);
		border-radius: 18px;
		background: var(--bg-elev);
		transition: border-color var(--fast) var(--ease);
	}

	.place:hover {
		border-color: var(--ring);
	}

	.place :global(.icon) {
		color: var(--accent-tint);
	}

	.place strong {
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 18px;
	}

	.what {
		color: var(--text-dim);
		font-size: 0.75rem;
		line-height: 17px;
	}

	/* A part: its name and what it holds. Data's name stands over its
	   panel; the others carry theirs inside. */
	.part {
		display: flex;
		flex-direction: column;
	}

	.data {
		gap: 14px;
		scroll-margin-top: calc(var(--header-h) + 16px);
	}

	.data .inside,
	.side .part {
		padding: 16px;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--bg-elev);
	}

	.side .part {
		gap: 6px;
	}

	.side h2 {
		font-size: 1rem;
		line-height: 19px;
	}

	.inside {
		margin: 0;
		color: var(--text-dim);
		font-size: 0.8125rem;
		line-height: 19px;
	}

	.inside[hidden] {
		display: none;
	}

	.data .inside {
		display: flex;
		flex-direction: column;
		gap: 10px;
		font-size: 0.875rem;
		line-height: 21px;
	}

	.data .inside[hidden] {
		display: none;
	}

	.data p {
		margin: 0;
	}

	.inside a {
		color: var(--text);
		text-decoration: underline;
		text-decoration-color: var(--line-strong);
		text-underline-offset: 3px;
	}

	.inside a:hover {
		text-decoration-color: currentColor;
	}

	/* TMDB's own logo, as their terms ask, unaltered. */
	.tmdb {
		display: block;
		width: fit-content;
		margin: 2px 0;
	}

	.tmdb img {
		display: block;
		height: 14px;
		width: auto;
	}

	.people {
		list-style: none;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 10px;
		margin-top: 6px;
	}

	.people[hidden] {
		display: none;
	}

	.people li {
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
	}

	.initials {
		flex: none;
		display: grid;
		place-items: center;
		width: 34px;
		height: 34px;
		border-radius: 50%;
		background: var(--accent-soft);
		color: var(--accent-tint);
		font-size: 0.75rem;
		font-weight: 700;
	}

	.who {
		display: flex;
		flex-direction: column;
		min-width: 0;
		font-size: 0.75rem;
		line-height: 17px;
	}

	.who a,
	.who strong {
		color: var(--text);
		font-size: 0.875rem;
		font-weight: 600;
		text-decoration: none;
	}

	/* Two across, each name over what it is for. */
	.credits {
		list-style: none;
		margin: 6px 0 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 10px 14px;
	}

	.credits li {
		display: flex;
		flex-direction: column;
		min-width: 0;
		font-size: 0.72rem;
		line-height: 16px;
	}

	.credits a {
		font-size: 0.84rem;
		font-weight: 600;
		text-decoration: none;
	}

	.all {
		margin-top: 12px;
	}

	.more {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
	}

	.more .btn {
		min-height: 42px;
	}

	.version {
		margin-left: 6px;
		color: var(--text-faint);
		font-size: 0.8125rem;
	}

	.facts {
		margin: 0;
	}

	.facts div {
		display: flex;
		justify-content: space-between;
		gap: 16px;
		padding: 7px 0;
		border-bottom: 1px solid var(--line);
	}

	.facts div:last-child {
		border-bottom: 0;
	}

	dd {
		margin: 0;
		color: var(--text);
		font-weight: 600;
	}

	dd.ok {
		color: var(--good);
	}
	dd.warn {
		color: var(--warn);
	}
	dd.bad {
		color: var(--bad);
	}

	.notice {
		display: flex;
		gap: 10px;
		margin: 10px 0 0;
	}

	.notice :global(.icon) {
		flex: none;
		margin-top: 2px;
	}

	/* Too narrow for two columns: one, the panels under the rest. */
	@media (max-width: 1000px) {
		.about {
			grid-template-columns: minmax(0, 1fr);
			gap: 14px;
		}

		.side {
			margin-top: 0;
		}
	}

	/* A phone: the places are rows of one panel, and every part a row of a
	   second panel that opens in place. `.main` gives its children to the
	   page so Data can stand on top of the parts beside it. */
	@media (max-width: 760px) {
		.about {
			display: flex;
			flex-direction: column;
			align-items: stretch;
			gap: 12px;
			padding-top: calc(var(--header-h) + 16px);
		}

		.about > :global(.phone-head) {
			margin-bottom: 4px;
		}

		.main {
			display: contents;
		}

		.head {
			gap: 7px;
			height: 34px;
		}

		h1 {
			font-size: 1.625rem;
			line-height: 31px;
		}

		.lede {
			font-size: 0.8125rem;
			line-height: 19px;
		}

		.places-block > h2 {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
			white-space: nowrap;
		}

		.places {
			display: block;
			padding: 6px;
			border: 1px solid var(--line);
			border-radius: var(--radius);
			background: var(--bg-elev);
		}

		.place {
			display: flex;
			align-items: center;
			justify-content: space-between;
			min-height: 40px;
			padding: 0 12px;
			border: 0;
			border-radius: var(--radius-sm);
			background: none;
		}

		.place strong {
			font-weight: 500;
		}

		.place :global(.icon) {
			order: 2;
			width: 16px;
			height: 16px;
			color: var(--text-dim);
		}

		.what {
			display: none;
		}

		/* Data is the second panel's first row, the parts beside it the rest:
		   one panel drawn in two halves. */
		.data,
		.side {
			border: 1px solid var(--line);
			background: var(--bg-elev);
		}

		.data {
			gap: 0;
			padding: 6px 6px 0;
			border-bottom: 0;
			border-radius: var(--radius) var(--radius) 0 0;
		}

		.side {
			gap: 0;
			margin-top: -12px;
			padding: 0 6px 6px;
			border-top: 0;
			border-radius: 0 0 var(--radius) var(--radius);
		}

		.data .inside,
		.side .part {
			padding: 0;
			border: 0;
			border-radius: 0;
			background: none;
		}

		.side .part {
			gap: 0;
		}

		.toggle {
			display: flex;
			align-items: center;
			justify-content: space-between;
			width: 100%;
			min-height: 40px;
			padding: 0 12px;
			border: 0;
			border-radius: var(--radius-sm);
			background: none;
			color: var(--text);
			font: inherit;
			font-size: 0.9375rem;
			font-weight: 500;
			text-align: left;
			cursor: pointer;
		}

		.toggle :global(.icon) {
			color: var(--text-dim);
			transition: rotate var(--fast) var(--ease);
		}

		.toggle[aria-expanded='true'] :global(.icon) {
			rotate: 90deg;
		}

		.part .inside,
		.data .inside {
			padding: 2px 12px 12px;
			font-size: 0.8125rem;
			line-height: 19px;
		}

		.more {
			order: 9;
			justify-content: center;
		}

		/* What's new is in the footer and the code is a row above. */
		.more .btn {
			display: none;
		}

		.version {
			margin: 0;
			font-size: 0.75rem;
		}
	}
</style>
