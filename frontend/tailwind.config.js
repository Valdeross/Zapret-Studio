/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{js,ts,jsx,tsx}'],
  theme: {
    extend: {
      colors: {
        sidebar: '#0f0f11',
        bg: '#141416',
        surface: '#19191c',
        elevated: '#222226',
        hover: '#29292e',
        border: 'rgba(237, 237, 237, 0.08)',
        'border-strong': 'rgba(237, 237, 237, 0.14)',
        text: '#ededed',
        secondary: '#a1a1a6',
        muted: '#7c7c84',
        accent: '#5b9bf8',
        ok: '#4cc38a',
        warn: '#e5a93c',
        err: '#e55353',
        geo: '#a78bfa',
      },
      fontFamily: {
        sans: ['Inter', '"Segoe UI Variable"', '"Segoe UI"', 'system-ui', 'sans-serif'],
        mono: ['"JetBrains Mono"', '"Cascadia Mono"', 'Consolas', 'monospace'],
      },
      transitionTimingFunction: {
        out: 'cubic-bezier(0.22, 1, 0.36, 1)',
      },
    },
  },
  plugins: [],
}
