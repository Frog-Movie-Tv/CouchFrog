import { TALL, type Point } from './carousel';

/**
 * Draws the carousel's cards on a canvas with WebGL2: each card a small mesh
 * that bends round the strip (`carousel.ts` says where its points go), with
 * its picture on it. `null` where the browser has no WebGL2, and the hero
 * then lays its cards out flat.
 */

/** Into how many pieces a card is cut, across and down. */
const COLS = 20;
const ROWS = 10;
/** A card's picture. */
export const WIDE = 500;
export const HIGH = WIDE * TALL;

const VERTEX = `#version 300 es
in vec2 p; in vec2 uv; uniform vec2 size; out vec2 v;
void main() { v = uv; gl_Position = vec4(p.x / size.x * 2. - 1., 1. - p.y / size.y * 2., 0, 1); }`;

/** The picture with round, smooth corners. */
const FRAGMENT = `#version 300 es
precision mediump float;
in vec2 v; uniform sampler2D t; uniform float light; out vec4 o;
void main() {
	vec2 most = vec2(.5, ${TALL / 2}), q = abs(v - .5) * most * 2. - most + .05;
	float d = length(max(q, 0.)) + min(max(q.x, q.y), 0.) - .05, e = fwidth(d);
	float a = 1. - smoothstep(-e, e * .2, d);
	o = vec4(texture(t, v).rgb * light, 1.) * a;
}`;

export interface Card {
	/** Which picture (`picture`). */
	key: string;
	/** 1 is the picture as it is, less is darker. */
	light: number;
	/** Where a point of it goes, `sx` and `sy` from -0.5 to 0.5. */
	at: (sx: number, sy: number) => Point;
}

export interface Strip {
	/** Give a card its picture. */
	picture(key: string, face: HTMLCanvasElement): void;
	has(key: string): boolean;
	/** Let go of every picture not in this list. */
	keep(keys: string[]): void;
	/** The canvas's size on the page. */
	resize(wide: number, tall: number): void;
	draw(cards: Card[]): void;
	destroy(): void;
}

/** A picture cut to a card's shape from its middle. */
export function face(image: CanvasImageSource & { width: number; height: number }) {
	const canvas = document.createElement('canvas');
	canvas.width = WIDE;
	canvas.height = HIGH;
	const wide = Math.min(image.width, image.height / TALL);
	const [x, y] = [(image.width - wide) / 2, (image.height - wide * TALL) / 2];
	canvas.getContext('2d')?.drawImage(image, x, y, wide, wide * TALL, 0, 0, WIDE, HIGH);
	return canvas;
}

function program(gl: WebGL2RenderingContext): WebGLProgram | null {
	const made = gl.createProgram();
	for (const [type, source] of [
		[gl.VERTEX_SHADER, VERTEX],
		[gl.FRAGMENT_SHADER, FRAGMENT]
	] as const) {
		const shader = gl.createShader(type);
		if (!shader) return null;
		gl.shaderSource(shader, source);
		gl.compileShader(shader);
		gl.attachShader(made, shader);
	}
	gl.linkProgram(made);
	return gl.getProgramParameter(made, gl.LINK_STATUS) ? made : null;
}

export function createStrip(canvas: HTMLCanvasElement): Strip | null {
	const gl = canvas.getContext('webgl2', { antialias: true, premultipliedAlpha: true });
	const made = gl && program(gl);
	if (!gl || !made) return null;
	gl.useProgram(made);
	const size = gl.getUniformLocation(made, 'size');
	const light = gl.getUniformLocation(made, 'light');

	const uv: number[] = [];
	const order: number[] = [];
	for (let r = 0; r <= ROWS; r++) {
		for (let c = 0; c <= COLS; c++) {
			uv.push(c / COLS, r / ROWS);
			if (r === ROWS || c === COLS) continue;
			const a = r * (COLS + 1) + c;
			const b = a + COLS + 1;
			order.push(a, b, a + 1, a + 1, b, b + 1);
		}
	}
	const points = new Float32Array(uv.length);

	function attribute(name: string, data: Float32Array, use: number) {
		const buffer = gl!.createBuffer();
		const at = gl!.getAttribLocation(made!, name);
		gl!.bindBuffer(gl!.ARRAY_BUFFER, buffer);
		gl!.bufferData(gl!.ARRAY_BUFFER, data, use);
		gl!.enableVertexAttribArray(at);
		gl!.vertexAttribPointer(at, 2, gl!.FLOAT, false, 0, 0);
		return buffer;
	}
	attribute('uv', new Float32Array(uv), gl.STATIC_DRAW);
	const moving = attribute('p', points, gl.DYNAMIC_DRAW);
	gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
	gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(order), gl.STATIC_DRAW);
	gl.enable(gl.BLEND);
	gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
	gl.clearColor(0, 0, 0, 0);

	const pictures = new Map<string, WebGLTexture>();

	return {
		picture(key, picture) {
			const texture = pictures.get(key) ?? gl.createTexture();
			pictures.set(key, texture);
			gl.bindTexture(gl.TEXTURE_2D, texture);
			gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, picture);
			gl.generateMipmap(gl.TEXTURE_2D);
			gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
			gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
			gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
		},
		has: (key) => pictures.has(key),
		keep(keys) {
			for (const [key, texture] of pictures) {
				if (keys.includes(key)) continue;
				gl.deleteTexture(texture);
				pictures.delete(key);
			}
		},
		resize(wide, tall) {
			const ratio = Math.min(devicePixelRatio || 1, 2);
			canvas.width = Math.round(wide * ratio);
			canvas.height = Math.round(tall * ratio);
			gl.viewport(0, 0, canvas.width, canvas.height);
			gl.uniform2f(size, wide, tall);
		},
		draw(cards) {
			gl.clear(gl.COLOR_BUFFER_BIT);
			gl.bindBuffer(gl.ARRAY_BUFFER, moving);
			for (const card of cards) {
				const texture = pictures.get(card.key);
				if (!texture) continue;
				for (let i = 0; i < uv.length; i += 2) {
					[points[i], points[i + 1]] = card.at(uv[i] - 0.5, uv[i + 1] - 0.5);
				}
				gl.bufferSubData(gl.ARRAY_BUFFER, 0, points);
				gl.bindTexture(gl.TEXTURE_2D, texture);
				gl.uniform1f(light, card.light);
				gl.drawElements(gl.TRIANGLES, order.length, gl.UNSIGNED_SHORT, 0);
			}
		},
		// The browser keeps only so many of these: Home opened again and again
		// would otherwise run out.
		destroy: () => gl.getExtension('WEBGL_lose_context')?.loseContext()
	};
}
