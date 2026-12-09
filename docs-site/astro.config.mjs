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
            { label: 'Install with an AI agent', slug: 'agent-install' },
            {
              label: 'Install by hand',
              items: [
                { label: '1. Root the hub', slug: 'runbooks/root-pod4' },
                { label: '2. Install Bedussi', slug: 'install' },
                { label: '3. Pair the app', slug: 'pair' },
              ],
            },
          ],
        },
        {
          label: 'How it works',
          items: [
            { label: 'Presence', slug: 'presence' },
            { label: 'Sleep sessions', slug: 'sessions' },
            { label: 'Eight Sleep import', slug: 'import' },
            { label: 'Decoded protocols', slug: 'protocols' },
          ],
        },
        {
          label: 'For developers',
          items: [
            { label: 'Hub API', slug: 'api' },
            { label: 'Releases and updates', slug: 'releases' },
          ],
        },
        { label: 'Roadmap', slug: 'roadmap' },
      ],
    }),
  ],
});
