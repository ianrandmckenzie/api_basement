const { defineConfig } = require('@playwright/test');

module.exports = defineConfig({
  testDir: './tests/frontend',
  fullyParallel: false,
  workers: 1,
  timeout: 30_000,
  use: {
    baseURL: 'http://127.0.0.1:4173',
    viewport: { width: 1280, height: 860 },
    trace: 'retain-on-failure',
  },
  webServer: {
    command: 'python3 -m http.server 4173 --directory src-tauri/frontend-dist',
    url: 'http://127.0.0.1:4173',
    reuseExistingServer: true,
  },
});
