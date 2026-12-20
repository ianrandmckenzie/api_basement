function renderEndpointRow(endpoint, index) {
  return `
    <div class="grid gap-3 rounded-2xl border border-white/10 bg-white/5 p-4" data-endpoint-index="${index}">
      <div class="grid items-start gap-3 lg:grid-cols-2">
        <label class="grid gap-2">
          <span class="settings-editor-label">Endpoint name</span>
          <input class="settings-editor-input" name="endpoint-name-${index}" value="${escapeHtml(endpoint.name || '')}" placeholder="Recent tracks" />
        </label>
        <label class="grid gap-2">
          <span class="settings-editor-label">Endpoint path</span>
          <input class="settings-editor-input" name="endpoint-path-${index}" value="${escapeHtml(endpoint.path || '')}" placeholder="/api/v1/tracks/recent" />
        </label>
        <label class="grid gap-2">
          <span class="settings-editor-label">Collection</span>
          <input class="settings-editor-input" name="endpoint-collection-${index}" value="${escapeHtml(endpoint.collection || '')}" placeholder="tracks" />
        </label>
        <label class="grid gap-2">
          <span class="settings-editor-label">Filter</span>
          <div class="grid gap-2 sm:grid-cols-2">
            <input class="settings-editor-input" name="endpoint-filter-field-${index}" value="${escapeHtml(endpoint.filterField || '')}" placeholder="field" />
            <input class="settings-editor-input" name="endpoint-filter-value-${index}" value="${escapeHtml(endpoint.filterValue || '')}" placeholder="value" />
          </div>
        </label>
        <label class="grid gap-2">
          <span class="settings-editor-label">Sort field</span>
          <input class="settings-editor-input" name="endpoint-sort-${index}" value="${escapeHtml(endpoint.sortField || '')}" placeholder="created_at" />
        </label>
        <label class="grid gap-2">
          <span class="settings-editor-label">Limit</span>
          <input class="settings-editor-input" type="number" min="1" max="1000" name="endpoint-limit-${index}" value="${escapeHtml(String(endpoint.limit || 10))}" />
        </label>
      </div>
      <div class="flex items-center justify-end">
        <button type="button" class="settings-toolbar-button" data-remove-endpoint="${index}">Remove</button>
      </div>
    </div>
  `;
}

function readSimpleCloudConfigDraftFromDom() {
  const form = document.getElementById('simple-cloud-config-form');
  const endpointRows = Array.from(form.querySelectorAll('[data-endpoint-index]')).map((row) => {
    const index = row.getAttribute('data-endpoint-index');
    const collection = form.querySelector(`[name="endpoint-collection-${index}"]`)?.value.trim() || '';
    const filterField = form.querySelector(`[name="endpoint-filter-field-${index}"]`)?.value.trim() || '';
    const filterValue = form.querySelector(`[name="endpoint-filter-value-${index}"]`)?.value.trim() || '';
    const sortField = form.querySelector(`[name="endpoint-sort-${index}"]`)?.value.trim() || '';
    const limit = Math.max(1, Math.min(1000, Number(form.querySelector(`[name="endpoint-limit-${index}"]`)?.value || 10)));
    let sqlQuery = '';
    if (collection) {
      const escapedCollection = collection.replaceAll('"', '""');
      const clauses = [];
      if (filterField) {
        clauses.push(`WHERE "${filterField.replaceAll('"', '""')}" = '${filterValue.replaceAll("'", "''")}'`);
      }
      if (sortField) {
        clauses.push(`ORDER BY "${sortField.replaceAll('"', '""')}" DESC`);
      }
      clauses.push(`LIMIT ${limit}`);
      sqlQuery = `SELECT * FROM "${escapedCollection}" ${clauses.join(' ')};`;
    }
    return {
      name: form.querySelector(`[name="endpoint-name-${index}"]`)?.value || '',
      method: 'GET',
      path: form.querySelector(`[name="endpoint-path-${index}"]`)?.value || '',
      collection,
      filterField,
      filterValue,
      sortField,
      limit,
      sql_query: sqlQuery,
    };
  });

  const schemaPaths = Array.from(form.querySelectorAll('[name="schema-path-item"]'))
    .map((input) => input.value.trim())
    .filter(Boolean);

  return {
    branding: {
      name: form.querySelector('[name="branding-name"]')?.value || 'Cloud Shell',
      primaryColor: form.querySelector('[name="branding-primary-color"]')?.value || '#0ea5e9',
      logoPath: form.querySelector('[name="branding-logo-path"]')?.value || 'assets/logo.svg',
    },
    customCssPath: form.querySelector('[name="custom-css-path"]')?.value || 'styles/custom.css',
    storageDir: form.querySelector('[name="storage-dir"]')?.value || '.cloud-shell/storage',
    schemaPaths,
    endpoints: endpointRows,
    tunnel: {
      domain: form.querySelector('[name="tunnel-domain"]')?.value || '',
      subdomain: form.querySelector('[name="tunnel-subdomain"]')?.value || '',
      mode: form.querySelector('[name="tunnel-mode"]')?.value || 'lan',
      tailscaleHostname: form.querySelector('[name="tailscale-hostname"]')?.value || '',
      cloudflaredToken: form.querySelector('[name="cloudflared-token"]')?.value || '',
    },
    corsOrigins: simpleCloudConfigDraft?.corsOrigins || [],
    appPacks: simpleCloudConfigDraft?.appPacks || [],
    compatibilityRoutes: simpleCloudConfigDraft?.compatibilityRoutes || [],
  };
}

