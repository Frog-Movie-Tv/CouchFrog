<script lang="ts">
	import { page } from '$app/state';
	import { announcements } from '#lib/announcement.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import { session } from '#lib/session.svelte';
	import { settings } from '#lib/settings.svelte';

	// Shown once per release, then never again: the dot on Settings carries on
	// nagging gently until the notes are actually read. Dismissed is kept on
	// this browser per version, so a reload does not bring the banner back.
	const KEY = 'frog.update.dismissed';
	let dismissedFor = $state(typeof localStorage === 'undefined' ? null : localStorage.getItem(KEY));

	const version = $derived(session.status?.version ?? '');
	const show = $derived(
		dismissedFor !== version &&
			!!version &&
			settings.loaded &&
			!!settings.current.lastSeenVersion &&
			settings.current.lastSeenVersion !== version
	);

	function dismiss() {
		dismissedFor = version;
		try {
			localStorage.setItem(KEY, version);
		} catch {
			// Private mode: dismissed for this visit only.
		}
	}

	// A first-ever run has nothing to announce, so record the version quietly.
	$effect(() => {
		if (version && settings.loaded && !settings.current.lastSeenVersion) {
			settings.set('lastSeenVersion', version);
		}
	});
</script>

<!-- An announcement stands in the same place on a phone, and goes first. -->
{#if show && !announcements.showing}
	<div class="banner" class:low={page.url.pathname === '/'} role="status" data-rises>
		<img src="/mascots/popcorn.svg" alt="" width="30" height="30" />
		<span>
			<strong>Updated to {version}</strong>
			<span class="faint">Something new happened while you were out.</span>
		</span>
		<a class="btn primary small" href="/whats-new">See what changed</a>
		<button class="close hit" aria-label="Dismiss" onclick={dismiss}
			><Icon name="x" size={16} /></button
		>
	</div>
{/if}

<style>
	.banner {
		position: fixed;
		z-index: 50;
		top: calc(var(--header-h) + 10px);
		left: 50%;
		transform: translateX(-50%);
		width: min(560px, calc(100vw - 24px));
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 11px 13px;
		border-radius: var(--radius);
		background: var(--bg-float);
		border: 1px solid color-mix(in srgb, var(--accent) 40%, transparent);
		box-shadow: var(--shadow-2);
	}

	/* Home's title stands where it would. */
	.low {
		top: auto;
		bottom: 24px;
	}

	span {
		display: flex;
		flex-direction: column;
		gap: 1px;
		flex: 1;
		min-width: 0;
		font-size: 0.88rem;
	}

	.faint {
		font-size: 0.76rem;
	}

	.close {
		display: grid;
		place-items: center;
		background: none;
		border: none;
		color: var(--text-faint);
		cursor: pointer;
		padding: 4px;
	}

	.close:hover {
		color: var(--text);
	}

	/* On a phone a note rises from the foot, above the tabs and whatever is
	   docked over them, as toasts do: the top belongs to the page. */
	@media (max-width: 760px) {
		.banner {
			top: auto;
			bottom: calc(92px + env(safe-area-inset-bottom, 0px) + var(--dock-lift, 0px));
			width: calc(100vw - 40px);
		}

		.banner .faint {
			display: none;
		}
	}
</style>
