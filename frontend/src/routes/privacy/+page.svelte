<script lang="ts">
	import { NAME, ORGANISATION } from '#lib/brand';
	import LegalPage from '#lib/components/LegalPage.svelte';
</script>

<LegalPage
	title="Privacy"
	updated="9 December 2026"
	about="your privacy"
	summary={[
		'No ads, no analytics, no trackers, and so no cookie banner.',
		'We keep what you put in, and nothing about you that you did not.',
		'Your data is never sold or shared for marketing.',
		'Download everything or delete your account whenever you like.'
	]}
>
	<h2>Who we are</h2>
	<p>
		{NAME} is made and run by {ORGANISATION}, a small independent team. We are responsible for the
		data described here.
	</p>

	<h2>What we keep</h2>
	<ul>
		<li>
			<strong>Your account:</strong> your username, email address, and your password as a one-way hash.
		</li>
		<li>
			<strong>Your library:</strong> titles, statuses, ratings, watches and reads, notes, shelves, badges
			and settings.
		</li>
		<li>
			<strong>Your devices:</strong> the sessions you are signed in with, when each was last used, and
			push subscriptions if you turn notifications on.
		</li>
		<li>
			<strong>Network addresses, briefly:</strong> to slow down anyone trying too many passwords or sign-ups.
			They are held in memory and never written down.
		</li>
	</ul>

	<h2>Why we keep it</h2>
	<p>
		Only to run {NAME} for you: to sign you in, keep your library, show it as your settings allow, and
		send the notifications and emails you ask for. We do not profile you, and we do not use your data
		for advertising.
	</p>

	<h2>Cookies and storage</h2>
	<p>
		One cookie keeps you signed in. Your browser also keeps a copy of your settings and, when you
		allow it, your library for use offline. None of it is shared.
	</p>

	<h2>Who can see what</h2>
	<ul>
		<li>Your profile, library, ratings and stats are visible as your privacy settings allow.</li>
		<li>Notes are yours alone.</li>
		<li>Following someone changes only what you see. They learn nothing extra about you.</li>
	</ul>

	<h2>Services we use</h2>
	<p>
		Titles, pictures, air times and scores come from TMDB, AniList, TVmaze, Open Library, Wikidata,
		MDBList and fanart.tv. Our server asks them itself, so your browser never contacts them and they
		never learn who you are. A few things do reach another service from your browser:
	</p>
	<ul>
		<li>
			<strong>Trailers</strong> play in YouTube's privacy-enhanced player, only if you turn them on.
		</li>
		<li>
			<strong>Sign-up and sign-in</strong> may show Cloudflare Turnstile, which checks you are a person.
		</li>
		<li><strong>Push notifications</strong> travel through your browser's own push service.</li>
	</ul>
	<p>
		Emails are delivered by an email service. If you connect AniList, {NAME} reads your list with the
		access you grant and never writes to it.
	</p>

	<h2>How long we keep it</h2>
	<ul>
		<li>Your account and library: until you delete them.</li>
		<li>Confirmation links: two days.</li>
		<li>
			Backups: encrypted every night and kept for thirty days, so the site can be restored after a
			failure. Only the people who run {NAME} hold the key.
		</li>
	</ul>

	<h2>Your rights</h2>
	<ul>
		<li>
			<strong>Download</strong> everything you put in, at any time, from Settings → Your data.
		</li>
		<li>
			<strong>Delete</strong> your account from Settings → Account. Your library, history, notes and sessions
			go with it at once, and leave the backups within thirty days.
		</li>
		<li><strong>Change</strong> your name, email and what others may see whenever you like.</li>
		<li>
			<strong>Ask</strong> what we keep about you, have it corrected, or object to how it is used. If
			you are in the EU, you may also complain to your data protection authority.
		</li>
	</ul>

	<h2>Changes to this page</h2>
	<p>
		When this page changes, the date at the top changes with it, and What's new says so for anything
		that matters.
	</p>
</LegalPage>
