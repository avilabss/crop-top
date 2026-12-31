import type { APIRoute } from 'astro';
import { languages } from '../content';

/** For installing the site like an app. The pictures come from `icons.mjs`. */
export const GET: APIRoute = () => {
  const { t } = languages.find((l) => l.code === 'en')!;
  return new Response(JSON.stringify({
    id: '/',
    name: t.title,
    description: t.intro,
    start_url: '/',
    display: 'standalone',
    // The icon's own colour, so that on the screen shown while it starts the icon has no edge.
    background_color: '#cf0063',
    theme_color: '#cf0063',
    icons: [
      { src: '/icon-192.png', sizes: '192x192', type: 'image/png' },
      { src: '/icon-512.png', sizes: '512x512', type: 'image/png' },
      { src: '/icon-maskable.png', sizes: '512x512', type: 'image/png', purpose: 'maskable' },
    ],
  }));
};
