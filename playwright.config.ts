import { defineConfig } from '@playwright/test'
export default defineConfig({
  testDir: './tests/e2e',
  fullyParallel: false,
  retries: 0,
  reporter: 'list',
  use: {
    baseURL: 'http://127.0.0.1:1421',
    viewport: { width: 1440, height: 940 },
    trace: 'retain-on-failure',
    launchOptions: process.env.CHROMIUM_EXECUTABLE_PATH
      ? {
          executablePath: process.env.CHROMIUM_EXECUTABLE_PATH,
          args: ['--no-sandbox', '--disable-dev-shm-usage'],
        }
      : {},
  },
  webServer: {
    command: 'npm run dev -- --port 1421',
    env: { VITE_ENABLE_PREVIEW_FIXTURES: '1', VITE_PREVIEW_FILE_CHAT: '0' },
    url: 'http://127.0.0.1:1421',
    reuseExistingServer: false,
  },
})