async function renderSimpleCloudConfigSection() {
  const { path } = settingsSectionDefinition('cloud-config');
  if (!simpleCloudConfigDraft) {
    const contents = await loadSettingsContent(path);
    simpleCloudConfigDraft = readSimpleCloudConfig(contents);
  }

  const schemaPaths = settingsSnapshot?.schema_paths ?? [];

  settingsContentNode.innerHTML = `
    <form id="simple-cloud-config-form" class="grid gap-5">
      <div class="grid gap-4 lg:grid-cols-2">
        <label class="grid gap-2">
          <span class="settings-editor-label">Brand name</span>
          <input class="settings-editor-input" name="branding-name" value="${escapeHtml(simpleCloudConfigDraft.branding.name)}" />
        </label>
        <label class="grid gap-2">
          <span class="settings-editor-label">Logo path</span>
          <input class="settings-editor-input" name="branding-logo-path" value="${escapeHtml(simpleCloudConfigDraft.branding.logoPath)}" />
        </label>
        <label class="grid gap-2">
          <span class="settings-editor-label">Primary color</span>
          <input class="settings-editor-input" type="color" name="branding-primary-color" value="${escapeHtml(simpleCloudConfigDraft.branding.primaryColor)}" />
        </label>
        <label class="grid gap-2">
          <span class="settings-editor-label">Custom CSS path</span>
          <input class="settings-editor-input" name="custom-css-path" value="${escapeHtml(simpleCloudConfigDraft.customCssPath)}" />
        </label>
        <label class="grid gap-2">
          <span class="settings-editor-label">Storage directory</span>
          <div class="flex gap-2">
            <input id="settings-storage-dir" class="settings-editor-input flex-1" name="storage-dir" value="${escapeHtml(simpleCloudConfigDraft.storageDir)}" />
            <button id="settings-browse-storage" type="button" class="settings-toolbar-button whitespace-nowrap">Browse...</button>
          </div>
        </label>
      </div>

      <div class="grid gap-4 rounded-2xl border border-white/10 bg-white/5 p-4">
        <div class="flex items-center justify-between gap-3">
          <div>
            <p class="settings-editor-label">Cloud config</p>
            <p class="mt-2 text-sm text-slate-400">Branding stays visible here, and the submenu switches the lower editor.</p>
          </div>
        </div>

        <div class="grid gap-4 rounded-2xl border border-white/10 bg-slate-950/60 p-4">
          <div>
            <p class="settings-editor-label">Workspace snapshot</p>
            <p class="mt-2 text-sm text-slate-400">Export config, schemas, CSS, and local state so you can restore the workspace later.</p>
          </div>
          <div class="grid gap-3 lg:grid-cols-[1fr_auto_auto] lg:items-center">
            <input class="settings-editor-input" name="workspace-snapshot-path" value="${escapeHtml(workspaceSnapshotPath)}" placeholder=".cloud-shell/backups/172..." />
            <button id="settings-export-snapshot-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Export snapshot</button>
            <button id="settings-restore-snapshot-button" type="button" class="settings-toolbar-button">Restore snapshot</button>
          </div>
        </div>
      </div>

      <div class="flex flex-wrap gap-3">
        <button id="settings-save-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Save config</button>
      </div>
    </form>
  `;

  const settingsBrowseStorageButton = document.getElementById('settings-browse-storage');
  settingsBrowseStorageButton?.addEventListener('click', async () => {
    try {
      const selected = await invoke('settings_pick_storage_directory');
      if (selected) {
        const storageInput = document.getElementById('settings-storage-dir');
        if (storageInput) {
          storageInput.value = selected;
        }
      }
    } catch (error) {
      setSettingsStatus(String(error), 'error');
    }
  });

  document.getElementById('settings-save-button').addEventListener('click', () => {
    const draft = readSimpleCloudConfigDraftFromDom();
    saveSettingsContent(path, buildCloudConfigJsonFromSimpleForm(draft, draft.schemaPaths, draft.endpoints), 'Cloud config saved.').catch((error) => {
      setSettingsStatus(String(error), 'error');
    });
  });

  document.getElementById('settings-export-snapshot-button').addEventListener('click', async () => {
    try {
      const snapshotPath = await invoke('settings_export_workspace_snapshot');
      workspaceSnapshotPath = snapshotPath;
      setSettingsStatus(`Exported snapshot to ${snapshotPath}.`, 'success');
      await renderSimpleCloudConfigSection();
    } catch (error) {
      setSettingsStatus(String(error), 'error');
    }
  });

  document.getElementById('settings-restore-snapshot-button').addEventListener('click', async () => {
    try {
      const form = document.getElementById('simple-cloud-config-form');
      const snapshotPath = form.querySelector('[name="workspace-snapshot-path"]')?.value?.trim() || workspaceSnapshotPath;

      if (!snapshotPath) {
        setSettingsStatus('Export a snapshot first or paste a snapshot path.', 'error');
        return;
      }

      await invoke('settings_restore_workspace_snapshot', {
        snapshotPath,
      });

      workspaceSnapshotPath = snapshotPath;
      simpleCloudConfigDraft = null;
      simpleSchemaDraft = null;
      settingsSnapshot = await invoke('settings_snapshot');
      setSettingsStatus(`Restored snapshot from ${snapshotPath}.`, 'success');
      await refreshDashboard();
      await renderSettingsView();
    } catch (error) {
      setSettingsStatus(String(error), 'error');
    }
  });

}

