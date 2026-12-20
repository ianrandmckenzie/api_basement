const { test, expect } = require('./fixtures');

test('top navigation exposes dashboard, data, pairing, settings, and AI in order', async ({ app }) => {
  const labels = await app.locator('header nav button').allTextContents();
  expect(labels).toEqual(['Dashboard', 'Data', 'Pairing', 'Settings', 'AI Assistant']);

  await app.getByRole('button', { name: 'Pairing', exact: true }).click();
  await expect(app.locator('#pairing-status-value')).toHaveText('Pairing secret ready');
  await expect(app.locator('#settings-sidebar-shell')).toHaveClass(/hidden/);

  await app.getByRole('button', { name: 'AI Assistant', exact: true }).click();
  await expect(app.locator('#ai-chat-input')).toBeVisible();
  await app.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(app.locator('#settings-shell')).toBeVisible();
  expect(await app.locator('#settings-sidebar-shell').evaluate((node) => getComputedStyle(node).position)).toBe('sticky');
});

test('pairing view issues, revokes, copies, and rotates tokens', async ({ app, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await app.getByRole('button', { name: 'Pairing', exact: true }).click();
  await app.getByRole('button', { name: 'Issue named token' }).click();
  await expect(app.locator('#settings-status')).toHaveText('Enter a name for the app token.');
  await app.locator('#pairing-app-name').fill('Phone');
  await app.getByRole('button', { name: 'Issue named token' }).click();
  await expect(app.locator('#pairing-status-value')).toHaveText('Issued token for Phone');
  await expect(app.locator('#pairing-app-token-list')).toContainText('Phone');

  await app.locator('[data-revoke-app-token]').last().click();
  await expect(app.locator('#pairing-app-token-list')).toContainText('Phone');
  await app.getByRole('button', { name: 'Copy server URL' }).click();
  expect(await app.evaluate(() => navigator.clipboard.readText())).toBe('http://localhost:3000');
  await app.getByRole('button', { name: 'Copy API token' }).click();
  expect(await app.evaluate(() => navigator.clipboard.readText())).toBe('setup-token');
  await app.getByRole('button', { name: 'Generate token' }).click();
  await expect(app.locator('#settings-status')).toHaveText('Generated a fresh setup token.');

  await app.getByRole('button', { name: 'Rotate secret and reissue' }).click();
  await expect(app.locator('#pairing-setup-token')).toHaveValue('rotated-token');
  await expect(app.locator('#pairing-status-value')).toContainText('old tokens are invalidated');
});

test('schema path and schema lifecycle controls validate and persist changes', async ({ app }) => {
  await app.getByRole('button', { name: 'Settings', exact: true }).click();
  await app.locator('[data-settings-section="data-schemas"]').click();

  await app.getByRole('button', { name: 'Add path' }).click();
  await expect(app.locator('[name="schema-path-item"]')).toHaveCount(2);
  await app.locator('[data-remove-schema-path]').last().click();
  await expect(app.locator('[name="schema-path-item"]')).toHaveCount(1);

  await app.locator('[data-app-pack="tracks"]').click();
  await expect(app.locator('#settings-status')).toContainText('Installed tracks App Pack');
  await app.locator('[data-remove-schema-field]').last().click();
  await expect(app.locator('[data-schema-field-index]')).toHaveCount(2);
  await app.getByRole('button', { name: 'Restore version' }).click();
  await expect(app.locator('#settings-status')).toContainText('restored');

  await app.getByRole('button', { name: 'Add', exact: true }).click();
  await expect(app.locator('#settings-status')).toHaveText('Enter a schema name first.');
  await app.locator('#settings-new-schema-name').fill('Albums');
  await app.getByRole('button', { name: 'Add', exact: true }).click();
  await expect(app.locator('#settings-status')).toContainText('Created schemas/albums.schema.json');
  await app.getByRole('button', { name: 'Delete schema' }).click();
  await expect(app.locator('#settings-status')).toContainText('Deleted schemas/albums.schema.json');
});

test('schema controls handle empty paths, missing selections, and App Pack failures', async ({ app }) => {
  await app.evaluate(() => {
    window.__coverageState.state.settings.schema_paths = [];
    window.__coverageState.state.packs = [];
  });
  await app.getByRole('button', { name: 'Data', exact: true }).click();
  await app.getByRole('button', { name: 'Refresh', exact: true }).click();
  await app.getByRole('button', { name: 'Settings', exact: true }).click();
  await app.locator('[data-settings-section="data-schemas"]').click();
  await expect(app.locator('#settings-schema-select')).toContainText('No schemas yet');
  await expect(app.locator('#app-pack-list')).toContainText('No App Pack JSON files found');
  await app.getByRole('button', { name: 'Save schema' }).click();
  await expect(app.locator('#settings-status')).toHaveText('Choose a schema first.');
  await app.getByRole('button', { name: 'Restore version' }).click();
  await expect(app.locator('#settings-status')).toHaveText('Choose a schema first.');
  await app.getByRole('button', { name: 'Delete schema' }).click();
  await expect(app.locator('#settings-status')).toHaveText('Choose a schema first.');

  await app.evaluate(() => {
    window.__coverageState.state.settings.schema_paths = ['schemas/items.schema.json'];
    window.__coverageState.state.packs = [{ id: 'tracks', name: 'Tracks', description: 'Track pack' }];
    window.__coverageState.state.failures.listPacks = true;
  });
  await app.locator('[data-settings-section="cloud-config"]').click();
  await app.locator('[data-settings-section="data-schemas"]').click();
  await expect(app.locator('#app-pack-list')).toContainText('app pack list failed');

  await app.evaluate(() => {
    window.__coverageState.state.failures.listPacks = false;
    window.__coverageState.state.failures.installPack = true;
  });
  await app.locator('[data-settings-section="cloud-config"]').click();
  await app.locator('[data-settings-section="data-schemas"]').click();
  await app.locator('[data-app-pack="tracks"]').click();
  await expect(app.locator('#settings-status')).toHaveText('Error: app pack install failed');
});

test('settings supports schema paths, tunnel presets, and endpoint visual building', async ({ app }) => {
  await app.getByRole('button', { name: 'Settings', exact: true }).click();
  await app.locator('[data-settings-section="data-schemas"]').click();
  await expect(app.locator('#settings-schema-select')).toHaveValue('schemas/items.schema.json');
  await app.locator('#settings-add-field-button').click();
  await expect(app.locator('[data-schema-field-index]')).toHaveCount(4);
  await app.locator('#settings-save-button').click();
  await expect(app.locator('#settings-status')).toHaveText('Schema paths saved.');

  await app.locator('[data-settings-section="tunneling"]').click();
  await app.locator('#tunnel-preset').selectOption('tailscale');
  await app.locator('#tailscale-hostname').fill('device.tailnet.ts.net');
  await app.getByRole('button', { name: 'Connect preset' }).click();
  await expect(app.locator('#tunnel-preset-status')).toContainText('connected');
  await expect(app.locator('#tunnel-preset-url')).toHaveText('http://device.tailnet.ts.net:3000');

  await app.locator('[data-settings-section="custom-endpoints"]').click();
  await app.getByRole('button', { name: 'Add endpoint' }).click();
  await expect(app.locator('[data-endpoint-index]')).toHaveCount(1);
  await app.locator('[name="endpoint-collection-0"]').fill('items');
  await app.locator('[name="endpoint-filter-field-0"]').fill('category');
  await app.locator('[name="endpoint-filter-value-0"]').fill('demo');
  await app.getByRole('button', { name: 'Save endpoints' }).click();
  const written = await app.evaluate(() => window.__coverageState.calls.filter((call) => call.command === 'settings_write_file').at(-1));
  const writtenConfig = JSON.parse(written.args.contents);
  expect(writtenConfig.custom_endpoints[0].sql_query).toContain("WHERE \"category\" = 'demo'");

  await app.locator('[data-remove-endpoint]').click();
  await expect(app.locator('[data-endpoint-index]')).toHaveCount(0);
});

test('cloud config browser and workspace snapshot controls persist selections', async ({ app }) => {
  await app.getByRole('button', { name: 'Settings', exact: true }).click();
  await app.locator('[data-settings-section="cloud-config"]').click();
  await app.getByRole('button', { name: 'Browse...' }).click();
  await expect(app.locator('#settings-storage-dir')).toHaveValue('/tmp/test-storage');
  await app.getByRole('button', { name: 'Save config' }).click();
  await expect(app.locator('#settings-status')).toHaveText('Cloud config saved.');
  await app.getByRole('button', { name: 'Restore snapshot' }).click();
  await expect(app.locator('#settings-status')).toHaveText('Export a snapshot first or paste a snapshot path.');
  await app.getByRole('button', { name: 'Export snapshot' }).click();
  await expect(app.locator('[name="workspace-snapshot-path"]')).toHaveValue('.cloud-shell/backups/test-snapshot');
  await app.getByRole('button', { name: 'Restore snapshot' }).click();
  await expect(app.locator('#settings-status')).toContainText('Restored snapshot from');
});

test('settings command errors remain visible in schema and cloud editors', async ({ app }) => {
  await app.getByRole('button', { name: 'Settings', exact: true }).click();
  await app.locator('[data-settings-section="data-schemas"]').click();

  await app.evaluate(() => {
    window.__coverageState.state.failures.restoreSchema = true;
  });
  await app.getByRole('button', { name: 'Restore version' }).click();
  await expect(app.locator('#settings-status')).toHaveText('Error: schema restore failed');

  await app.evaluate(() => {
    window.__coverageState.state.failures.createSchema = true;
  });
  await app.locator('#settings-new-schema-name').fill('Broken');
  await app.getByRole('button', { name: 'Add', exact: true }).click();
  await expect(app.locator('#settings-status')).toHaveText('Error: schema create failed');

  await app.evaluate(() => {
    window.__coverageState.state.failures.deleteSchema = true;
  });
  await app.getByRole('button', { name: 'Delete schema' }).click();
  await expect(app.locator('#settings-status')).toHaveText('Error: schema delete failed');

  await app.locator('[data-settings-section="cloud-config"]').click();
  await app.evaluate(() => {
    window.__coverageState.state.failures.storagePicker = true;
  });
  await app.getByRole('button', { name: 'Browse...' }).click();
  await expect(app.locator('#settings-status')).toHaveText('Error: storage picker failed');

  await app.evaluate(() => {
    window.__coverageState.state.failures.exportSnapshot = true;
  });
  await app.getByRole('button', { name: 'Export snapshot' }).click();
  await expect(app.locator('#settings-status')).toHaveText('Error: snapshot export failed');

  await app.locator('[name="workspace-snapshot-path"]').fill('snapshot');
  await app.evaluate(() => {
    window.__coverageState.state.failures.restoreSnapshot = true;
  });
  await app.getByRole('button', { name: 'Restore snapshot' }).click();
  await expect(app.locator('#settings-status')).toHaveText('Error: snapshot restore failed');
});

test('tunnel settings save, snapshot failure, and apply failure are visible', async ({ app }) => {
  await app.getByRole('button', { name: 'Settings', exact: true }).click();
  await app.locator('[data-settings-section="tunneling"]').click();
  await app.locator('[name="tunnel-domain"]').fill('example.test');
  await app.locator('[name="tunnel-subdomain"]').fill('home');
  await app.locator('#tunnel-save-button').click();
  await expect(app.locator('#settings-status')).toHaveText('Tunneling settings saved.');

  await app.evaluate(() => {
    window.__coverageState.state.failures.tunnelSnapshot = true;
  });
  await app.locator('[data-settings-section="cloud-config"]').click();
  await app.locator('[data-settings-section="tunneling"]').click();
  await expect(app.locator('#tunnel-preset-status')).toContainText('tunnel unavailable');

  await app.evaluate(() => {
    window.__coverageState.state.failures.tunnelApply = true;
  });
  await app.locator('#tunnel-connect-button').click();
  await expect(app.locator('#tunnel-preset-status')).toHaveText('Error: tunnel apply failed');
  await expect(app.locator('#settings-status')).toHaveText('Error: tunnel apply failed');
});

test('settings supports advanced editors and the disabled blank state', async ({ app }) => {
  await app.getByRole('button', { name: 'Settings', exact: true }).click();
  await app.getByRole('button', { name: 'Advanced' }).click();
  await expect(app.locator('#settings-editor-textarea')).toContainText('--brand-primary');
  await app.locator('[data-settings-section="data-schemas"]').click();
  await expect(app.locator('#settings-new-schema-name')).toBeVisible();
  await app.locator('[data-settings-section="cloud-config"]').click();
  await expect(app.locator('#settings-editor-textarea')).toContainText('custom_css_path');

  await app.getByRole('button', { name: 'Data', exact: true }).click();
  await app.evaluate(() => {
    window.__coverageState.state.settings.enabled = false;
  });
  await app.getByRole('button', { name: 'Refresh', exact: true }).click();
  await app.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(app.locator('#settings-blank-state')).not.toHaveClass(/hidden/);
  await expect(app.locator('#settings-shell')).toHaveClass(/hidden/);
});

test('AI config persists model changes and Enter sends chat', async ({ app }) => {
  await app.getByRole('button', { name: 'AI Assistant', exact: true }).click();
  await app.getByRole('button', { name: 'AI Configuration' }).click();
  await expect(app.locator('#ai-config-modal')).toBeVisible();
  await app.locator('#ai-provider').selectOption('ollama');
  await expect(app.locator('#ai-base-url')).toHaveValue('http://127.0.0.1:11434');
  await app.locator('#ai-model').selectOption('model-b');
  await expect(app.locator('#settings-status')).toContainText('Saved AI model model-b');
  await app.locator('#ai-save-config').click();

  await app.locator('#ai-chat-input').fill('Create album and photo schemas');
  await app.locator('#ai-chat-input').press('Enter');
  await expect(app.locator('[data-schema-proposals="1"]')).toBeVisible();
  const request = await app.evaluate(() => window.__coverageState.state.ai.chat_requests.at(-1));
  expect(request.at(-1)).toEqual({ role: 'user', content: 'Create album and photo schemas' });
});

test('AI navigation clears settings immediately and ignores stale snapshots', async ({ app }) => {
  await app.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(app.locator('#simple-styles-form')).toBeVisible();

  await app.evaluate(() => {
    window.__coverageState.state.delayAiSnapshot = true;
  });

  await app.getByRole('button', { name: 'AI Assistant', exact: true }).click();
  await expect(app.locator('#settings-content')).toHaveText('Loading AI assistant...');
  await expect(app.locator('#simple-styles-form')).toHaveCount(0);

  await app.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(app.locator('#simple-styles-form')).toBeVisible();
  await app.evaluate(() => window.__coverageState.resolveAiSnapshot());
  await expect(app.locator('#simple-styles-form')).toBeVisible();
  await expect(app.locator('#ai-chat-input')).toHaveCount(0);
});

test('AI configuration modal closes and handles provider response failures', async ({ app }) => {
  await app.getByRole('button', { name: 'AI Assistant', exact: true }).click();
  await app.getByRole('button', { name: 'AI Configuration' }).click();
  await app.locator('#ai-config-close').click();
  await expect(app.locator('#ai-config-modal')).toHaveClass(/hidden/);
  await expect(app.locator('#ai-config-modal')).not.toHaveClass(/flex/);
  await app.evaluate(() => {
    window.__coverageState.state.aiReplies.unshift('Plain response without a schema.');
  });
  await app.locator('#ai-chat-input').fill('Give me a plain answer');
  await app.locator('#ai-chat-send').click();
  await expect(app.locator('#ai-chat-messages')).toContainText('Plain response without a schema.');
  await expect(app.locator('[data-schema-proposals]')).toHaveCount(0);
});

test('AI fallback configuration and schema apply errors are surfaced', async ({ app }) => {
  await app.evaluate(() => {
    window.__coverageState.state.failures.aiSnapshot = true;
  });
  await app.getByRole('button', { name: 'AI Assistant', exact: true }).click();
  await expect(app.locator('#ai-config-modal')).toHaveClass(/flex/);
  await expect(app.locator('#ai-model-status')).toHaveText('Configure a provider to begin.');
  await app.locator('#ai-config-close').click();

  await app.evaluate(() => {
    window.__coverageState.state.failures.aiSnapshot = false;
    window.__coverageState.state.failures.aiApply = true;
  });
  await app.locator('#ai-chat-input').fill('Try applying a schema');
  await app.locator('#ai-chat-send').click();
  await app.locator('[data-accept-ai-schema]').first().click();
  await expect(app.locator('#settings-status')).toHaveText('Error: schema apply failed');
});

test('AI proposals support individual accept and deny', async ({ app }) => {
  await app.getByRole('button', { name: 'AI Assistant', exact: true }).click();
  await app.locator('#ai-chat-input').fill('Propose schemas');
  await app.locator('#ai-chat-send').click();
  await expect(app.locator('[data-accept-ai-schema]')).toHaveCount(2);

  await app.locator('[data-accept-ai-schema]').first().click();
  await expect(app.locator('[data-schema-proposals="1"]')).toContainText('Accepted and applied');
  await app.locator('[data-deny-ai-schema]').click();
  await expect(app.locator('[data-schema-proposals="1"]')).toContainText('Denied: Photos');

  const added = await app.evaluate(() => window.__coverageState.state.explorer.tables.map((table) => table.schema_name));
  expect(added).toContain('albums');
});

test('AI proposals support accept all with refreshed data', async ({ app }) => {
  await app.getByRole('button', { name: 'AI Assistant', exact: true }).click();
  await app.locator('#ai-chat-input').fill('Accept everything');
  await app.locator('#ai-chat-send').click();
  await app.locator('[data-accept-all-ai-schemas]').click();
  await expect(app.locator('#settings-status')).toHaveText('Processed all schema proposals.');
  await app.getByRole('button', { name: 'Data', exact: true }).click();
  await expect(app.locator('#table-tabs')).toContainText('albums');
  await expect(app.locator('#table-tabs')).toContainText('photos');
});

test('AI proposals support deny all', async ({ app }) => {
  await app.getByRole('button', { name: 'AI Assistant', exact: true }).click();
  await app.locator('#ai-chat-input').fill('Deny these');
  await app.locator('#ai-chat-send').click();
  await app.locator('[data-deny-all-ai-schemas]').click();
  await expect(app.locator('#settings-status')).toHaveText('Denied all pending schema proposals.');
  await expect(app.locator('[data-schema-proposals="1"]')).toContainText('Denied: Albums');
  await expect(app.locator('[data-schema-proposals="1"]')).toContainText('Denied: Photos');
});

test('record create, validation highlighting, update, and delete refresh the table', async ({ app }) => {
  await app.getByRole('button', { name: 'Data', exact: true }).click();
  await app.getByRole('button', { name: 'New', exact: true }).click();
  await app.locator('#record-editor [name="name"]').fill('invalid');
  await app.locator('#save-record-button').click();
  await expect(app.locator('#record-editor [name="name"]')).toHaveClass(/ring-rose-400/);
  await expect(app.locator('#record-status')).toContainText('metadata failed validation');

  await app.locator('#record-editor [name="name"]').fill('Created item');
  await app.locator('#save-record-button').click();
  await expect(app.locator('#rows')).toContainText('Created item');

  await app.locator('#rows').getByText('Created item', { exact: true }).click();
  await app.locator('#record-editor [name="name"]').fill('Updated item');
  await app.locator('#save-record-button').click();
  await expect(app.locator('#rows')).toContainText('Updated item');

  await app.locator('#rows').getByText('Updated item', { exact: true }).click();
  await app.getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(app.locator('#rows')).not.toContainText('Updated item');

  await app.evaluate(() => {
    window.__coverageState.state.failures.deleteRecord = true;
  });
  await app.locator('#rows').getByText('First item', { exact: true }).click();
  await app.getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(app.locator('#record-status')).toHaveText('Error: record delete failed');
});

test('data explorer search, sorting, and pagination refresh the visible rows', async ({ app }) => {
  await app.evaluate(() => {
    window.__coverageState.state.explorer.tables[0].rows = Array.from({ length: 12 }, (_, index) => ({
      values: { id: `row-${index + 1}`, name: `Item ${index + 1}`, category: index % 2 ? 'odd' : 'even' },
    }));
  });
  await app.getByRole('button', { name: 'Data', exact: true }).click();
  await app.getByRole('button', { name: 'Refresh', exact: true }).click();
  await expect(app.locator('#row-count')).toHaveText('12 rows');
  await app.locator('#explorer-next-page-button').click();
  await expect(app.locator('#explorer-page-summary')).toContainText('Page 2 of 2');
  await app.locator('#explorer-search').fill('Item 12');
  await expect(app.locator('#row-count')).toHaveText('1 of 12 rows');
  await app.locator('#explorer-reset-button').click();
  await app.locator('[data-sort-column="name"]').click();
  await app.locator('[data-sort-column="name"]').click();
  await expect(app.locator('#columns')).toContainText('name ↓');
});

test('data explorer handles table switching, empty results, empty tables, and modal navigation', async ({ app }) => {
  await app.evaluate(() => {
    window.__coverageState.state.explorer.tables.push({
      schema_name: 'empty',
      title: 'Empty',
      columns: ['id', 'name'],
      rows: [],
    });
  });
  await app.getByRole('button', { name: 'Data', exact: true }).click();
  await app.getByRole('button', { name: 'Refresh', exact: true }).click();
  await app.locator('[data-table="empty"]').click();
  await expect(app.locator('#rows')).toContainText('This table has no rows yet.');
  await app.locator('[data-table="items"]').click();
  await app.locator('[data-edit-record="item-1"]').click();
  await app.getByRole('button', { name: 'Pairing', exact: true }).click();
  await expect(app.locator('#record-modal')).toHaveClass(/hidden/);

  await app.getByRole('button', { name: 'Data', exact: true }).click();
  await app.locator('#explorer-search').fill('not-present');
  await expect(app.locator('#rows')).toContainText('No rows match your search.');
  await app.locator('#explorer-reset-button').click();

  await app.evaluate(() => {
    window.__coverageState.state.explorer.tables = [];
  });
  await app.getByRole('button', { name: 'Refresh', exact: true }).click();
  await expect(app.locator('#schema-title')).toHaveText('No tables configured');
  await app.getByRole('button', { name: 'New', exact: true }).click();
  await expect(app.locator('#record-status')).toHaveText('Error: No table is available.');
});

test('dashboard and explorer refresh failures are displayed without breaking navigation', async ({ app }) => {
  await app.getByRole('button', { name: 'Data', exact: true }).click();
  await app.evaluate(() => {
    window.__coverageState.state.failures.dashboard = true;
    window.__coverageState.state.failures.explorer = true;
  });
  await app.getByRole('button', { name: 'Refresh', exact: true }).click();
  await expect(app.locator('#explorer-banner')).toContainText('explorer unavailable');
  await expect(app.locator('#rows')).toContainText('Failed to load explorer snapshot.');
  await expect(app.locator('#daemon-health')).toHaveText('failed');
  await app.getByRole('button', { name: 'Dashboard', exact: true }).click();
  await expect(app.locator('#dashboard-view')).not.toHaveClass(/hidden/);
});

test('onboarding launches from a required settings snapshot', async ({ app }) => {
  await app.getByRole('button', { name: 'Data', exact: true }).click();
  await app.evaluate(() => {
    window.__coverageState.state.settings.onboarding_required = true;
  });
  await app.getByRole('button', { name: 'Refresh', exact: true }).click();
  await expect(app.locator('#onboarding-modal')).toHaveClass(/flex/);
  await expect(app.locator('#onboarding-title')).toHaveText('Name & Theme');
});
