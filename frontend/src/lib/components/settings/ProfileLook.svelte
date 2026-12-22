<script lang="ts">
	import {
		COLOUR_NAMES,
		PALETTE,
		PROFILE_COLOURS,
		PROFILE_SHADES,
		SHADE_NAMES,
		isColour,
		isShade,
		type ProfileShade
	} from '#lib/profile-colours';
	import { currentTone } from '#lib/settings.svelte';
	import Icon from '../Icon.svelte';
	import BannerFocus, { type BannerShape } from './BannerFocus.svelte';
	import type { Account, ProfileEdit } from '#lib/types';

	interface Props {
		account: Account | null;
		save: (edit: ProfileEdit, message?: string) => Promise<void>;
		/** The banner's picture, when there is one. */
		banner?: string | null;
	}

	let { account, save, banner = null }: Props = $props();

	const colour = $derived.by(() => {
		const c = account?.profile_color;
		return isColour(c) ? c : null;
	});
	const shade = $derived.by((): ProfileShade => {
		const s = account?.profile_shade;
		return isShade(s) ? s : 'medium';
	});
	const tone = $derived(currentTone());
	const height = $derived(account?.banner_height ?? 'short');

	let choosing = $state(false);
	// The band follows the banner's first position until it has its own.
	const focus = $derived(account?.banner_top_position ?? account?.banner_position);
	const shape = $derived<BannerShape>(
		height === 'tall' ? 'tall' : height === 'full' ? 'full' : 'short'
	);

	function saveFocus(position: string) {
		void save({ banner_top_position: position }, 'Banner position saved');
	}
</script>

<div class="setting">
	<div class="setting-top">
		<span class="setting-tile" aria-hidden="true"><Icon name="palette" size={18} /></span>
		<span class="setting-label">
			<strong>Colour</strong>
			<span class="faint">Your profile wears it for everyone who opens it.</span>
		</span>
	</div>
	<div class="setting-body colours">
		<div class="swatches" role="radiogroup" aria-label="Profile colour">
			<button
				class="swatch none"
				class:on={!colour}
				role="radio"
				aria-checked={!colour}
				aria-label="The theme's own"
				title="The theme's own"
				onclick={() => save({ profile_color: '' })}
			></button>
			{#each PROFILE_COLOURS as c (c)}
				<button
					class="swatch"
					class:on={colour === c}
					role="radio"
					aria-checked={colour === c}
					aria-label={COLOUR_NAMES[c]}
					title={COLOUR_NAMES[c]}
					style:background={PALETTE[c][shade][tone]}
					onclick={() => save({ profile_color: c, profile_shade: shade })}
				>
					{#if colour === c}<Icon name="check" size={14} />{/if}
				</button>
			{/each}
		</div>
		{#if colour}
			<div class="segmented" role="radiogroup" aria-label="Shade">
				{#each PROFILE_SHADES as s (s)}
					<button
						class:on={shade === s}
						role="radio"
						aria-checked={shade === s}
						onclick={() => save({ profile_shade: s })}>{SHADE_NAMES[s]}</button
					>
				{/each}
			</div>
		{/if}
	</div>
</div>

<div class="setting">
	<div class="setting-top">
		<span class="setting-tile" aria-hidden="true"><Icon name="layers" size={18} /></span>
		<span class="setting-label">
			<strong>Banner</strong>
			<span class="faint"
				>How tall your banner stands across your profile. A tap on it opens it whole.</span
			>
		</span>
	</div>
	<div class="setting-body banner-choices">
		<div class="extras">
			<div class="height">
				<span class="small">Height</span>
				<div class="segmented" role="radiogroup" aria-label="Banner height">
					{#each [['short', 'Short'], ['tall', 'Tall'], ['full', 'Full']] as [id, label] (id)}
						<button
							class:on={height === id}
							role="radio"
							aria-checked={height === id}
							onclick={() => save({ banner_height: id === 'short' ? '' : id })}>{label}</button
						>
					{/each}
				</div>
			</div>
			{#if banner}
				<button class="btn" onclick={() => (choosing = true)}>
					<Icon name="move" size={15} /> Choose what shows
				</button>
			{/if}
		</div>
	</div>
</div>

{#if choosing && banner}
	<BannerFocus
		src={banner}
		{shape}
		position={focus}
		onsave={saveFocus}
		onclose={() => (choosing = false)}
	/>
{/if}

<style>
	.colours,
	.banner-choices {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 12px;
	}

	.swatches {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}

	.swatch {
		display: grid;
		place-items: center;
		width: 32px;
		height: 32px;
		border-radius: 50%;
		border: 1px solid var(--line-strong);
		color: #fff;
		cursor: pointer;
		transition: transform var(--fast) var(--ease);
	}

	.swatch:hover {
		transform: scale(1.08);
	}

	.swatch.none {
		background:
			linear-gradient(
				135deg,
				transparent 45%,
				var(--line-strong) 45%,
				var(--line-strong) 55%,
				transparent 55%
			),
			var(--bg-elev);
	}

	.swatch.on {
		outline: 2px solid var(--text);
		outline-offset: 2px;
	}

	.extras {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px 16px;
	}

	.height {
		display: flex;
		align-items: center;
		gap: 10px;
		flex-wrap: wrap;
	}

	.small {
		font-size: 0.82rem;
	}
</style>
