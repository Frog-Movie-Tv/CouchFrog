<script lang="ts">
	interface Props {
		/** Which theme to draw: its own tokens apply inside the preview. */
		theme: string;
		/** Ringed: the theme in use. */
		on?: boolean;
	}

	let { theme, on = false }: Props = $props();
</script>

<!-- A little window drawn in the theme itself (its tokens answer to
     `data-theme-preview`): its light, the bar, a pane with a title, a line of
     text and its button. Settings and the welcome both choose with it. -->
<span class="preview" class:on data-theme-preview={theme} aria-hidden="true">
	<i class="bar"><b></b><b></b><b></b></i>
	<i class="pane">
		<i class="poster"></i>
		<i class="lines">
			<i class="title"></i>
			<i class="line"></i>
			<i class="button"></i>
		</i>
	</i>
</span>

<style>
	.preview {
		position: relative;
		display: block;
		width: 100%;
		aspect-ratio: 4 / 3;
		overflow: hidden;
		border-radius: 12px;
		background: var(--room);
		box-shadow:
			0 0 0 1px var(--line),
			var(--shadow-1);
		transition:
			box-shadow 200ms var(--ease),
			transform 200ms var(--ease);
	}

	.preview.on {
		box-shadow:
			0 0 0 2px var(--bg),
			0 0 0 4px var(--accent);
	}

	i,
	b {
		display: block;
	}

	.bar {
		position: absolute;
		top: 8%;
		left: 10%;
		right: 10%;
		height: 12%;
		display: flex;
		align-items: center;
		gap: 6%;
		padding: 0 6%;
		border: 1px solid var(--line);
		border-radius: 99px;
		background: var(--bg-bar);
		background-image: var(--grain);
	}

	.bar b {
		width: 14%;
		height: 26%;
		border-radius: 99px;
		background: var(--text-faint);
	}

	.bar b:first-child {
		width: 9%;
		height: 46%;
		background: var(--brand-frog, var(--accent));
	}

	.pane {
		position: absolute;
		inset: 30% 10% 10%;
		display: flex;
		gap: 8%;
		padding: 7%;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--bg-elev);
		background-image: var(--grain);
	}

	.poster {
		flex: none;
		width: 30%;
		border-radius: 4px;
		background: var(--bg-elev-2);
	}

	.lines {
		flex: 1;
		display: grid;
		align-content: start;
		gap: 12%;
	}

	.title {
		height: 9px;
		width: 80%;
		border-radius: 3px;
		background: var(--text);
	}

	.line {
		height: 5px;
		width: 95%;
		border-radius: 3px;
		background: var(--text-dim);
	}

	.button {
		height: 11px;
		width: 55%;
		border-radius: 99px;
		background: var(--accent);
	}
</style>
