// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

export default defineConfig({
  site: 'https://jasoncronje.github.io',
  base: '/bedussi/docs',
  integrations: [
    starlight({
      title: 'Bedussi',
      description: 'Local control for the Eight Sleep Pod. No cloud, no account, no subscription.',
      logo: {
        light: './src/assets/mark-light.svg',
        dark: './src/assets/mark-dark.svg',
      },
      social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/jasoncronje/bedussi' }],
      editLink: { baseUrl: 'https://github.com/jasoncronje/bedussi/edit/main/docs/' },
      customCss: ['./src/styles/theme.css'],
      lastUpdated: false,
      sidebar: [
        { label: 'Start here', items: ['runbooks/root-pod4', 'api'] },
        { label: 'Plan', items: ['prd', 'phase-1', 'deferred', 'media-checklist'] },
        { label: 'How it works', items: ['protocols', 'research', 'presence', 'sessions', 'taps'] },
        { label: 'Notes', items: [{ autogenerate: { directory: 'notes' } }] },
      ],
    }),
  ],
});
