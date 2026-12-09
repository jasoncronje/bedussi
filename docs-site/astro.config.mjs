// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

export default defineConfig({
  site: 'https://bedussi.app',
  base: '/docs',
  integrations: [
    starlight({
      title: 'Bedussi',
      description: 'Local control for the Eight Sleep Pod. No cloud, no account, no subscription.',
      logo: {
        light: './src/assets/wordmark-light.svg',
        dark: './src/assets/wordmark-dark.svg',
        replacesTitle: true,
      },
      social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/jasoncronje/bedussi' }],
      customCss: ['./src/styles/theme.css'],
      head: [{ tag: 'script', attrs: { type: 'module', src: '/docs/zoom.js' } }],
      lastUpdated: false,
      sidebar: [
        {
          label: 'Start here',
          items: [
            { label: 'Compatibility', slug: 'compatibility' },
            { label: 'Root the hub', slug: 'runbooks/root-pod4' },
            { label: 'Install Bedussi', slug: 'install' },
            { label: 'Pair the app', slug: 'pair' },
          ],
        },
        {
          label: 'How it works',
          items: [
            { label: 'Hub API', slug: 'api' },
            { label: 'Releases and updates', slug: 'releases' },
            { label: 'Protocols', slug: 'protocols' },
            { label: 'Presence', slug: 'presence' },
            { label: 'Sleep sessions', slug: 'sessions' },
            { label: 'Tap gestures', slug: 'taps' },
            { label: 'Daily prime', slug: 'notes/daily-prime' },
            { label: 'Research notes', slug: 'research' },
          ],
        },
        {
          label: 'Plan',
          items: [
            { label: 'Product requirements', slug: 'prd' },
            { label: 'Phase 1', slug: 'phase-1' },
            { label: 'Deferred', slug: 'deferred' },
            { label: 'Photo checklist', slug: 'media-checklist' },
          ],
        },
      ],
    }),
  ],
});
