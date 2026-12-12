import { sveltekit } from '@sveltejs/kit/vite';
import adapter from '@sveltejs/adapter-static';
import { defineConfig } from 'vite';

export default defineConfig({
	plugins: [
		sveltekit({
			// A single-page app: the Rust server owns routing and falls back to
			// index.html, so deployment stays one binary plus one folder.
			adapter: adapter({ fallback: 'index.html', precompress: false, strict: false }),
			// Registered by hand in src/lib/offline.svelte.ts so a browser that
			// refuses reports why instead of leaving an uncaught rejection.
			serviceWorker: { register: false },
			// SvelteKit boots from an inline script, which a policy of
			// script-src 'self' blocks outright — the page then renders as an
			// empty background. Hash mode puts the hash of that exact script
			// into a meta policy, so it runs and nothing else inline does.
			csp: {
				mode: 'hash',
				directives: {
					// Turnstile, the check at sign-up and sign-in, is Cloudflare's script.
					'script-src': ['self', 'https://challenges.cloudflare.com']
				}
			}
		})
	],
	environments: {
		client: {
			build: {
				rolldownOptions: {
					// The bundler asks for this with the grouping below: an entry
					// may export more than its own names, never fewer.
					preserveEntrySignatures: 'allow-extension',
					output: {
						// Left alone, every component shared by two pages is a file of
						// its own: Home asked for 54 scripts and 19 stylesheets, most
						// under 2 KB, and on a phone each one is a round trip. What
						// many pages share ships as two files instead: the libraries
						// and Frog's own shared code. SvelteKit's own runtime stays
						// out of it: the build looks for its entry as a chunk of its own.
						//
						// A group takes only the files it names, never what they
						// import. Taking those too put SvelteKit's `$app/env` in the
						// shared file, which the page loads before it hands over its
						// payload: the app's version read as undefined, the "is there
						// a newer version" check always said yes, and a page that
						// answers 404 reloaded itself for ever.
						//
						// The zip reader (fflate) is only for imports and stays with
						// the pages that read a file: in with the libraries, every
						// page carried it.
						codeSplitting: {
							includeDependenciesRecursively: false,
							groups: [
								{
									name: 'vendor',
									test: /[\\/]node_modules[\\/](?!@sveltejs[\\/]kit[\\/]|fflate[\\/])/,
									priority: 2
								},
								{
									name: 'shared',
									test: /[\\/]src[\\/]lib[\\/]/,
									minShareCount: 6,
									priority: 1
								}
							]
						}
					}
				}
			}
		}
	},
	build: {
		// Vite inlines files under 4 KB as data: URLs, which put the smallest
		// font subsets into the CSS as data:font, and the deployed policy
		// (font-src 'self') blocks those. Fonts always ship as files.
		assetsInlineLimit: (file) => (/\.(woff2?|ttf|otf)$/.test(file) ? false : undefined)
	},
	server: {
		port: 5173,
		// brand.json sits at the root of the repository, beside the backend
		// that reads it too.
		fs: { allow: ['.', '../brand.json'] },
		// In dev the Rust API runs separately; proxying keeps cookies same-origin.
		proxy: {
			'/api': 'http://127.0.0.1:8080',
			'/img': 'http://127.0.0.1:8080'
		}
	}
});
