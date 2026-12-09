<script lang="ts">
	import { NAME } from '#lib/brand';
	import LegalPage from '#lib/components/LegalPage.svelte';
	import { session } from '#lib/session.svelte';

	const contact = $derived(session.status?.links?.contact ?? null);
</script>

<LegalPage title="Terms" updated="9 December 2026">
	<p>
		{NAME} is free to use. By making an account you agree to these terms. They are short on purpose.
	</p>

	<h2>Your account</h2>
	<ul>
		<li>You need to be at least 16, or the age your country sets for agreeing to this yourself.</li>
		<li>One person per account. Keep your password to yourself.</li>
		<li>Use an email address that is yours. It is how you get back in.</li>
	</ul>

	<h2>What you put in</h2>
	<p>
		What you add is yours. You let {NAME} store it and show it to others as your settings allow, and nothing
		more. Names, pictures and words on your profile must not be unlawful, hateful, sexual or someone else's.
	</p>

	<h2>Fair use</h2>
	<ul>
		<li>No scraping, no automated sign-ups, and no attempts to reach other people's data.</li>
		<li>Leave the limits alone: they keep the site free for everyone.</li>
	</ul>
	<p>
		An account that breaks these terms may have its profile cleared, be switched off or be deleted.
	</p>

	<h2>Titles and pictures</h2>
	<p>
		Information about films, shows, anime, manga and books comes from TMDB, AniList, TVmaze, Open
		Library and Wikidata, under their own terms. {NAME} uses the TMDB API but is not endorsed or certified
		by TMDB.
	</p>

	<h2>No guarantees</h2>
	<p>
		{NAME} is run by volunteers and offered as it is. It may change, pause or stop, and nobody can promise
		it will never lose data, so keep an export of anything you would miss. As far as the law allows, nobody
		running it is liable for what follows from using it.
	</p>

	<h2>Changes</h2>
	<p>
		If these terms change, the date above changes with them and What's new says so. Using {NAME}
		after that means you accept the new ones. You can delete your account whenever you like.
	</p>

	{#if contact}
		<p>Questions: <a href="mailto:{contact}">{contact}</a>.</p>
	{/if}
</LegalPage>
