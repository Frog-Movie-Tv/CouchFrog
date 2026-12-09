<script lang="ts">
	import { NAME } from '#lib/brand';
	import LegalPage from '#lib/components/LegalPage.svelte';
	import { session } from '#lib/session.svelte';

	const contact = $derived(session.status?.links?.contact ?? null);
</script>

<LegalPage title="Privacy" updated="9 December 2026">
	<p>
		{NAME} keeps what you put in it and nothing about you that you did not. There are no ads, no analytics
		and no trackers, so there is no cookie banner.
	</p>

	<h2>What is kept</h2>
	<ul>
		<li>Your account: your name, email address, and your password as a one-way hash.</li>
		<li>
			Your library: titles, statuses, ratings, watches and reads, notes, shelves, badges and
			settings.
		</li>
		<li>
			Your devices: the sessions you are signed in with, when each was last used, and push
			subscriptions if you switch notifications on.
		</li>
		<li>
			For a short while, the address a request came from, to slow down anyone who tries too many
			passwords or sign-ups. It is held in memory and never written down.
		</li>
	</ul>

	<h2>Cookies and storage</h2>
	<p>
		One cookie keeps you signed in. Your browser also keeps a copy of your settings and, when you
		allow it, your library for use offline. None of it is shared.
	</p>

	<h2>Who sees what</h2>
	<p>
		Your profile, library and what you watch can be seen by others as your settings allow. Notes are
		yours alone. People you follow see nothing extra about you; following only changes what you see.
	</p>

	<h2>Other services</h2>
	<p>
		Titles, pictures, air times and scores come from TMDB, AniList, TVmaze, Open Library, Wikidata,
		MDBList and fanart.tv. {NAME}'s server asks them itself, so your browser never contacts them and
		they never learn who you are. Three things do reach another service from your browser:
	</p>
	<ul>
		<li>Trailers play in YouTube's privacy-enhanced player, only if you switch them on.</li>
		<li>Signing up and signing in may show Cloudflare Turnstile, which checks you are a person.</li>
		<li>Push notifications travel through your browser's own push service.</li>
	</ul>
	<p>
		If you connect AniList, {NAME} reads your AniList list with the access you grant and never writes
		to it. Confirmation emails are sent through a mail service.
	</p>

	<h2>Backups</h2>
	<p>
		The database is copied every night, encrypted, so the site can be brought back after a failure.
		Only the people who run {NAME} hold the key.
	</p>

	<h2>Your choices</h2>
	<ul>
		<li>Download everything you put in, at any time, from Settings → Your data.</li>
		<li>
			Delete your account from Settings → Account. Your library, history, notes and sessions go with
			it at once.
		</li>
		<li>Change your name, email and what others may see whenever you like.</li>
	</ul>
	<p>
		You can also ask what is kept about you, have it corrected, or object to how it is used.
		{#if contact}
			Write to <a href="mailto:{contact}">{contact}</a>.
		{:else}
			Ask the people who run this site.
		{/if}
	</p>
</LegalPage>
