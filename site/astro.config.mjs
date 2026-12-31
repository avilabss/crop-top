import sitemap from '@astrojs/sitemap';
import { defineConfig } from 'astro/config';

export default defineConfig({
  site: 'https://croptop.avilabs.net',
  integrations: [sitemap()],
  // One request less per page: the styles are smaller than the overhead of a second round trip.
  build: { inlineStylesheets: 'always', format: 'directory' },
  vite: {
    worker: { format: 'es' },
    // Scripts stay files of their own, because the pages forbid inline ones.
    build: { assetsInlineLimit: 0 },
  },
});
