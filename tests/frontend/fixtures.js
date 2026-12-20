const fs = require('node:fs');
const path = require('node:path');
const { test: base, expect } = require('@playwright/test');

const test = base.extend({
  page: async ({ page }, use, testInfo) => {
    await page.coverage.startJSCoverage({
      resetOnNavigation: false,
      reportAnonymousScripts: false,
    });
    await use(page);
    const coverage = await page.coverage.stopJSCoverage();
    const output = path.join('target/frontend-coverage/raw', `${testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase()}.json`);
    fs.mkdirSync(path.dirname(output), { recursive: true });
    fs.writeFileSync(output, JSON.stringify(coverage));
  },
  app: async ({ page }, use) => {
    const bridge = createBridge();
    await page.addInitScript(({ state }) => {
      window.__coverageState = {
        calls: [],
        state,
      };
      window.__TAURI__ = {
        core: {
          async invoke(command, args = {}) {
            const api = window.__coverageState;
            api.calls.push({ command, args });
            const { state } = api;
            switch (command) {
              case 'dashboard_snapshot':
                if (state.failures.dashboard) throw new Error('dashboard unavailable');
                return structuredClone(state.dashboard);
              case 'data_explorer_snapshot':
                if (state.failures.explorer) throw new Error('explorer unavailable');
                return structuredClone(state.explorer);
              case 'settings_snapshot':
                if (state.failures.settings) throw new Error('settings unavailable');
                return structuredClone(state.settings);
              case 'settings_read_file':
                return state.files[args.relativePath] ?? '';
              case 'settings_write_file':
                state.files[args.relativePath] = args.contents;
                return null;
              case 'settings_create_schema':
                if (state.failures.createSchema) throw new Error('schema create failed');
                const createdPath = `schemas/${args.schemaName.toLowerCase().replaceAll(' ', '_')}.schema.json`;
                state.settings.schema_paths.push(createdPath);
                state.files[createdPath] = '{"title":"New","type":"object","properties":{}}';
                return createdPath;
              case 'settings_delete_schema':
                if (state.failures.deleteSchema) throw new Error('schema delete failed');
                state.settings.schema_paths = state.settings.schema_paths.filter((item) => item !== args.relativePath);
                return null;
              case 'settings_restore_schema_version':
                if (state.failures.restoreSchema) throw new Error('schema restore failed');
                return `restored ${args.relativePath}`;
              case 'settings_list_app_packs':
                if (state.failures.listPacks) throw new Error('app pack list failed');
                return structuredClone(state.packs);
              case 'settings_install_app_pack':
                if (state.failures.installPack) throw new Error('app pack install failed');
                if (!state.settings.schema_paths.includes('schemas/tracks.schema.json')) {
                  state.settings.schema_paths.push('schemas/tracks.schema.json');
                }
                return ['schemas/tracks.schema.json'];
              case 'settings_complete_onboarding':
                state.settings.onboarding_required = false;
                return null;
              case 'settings_pick_storage_directory':
                if (state.failures.storagePicker) throw new Error('storage picker failed');
                return '/tmp/test-storage';
              case 'settings_export_workspace_snapshot':
                if (state.failures.exportSnapshot) throw new Error('snapshot export failed');
                return '.cloud-shell/backups/test-snapshot';
              case 'settings_restore_workspace_snapshot':
                if (state.failures.restoreSnapshot) throw new Error('snapshot restore failed');
                return null;
              case 'auth_pairing_snapshot':
                return structuredClone(state.pairing);
              case 'auth_reissue_pairing_token':
                state.pairing.status = 'Pairing secret rotated; old tokens are invalidated';
                state.pairing.setup_token = 'rotated-token';
                return structuredClone(state.pairing);
              case 'auth_issue_app_token': {
                const token = { id: `token-${state.pairing.app_tokens.length + 1}`, name: args.name, revoked: false };
                state.pairing.app_tokens.push(token);
                state.pairing.status = `Issued token for ${args.name}`;
                return structuredClone(state.pairing);
              }
              case 'auth_revoke_app_token':
                state.pairing.app_tokens.find((token) => token.id === args.tokenId).revoked = true;
                state.pairing.status = 'App token revoked';
                return structuredClone(state.pairing);
              case 'tunnel_preset_snapshot':
                if (state.failures.tunnelSnapshot) throw new Error('tunnel unavailable');
                return structuredClone(state.tunnel);
              case 'tunnel_apply_preset':
                if (state.failures.tunnelApply) throw new Error('tunnel apply failed');
                state.tunnel = {
                  ...state.tunnel,
                  mode: args.mode,
                  tailscale_hostname: args.tailscaleHostname,
                  status: 'connected',
                  external_url: `http://${args.tailscaleHostname || 'localhost'}:3000`,
                  details: 'mock connected',
                };
                return structuredClone(state.tunnel);
              case 'ai_snapshot':
                if (state.delayAiSnapshot) {
                  await new Promise((resolve) => {
                    api.resolveAiSnapshot = resolve;
                  });
                }
                if (state.failures.aiSnapshot) throw new Error('ai unavailable');
                return structuredClone(state.ai);
              case 'ai_save_config':
                state.ai = {
                  ...state.ai,
                  provider: args.provider,
                  base_url: args.baseUrl,
                  model: args.model || 'model-a',
                  api_key_configured: Boolean(state.ai.api_key_configured || args.apiKey),
                };
                state.ai.last_model = args.model;
                return structuredClone(state.ai);
              case 'ai_chat':
                state.ai.chat_requests.push(structuredClone(args.messages));
                return { reply: state.aiReplies[state.ai.replyIndex++ % state.aiReplies.length] };
              case 'ai_apply_suggested_schema': {
                if (state.failures.aiApply) throw new Error('schema apply failed');
                const schemaName = args.name.replaceAll('-', '_');
                const relativePath = `schemas/${schemaName}.schema.json`;
                if (!state.settings.schema_paths.includes(relativePath)) {
                  state.settings.schema_paths.push(relativePath);
                  state.files[relativePath] = args.schemaJson;
                  state.explorer.tables.push({
                    schema_name: schemaName,
                    title: args.name,
                    columns: ['id', 'name'],
                    rows: [],
                  });
                }
                state.explorer.active_table = schemaName;
                return relativePath;
              }
              case 'data_explorer_create_record': {
                if (!args.values.name.trim() || args.values.name === 'invalid') {
                  throw new Error('metadata failed validation: name: Missing field');
                }
                const row = { values: { id: args.values.id || `record-${Date.now()}`, ...args.values } };
                state.explorer.tables[0].rows.push(row);
                return null;
              }
              case 'data_explorer_update_record': {
                if (!args.values.name.trim() || args.values.name === 'invalid') {
                  throw new Error('metadata failed validation: name: Missing field');
                }
                const table = state.explorer.tables.find((item) => item.schema_name === args.tableName);
                const row = table.rows.find((item) => item.values.id === args.originalId);
                Object.assign(row.values, args.values);
                return null;
              }
              case 'data_explorer_delete_record': {
                if (state.failures.deleteRecord) throw new Error('record delete failed');
                const table = state.explorer.tables.find((item) => item.schema_name === args.tableName);
                table.rows = table.rows.filter((item) => item.values.id !== args.id);
                return null;
              }
              default:
                throw new Error(`Unhandled mock command: ${command}`);
            }
          },
        },
      };
    }, { state: bridge });

    await page.route('https://cdn.tailwindcss.com/**', (route) => route.abort());
    await page.goto('/');
    await page.waitForFunction(() => window.__coverageState?.calls.some((call) => call.command === 'dashboard_snapshot'));
    await use(page);
  },
});

