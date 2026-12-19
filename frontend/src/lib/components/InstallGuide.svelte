<script lang="ts">
	import { NAME } from '#lib/brand';
	import Icon from '#lib/components/Icon.svelte';
	import { page } from '$app/state';
	import { comesItself } from '#lib/install-way';
	import { install } from '#lib/install.svelte';

	/* The app on the home screen, offered on Home once someone keeps coming
	   back, or anywhere when asked for in Settings. */
	const way = $derived(
		install.due && (install.asked || comesItself(install.way, page.url.pathname))
			? install.way
			: null
	);
</script>

{#if way}
	<div class="guide" role="dialog" aria-labelledby="install-title">
		<img src="/mascots/classic.svg" alt="" width="40" height="40" />
		<div class="words">
			<strong id="install-title"
				>{way === 'mac' || way === 'menu'
					? `Install ${NAME}`
					: `Put ${NAME} on your home screen`}</strong
			>
			{#if way === 'ios'}
				<ol class="steps">
					<li>Tap <Icon name="share" size={15} /> <b>Share</b></li>
					<li>Choose <Icon name="plus" size={15} /> <b>Add to Home Screen</b></li>
				</ol>
			{:else if way === 'mac'}
				<ol class="steps">
					<li>Open the <b>File</b> menu</li>
					<li>Choose <b>Add to Dock</b></li>
				</ol>
			{:else if way === 'android'}
				<ol class="steps">
					<li>Open the browser's <Icon name="more" size={15} /> <b>menu</b></li>
					<li>Choose <b>Install</b> or <b>Add to Home screen</b></li>
				</ol>
			{:else if way === 'menu'}
				<ol class="steps">
					<li>Click <Icon name="download" size={15} /> in the address bar</li>
					<li>Or choose <b>Install {NAME}</b> from the browser's menu</li>
				</ol>
			{:else}
				<span class="faint">Opens in its own window, with notifications.</span>
			{/if}
		</div>
		<div class="actions">
			{#if way === 'prompt'}
				<button class="btn primary small" onclick={() => install.install()}>
					<Icon name="download" size={15} /> Install
				</button>
			{/if}
			<button class="close" aria-label="Not now" onclick={() => install.dismiss()}>
				<Icon name="x" size={16} />
			</button>
		</div>
	</div>
{/if}

<style>
	.guide {
		position: fixed;
		/* Over the page, under the phone's More sheet and its scrim (38 and
		   39 in the layout): an open menu covered nothing of it before. */
		z-index: 37;
		right: 20px;
		bottom: calc(20px + env(safe-area-inset-bottom));
		width: min(420px, calc(100vw - 24px));
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 13px 14px;
		border-radius: var(--radius);
		background: var(--bg-float);
		border: 1px solid var(--line-strong);
		box-shadow:
			inset 0 1px 0 var(--shine),
			var(--shadow-3);
		animation: rise var(--slow) var(--spring) both;
	}

	.words {
		display: flex;
		flex-direction: column;
		gap: 3px;
		flex: 1;
		min-width: 0;
		font-size: 0.9rem;
	}

	.faint {
		font-size: 0.78rem;
	}

	.steps {
		margin: 2px 0 0;
		padding-left: 18px;
		font-size: 0.8rem;
		color: var(--text-dim);
	}

	.steps :global(svg) {
		display: inline-block;
		vertical-align: -3px;
	}

	.actions {
		display: flex;
		align-items: center;
		gap: 6px;
	}

	.close {
		display: grid;
		place-items: center;
		width: 30px;
		height: 30px;
		border: none;
		border-radius: 50%;
		background: none;
		color: var(--text-faint);
		cursor: pointer;
	}

	.close:hover {
		background: var(--bg-hover);
		color: var(--text);
	}

	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(12px);
		}
	}

	/* Above the phone's tabs, centred. */
	@media (max-width: 760px) {
		.guide {
			right: 50%;
			transform: translateX(50%);
			bottom: calc(92px + env(safe-area-inset-bottom));
		}

		@keyframes rise {
			from {
				opacity: 0;
				transform: translate(50%, 12px);
			}
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.guide {
			animation: none;
		}
	}
</style>
