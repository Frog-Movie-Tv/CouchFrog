<script lang="ts">
	import { NAME, ORGANISATION } from '#lib/brand';
	import LegalPage from '#lib/components/LegalPage.svelte';
</script>

<LegalPage
	title="Privacy"
	updated="24 December 2026"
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
		{NAME} is made and run by {ORGANISATION}: Mihai Constantin and Zjef Schaeken, in Belgium. We are
		the controller of the data described here, and the address below reaches us both.
	</p>

	<h2>What we keep</h2>
	<ul>
		<li>
			<strong>Your account:</strong> your username, email address, and your password as a one-way hash.
		</li>
		<li>
			<strong>Your library:</strong> titles, statuses, ratings, watches and reads, notes, collections,
			badges and settings.
		</li>
		<li>
			<strong>Your devices:</strong> the sessions you are signed in with, when each was last used, and
			push subscriptions if you turn notifications on.
		</li>
		<li>
			<strong>Network addresses, briefly:</strong> to slow down anyone trying too many passwords or sign-ups.
			They are held in memory and never written down. One we block sign-ups from is kept until the block
			is lifted.
		</li>
		<li>
			<strong>Moderation:</strong> reports, warnings, and what our administrators and moderators did,
			kept in a log for 180 days.
		</li>
		<li>
			<strong>Server logs:</strong> which pages were asked for and how each answer went, for a week, without
			your address, so faults can be found.
		</li>
	</ul>

	<h2>Why we keep it</h2>
	<p>
		Only to run {NAME} for you: to sign you in, keep your library, show it as your settings allow, and
		send the notifications and emails you ask for. We do not profile you, and we do not use your data
		for advertising.
	</p>
	<ul>
		<li>
			<strong>To give you the service you signed up for</strong> (GDPR article 6(1)(b)): your account,
			library, profile and the emails that keep your account working.
		</li>
		<li>
			<strong>Because you chose it</strong> (article 6(1)(a)): push and email notifications, trailers
			and a connected AniList account. Switch any of them off in Settings and it stops.
		</li>
		<li>
			<strong>To keep {NAME} safe and running</strong> (article 6(1)(f)): limits on tries, server logs
			and backups.
		</li>
	</ul>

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
		Titles, pictures, air times and scores come from TMDB, AniList, TVmaze, Hardcover, Metron, Open
		Library, Wikidata, Wikipedia and MDBList. Our server asks them itself, so your browser never
		contacts them and they never learn who you are. A few things do reach another service from your
		browser:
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
		If you connect AniList, {NAME} reads your list with the access you grant and never writes to it.
	</p>
	<p>These companies handle data for us, only to run {NAME}:</p>
	<ul>
		<li>
			<strong>Cloudflare</strong> carries every request to {NAME} and protects it from attacks, so it
			sees your network address and what you ask for.
		</li>
		<li><strong>Oracle Cloud</strong> runs the server that stores everything.</li>
		<li><strong>Resend</strong> delivers our emails, so it sees your address and what we send.</li>
		<li>
			<strong>GitHub</strong> keeps our nightly backups, encrypted with a key only we hold, so it cannot
			read them.
		</li>
	</ul>
	<p>
		Some of them are in the United States. Where data leaves the EU, it goes under the European
		Commission's standard contractual clauses or the EU–US Data Privacy Framework.
	</p>

	<h2>How long we keep it</h2>
	<ul>
		<li>Your account and library: until you delete them.</li>
		<li>Confirmation links: two days. Password reset links: an hour.</li>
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
			<strong>Ask</strong> what we keep about you, have it corrected or limited, or object to how it is
			used. Write to the address below; we answer within a month.
		</li>
		<li>
			<strong>Complain</strong> to a data protection authority: in Belgium the Data Protection Authority
			(dataprotectionauthority.be), or the one where you live.
		</li>
	</ul>

	<h2>Changes to this page</h2>
	<p>
		When this page changes, the date at the top changes with it, and What's new says so for anything
		that matters.
	</p>
</LegalPage>