function createBridge() {
  return {
    dashboard: {
      brand_name: 'UI Test App',
      primary_color: '#0ea5e9',
      custom_css: ':root { --brand-primary: #0ea5e9; }',
      cpu_usage: 10.5,
      memory_used: 1024,
      memory_total: 2048,
      disk_used: 4096,
      disk_total: 8192,
      storage_status: 'running',
      tunnel_status: 'connected',
      tunnel_url: 'http://127.0.0.1:3000',
      tunnel_backend: 'lan',
      tunnel_details: 'LAN address',
      daemon_status: 'running',
      explorer_status: 'ready',
    },
    failures: {
      dashboard: false,
      explorer: false,
      settings: false,
      tunnelSnapshot: false,
      tunnelApply: false,
      aiSnapshot: false,
      aiApply: false,
      listPacks: false,
      installPack: false,
      deleteRecord: false,
      createSchema: false,
      deleteSchema: false,
      restoreSchema: false,
      storagePicker: false,
      exportSnapshot: false,
      restoreSnapshot: false,
    },
    explorer: {
      active_table: 'items',
      tables: [
        {
          schema_name: 'items',
          title: 'Items',
          columns: ['id', 'name', 'category'],
          rows: [{ values: { id: 'item-1', name: 'First item', category: 'demo' } }],
        },
      ],
    },
    settings: {
      enabled: true,
      custom_css_path: 'styles/custom.css',
      cloud_config_path: 'cloud.config.json',
      schema_paths: ['schemas/items.schema.json'],
      onboarding_required: false,
    },
    delayAiSnapshot: false,
    files: {
      'styles/custom.css': ':root { --brand-primary: #0ea5e9; }',
      'cloud.config.json': JSON.stringify({
        branding: { name: 'UI Test App', primary_color: '#0ea5e9', logo_path: 'assets/logo.svg' },
        custom_css_path: 'styles/custom.css',
        storage_dir: '.cloud-shell/storage',
        schema_paths: ['schemas/items.schema.json'],
        custom_endpoints: [],
        cors_origins: [],
        app_packs: [],
        compatibility_routes: [],
        tunnel: { domain: 'localhost', subdomain: 'test', mode: 'lan' },
      }),
      'schemas/items.schema.json': JSON.stringify({
        title: 'Items',
        type: 'object',
        properties: {
          id: { type: 'string' },
          name: { type: 'string' },
          category: { type: 'string' },
        },
        required: ['name'],
        additionalProperties: true,
      }),
    },
    packs: [{ id: 'tracks', name: 'Tracks', description: 'Track pack' }],
    pairing: {
      status: 'Pairing secret ready',
      secret_path: '/tmp/auth.secret',
      setup_token: 'setup-token',
      qr_svg: '<svg aria-label="QR"></svg>',
      server_url: 'http://localhost:3000',
      app_tokens: [{ id: 'existing-token', name: 'Existing app', revoked: false }],
    },
    tunnel: {
      mode: 'lan',
      tailscale_hostname: null,
      cloudflared_token_configured: false,
      status: 'connected',
      external_url: 'http://127.0.0.1:3000',
      details: 'LAN address',
    },
    aiReplies: [
      '### albums.schema.json\n```json\n{"title":"Albums","type":"object","properties":{"id":{"type":"string"},"name":{"type":"string"}},"required":["name"]}\n```\n### photos.schema.json\n```json\n{"title":"Photos","type":"object","properties":{"id":{"type":"string"},"name":{"type":"string"}}}\n```',
    ],
    ai: {
      provider: 'openai',
      base_url: 'https://api.openai.com/v1',
      model: 'model-a',
      api_key_configured: true,
      models: ['model-a', 'model-b'],
      status: '2 model(s) available.',
      chat_requests: [],
      replyIndex: 0,
    },
  };
}

module.exports = { test, expect };
