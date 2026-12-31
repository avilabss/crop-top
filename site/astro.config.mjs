import sitemap from '@astrojs/sitemap';
import { defineConfig } from 'astro/config';
import { defaultClientConditions } from 'vite';

export default defineConfig({
  site: 'https://croptop.avilabs.net',
  integrations: [sitemap()],
  // One request less per page: the styles are smaller than the overhead of a second round trip.
  build: { inlineStylesheets: 'always', format: 'directory' },
  vite: {
    worker: { format: 'es' },
    // The engine's own files stay as they are: its threads start from one of them, which a bundler would take apart.
    resolve: { conditions: ['onnxruntime-web-use-extern-wasm', ...defaultClientConditions] },
    // Scripts stay files of their own, because the pages forbid inline ones.
    build: { assetsInlineLimit: 0 },
  },
});
