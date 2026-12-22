<script lang="ts">
	import { NAME, ORGANISATION } from '#lib/brand';
	import LegalPage from '#lib/components/LegalPage.svelte';
</script>

<LegalPage
	title="Terms"
	updated="10 December 2026"
	about="these terms"
	summary={[
		`${NAME} is free. Making an account means you accept these terms.`,
		'What you add stays yours.',
		'Be kind, and leave other people’s data alone.',
		'Keep an export of anything you would hate to lose.'
	]}
>
	<h2>Who we are</h2>
	<p>
		{NAME} is made and run by {ORGANISATION}: Mihai Constantin and Zjef Schaeken, in Belgium. These
		terms are between you and us, and they are short on purpose.
	</p>

	<h2>Your account</h2>
	<ul>
		<li>You must be at least 16, or the age your country sets for agreeing to this yourself.</li>
		<li>One person per account. Keep your password to yourself.</li>
		<li>
			Use an email address that is yours: Forgot password sends its link there, and it is how you
			get back in.
		</li>
	</ul>

	<h2>Your content</h2>
	<p>
		What you add is yours. You let {NAME} store it and show it to others as your settings allow, and nothing
		more.
	</p>
	<p>
		Names, pictures and words on your profile must not be unlawful, hateful, sexual, or someone
		else's.
	</p>

	<h2>Fair use</h2>
	<ul>
		<li>No scraping, no automated sign-ups, and no attempts to reach other people's data.</li>
		<li>Leave the limits alone: they keep the site free for everyone.</li>
	</ul>
	<p>
		An account that breaks these terms may have its profile cleared, be suspended or be deleted.
	</p>
	<p>
		Seen a profile that breaks them? Write to the address below with its name, and we will look at
		it.
	</p>

	<h2>Titles and pictures</h2>
	<p>
		Information about films, shows, anime, manga, comics and books comes from TMDB, AniList, TVmaze,
		Hardcover, Metron, Open Library, Wikidata and Wikipedia, under their own terms. {NAME} uses the TMDB
		API but is not endorsed or certified by TMDB.
	</p>

	<h2>Open source</h2>
	<p>
		{NAME}'s code is open source under the MIT licence. That covers the code, not this service: your
		account and your data here are governed by these terms and the Privacy page.
	</p>

	<h2>No guarantees</h2>
	<p>
		{NAME} is offered as it is. It may change, pause or stop, and nobody can promise it will never lose
		data. As far as the law allows, {ORGANISATION} is not liable for what follows from using it.
	</p>

	<h2>The law</h2>
	<p>
		These terms are governed by Belgian law, and the courts of Belgium decide any dispute. If you
		live elsewhere in the EU, you keep every protection the law where you live gives you.
	</p>
	<h2>Changes to these terms</h2>
	<p>
		If these terms change, the date at the top changes with them and What's new says so. Using {NAME}
		after that means you accept the new ones. You can delete your account whenever you like.
	</p>
</LegalPage>
