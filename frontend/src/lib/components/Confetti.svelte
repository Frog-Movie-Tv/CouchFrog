<script lang="ts">
	/*
	 * A small burst of confetti over whatever holds it (the event hero), for
	 * the moment a countdown reaches zero. It fills its parent, never the
	 * screen, takes no clicks, and under reduced motion does not play.
	 */

	interface Props {
		/** The event's own colour, with gold and white beside it. */
		accent: string;
		ondone?: () => void;
	}

	let { accent, ondone }: Props = $props();

	let canvas = $state<HTMLCanvasElement | null>(null);

	const PIECES = 110;
	const LASTS_MS = 3200;

	interface Piece {
		x: number;
		y: number;
		vx: number;
		vy: number;
		spin: number;
		turn: number;
		w: number;
		h: number;
		colour: string;
	}

	$effect(() => {
		const el = canvas;
		if (!el) return;
		if (matchMedia('(prefers-reduced-motion: reduce)').matches) {
			ondone?.();
			return;
		}
		const ctx = el.getContext('2d');
		if (!ctx) {
			ondone?.();
			return;
		}
		const ratio = Math.min(devicePixelRatio || 1, 2);
		const { width, height } = el.getBoundingClientRect();
		el.width = Math.round(width * ratio);
		el.height = Math.round(height * ratio);
		ctx.scale(ratio, ratio);

		const colours = [accent, accent, '#ffd66b', '#fff3b8', '#ffffff'];
		// Two bursts from the lower corners, thrown up and inwards.
		const pieces: Piece[] = Array.from({ length: PIECES }, (_, i) => {
			const left = i % 2 === 0;
			const angle = (left ? -60 : -120) + (Math.random() - 0.5) * 50;
			const speed = 9 + Math.random() * 9;
			const rad = (angle * Math.PI) / 180;
			return {
				x: left ? width * 0.08 : width * 0.92,
				y: height * 0.95,
				vx: Math.cos(rad) * speed * (width < 600 ? 0.6 : 1),
				vy: Math.sin(rad) * speed,
				spin: Math.random() * Math.PI,
				turn: (Math.random() - 0.5) * 0.3,
				w: 5 + Math.random() * 5,
				h: 8 + Math.random() * 8,
				colour: colours[i % colours.length]
			};
		});

		const start = performance.now();
		let frame = 0;
		const draw = (t: number) => {
			const age = t - start;
			ctx.clearRect(0, 0, width, height);
			const fade = Math.max(0, Math.min(1, (LASTS_MS - age) / 700));
			for (const p of pieces) {
				p.vy += 0.32;
				p.vx *= 0.985;
				p.vy *= 0.985;
				p.x += p.vx;
				p.y += p.vy;
				p.spin += p.turn;
				ctx.save();
				ctx.globalAlpha = fade;
				ctx.translate(p.x, p.y);
				ctx.rotate(p.spin);
				ctx.scale(1, Math.cos(p.spin * 2));
				ctx.fillStyle = p.colour;
				ctx.fillRect(-p.w / 2, -p.h / 2, p.w, p.h);
				ctx.restore();
			}
			if (age < LASTS_MS) frame = requestAnimationFrame(draw);
			else {
				ctx.clearRect(0, 0, width, height);
				ondone?.();
			}
		};
		frame = requestAnimationFrame(draw);
		return () => cancelAnimationFrame(frame);
	});
</script>

<canvas class="confetti" bind:this={canvas} aria-hidden="true"></canvas>

<style>
	.confetti {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		pointer-events: none;
		z-index: 3;
	}
</style>
