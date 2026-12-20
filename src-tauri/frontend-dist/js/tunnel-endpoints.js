async function renderTunnelingSection() {
  if (!simpleCloudConfigDraft) {
    const contents = await loadSettingsContent(settingsSectionDefinition('cloud-config').path);
    simpleCloudConfigDraft = readSimpleCloudConfig(contents);
  }

  settingsContentNode.innerHTML = `
    <form id="tunneling-settings-form" class="grid gap-5">
      <div class="grid gap-4 lg:grid-cols-2">
        <label class="grid gap-2">
          <span class="settings-editor-label">Tunnel domain</span>
          <input class="settings-editor-input" name="tunnel-domain" value="${escapeHtml(simpleCloudConfigDraft.tunnel.domain)}" />
        </label>
        <label class="grid gap-2">
          <span class="settings-editor-label">Tunnel subdomain</span>
          <input class="settings-editor-input" name="tunnel-subdomain" value="${escapeHtml(simpleCloudConfigDraft.tunnel.subdomain)}" />
        </label>
      </div>
      <div class="grid gap-4 lg:grid-cols-2">
        <label class="grid gap-2">
          <span class="settings-editor-label">Preset</span>
          <select id="tunnel-preset" class="settings-editor-input" name="tunnel-mode">
            <option value="lan" ${simpleCloudConfigDraft.tunnel.mode === 'lan' ? 'selected' : ''}>Home Wi-Fi / LAN</option>
            <option value="tailscale" ${simpleCloudConfigDraft.tunnel.mode === 'tailscale' ? 'selected' : ''}>Tailscale</option>
            <option value="cloudflared" ${simpleCloudConfigDraft.tunnel.mode === 'cloudflared' ? 'selected' : ''}>Cloudflare Tunnel</option>
          </select>
        </label>
        <label class="grid gap-2">
          <span class="settings-editor-label">Tailscale hostname</span>
          <input id="tailscale-hostname" class="settings-editor-input" name="tailscale-hostname" value="${escapeHtml(simpleCloudConfigDraft.tunnel.tailscaleHostname)}" placeholder="device.tailnet.ts.net" />
        </label>
        <label class="grid gap-2 lg:col-span-2">
          <span class="settings-editor-label">Cloudflare Tunnel token</span>
          <input id="cloudflared-token" class="settings-editor-input" name="cloudflared-token" type="password" value="${escapeHtml(simpleCloudConfigDraft.tunnel.cloudflaredToken)}" placeholder="Paste tunnel token" />
        </label>
      </div>
      <div class="grid gap-3 rounded-2xl border border-white/10 bg-slate-950/60 p-4">
        <p class="settings-editor-label">Live status</p>
        <p id="tunnel-preset-status" class="text-sm text-slate-300">Loading tunnel status...</p>
        <p id="tunnel-preset-url" class="break-all text-sm text-cyan-300"></p>
      </div>
      <div class="flex flex-wrap gap-3">
        <button id="tunnel-save-button" type="button" class="settings-toolbar-button">Save settings</button>
        <button id="tunnel-connect-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Connect preset</button>
      </div>
    </form>
  `;

  invoke('tunnel_preset_snapshot')
    .then((snapshot) => {
      document.getElementById('tunnel-preset-status').textContent = `${snapshot.status} · ${snapshot.details || ''}`;
      document.getElementById('tunnel-preset-url').textContent = snapshot.external_url || '';
      if (snapshot.mode) document.getElementById('tunnel-preset').value = snapshot.mode;
      if (snapshot.tailscale_hostname) document.getElementById('tailscale-hostname').value = snapshot.tailscale_hostname;
    })
    .catch((error) => {
      document.getElementById('tunnel-preset-status').textContent = String(error);
    });

  document.getElementById('tunnel-save-button').addEventListener('click', () => {
    const form = document.getElementById('tunneling-settings-form');
    simpleCloudConfigDraft.tunnel = {
      domain: form.querySelector('[name="tunnel-domain"]')?.value || '',
      subdomain: form.querySelector('[name="tunnel-subdomain"]')?.value || '',
      mode: form.querySelector('[name="tunnel-mode"]')?.value || 'lan',
      tailscaleHostname: form.querySelector('[name="tailscale-hostname"]')?.value || '',
      cloudflaredToken: form.querySelector('[name="cloudflared-token"]')?.value || '',
    };
    saveSettingsContent(
      settingsSectionDefinition('cloud-config').path,
      buildCloudConfigJsonFromSimpleForm(
        simpleCloudConfigDraft,
        simpleCloudConfigDraft.schemaPaths,
        simpleCloudConfigDraft.endpoints
      ),
      'Tunneling settings saved.'
    ).catch((error) => setSettingsStatus(String(error), 'error'));
  });

  document.getElementById('tunnel-connect-button').addEventListener('click', async () => {
    try {
      const form = document.getElementById('tunneling-settings-form');
      const snapshot = await invoke('tunnel_apply_preset', {
        mode: form.querySelector('[name="tunnel-mode"]')?.value || 'lan',
        tailscaleHostname: form.querySelector('[name="tailscale-hostname"]')?.value || null,
        cloudflaredToken: form.querySelector('[name="cloudflared-token"]')?.value || null,
      });
      document.getElementById('tunnel-preset-status').textContent = `${snapshot.status} · ${snapshot.details || ''}`;
      document.getElementById('tunnel-preset-url').textContent = snapshot.external_url || '';
      setSettingsStatus(`Tunnel preset applied.`, 'success');
      await refreshDashboard();
    } catch (error) {
      setSettingsStatus(String(error), 'error');
      document.getElementById('tunnel-preset-status').textContent = String(error);
    }
  });
}

async function renderCustomEndpointsSection() {
  if (!simpleCloudConfigDraft) {
    const contents = await loadSettingsContent(settingsSectionDefinition('cloud-config').path);
    simpleCloudConfigDraft = readSimpleCloudConfig(contents);
  }
  settingsContentNode.innerHTML = `
    <div class="grid gap-5">
      <div class="flex items-center justify-between gap-3">
        <div>
          <p class="settings-editor-label">Custom endpoints</p>
          <p class="mt-2 text-sm text-slate-400">Create SQL-backed API routes without editing raw JSON.</p>
        </div>
        <button id="settings-add-endpoint-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Add endpoint</button>
      </div>
      <div id="simple-endpoint-list" class="grid gap-4"></div>
      <button id="settings-save-endpoints-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Save endpoints</button>
    </div>
  `;
  const endpointListNode = document.getElementById('simple-endpoint-list');
  endpointListNode.innerHTML = simpleCloudConfigDraft.endpoints.length
    ? simpleCloudConfigDraft.endpoints.map((endpoint, index) => renderEndpointRow(endpoint, index)).join('')
    : '<div class="rounded-2xl border border-dashed border-white/15 px-4 py-6 text-sm text-slate-400">No custom endpoints yet.</div>';

  document.getElementById('settings-add-endpoint-button').addEventListener('click', async () => {
    const draft = {
      ...simpleCloudConfigDraft,
      endpoints: [...simpleCloudConfigDraft.endpoints],
    };
    simpleCloudConfigDraft = {
      ...draft,
      endpoints: [...draft.endpoints, {
        name: 'Recent items',
        method: 'GET',
        path: '/api/v1/recent',
        collection: 'items',
        filterField: '',
        filterValue: '',
        sortField: 'created_at',
        limit: 10,
        sql_query: 'SELECT * FROM "items" ORDER BY "created_at" DESC LIMIT 10;',
      }],
    };
    await renderCustomEndpointsSection();
  });

  document.getElementById('settings-save-endpoints-button').addEventListener('click', () => {
    const draft = {
      ...simpleCloudConfigDraft,
      endpoints: Array.from(endpointListNode.querySelectorAll('[data-endpoint-index]')).map((row) => {
        const index = row.getAttribute('data-endpoint-index');
        const collection = row.querySelector(`[name="endpoint-collection-${index}"]`)?.value.trim() || '';
        const filterField = row.querySelector(`[name="endpoint-filter-field-${index}"]`)?.value.trim() || '';
        const filterValue = row.querySelector(`[name="endpoint-filter-value-${index}"]`)?.value.trim() || '';
        const sortField = row.querySelector(`[name="endpoint-sort-${index}"]`)?.value.trim() || '';
        const limit = Math.max(1, Math.min(1000, Number(row.querySelector(`[name="endpoint-limit-${index}"]`)?.value || 10)));
        let sqlQuery = '';
        if (collection) {
          const clauses = [];
          if (filterField) clauses.push(`WHERE "${filterField.replaceAll('"', '""')}" = '${filterValue.replaceAll("'", "''")}'`);
          if (sortField) clauses.push(`ORDER BY "${sortField.replaceAll('"', '""')}" DESC`);
          clauses.push(`LIMIT ${limit}`);
          sqlQuery = `SELECT * FROM "${collection.replaceAll('"', '""')}" ${clauses.join(' ')};`;
        }
        return {
          name: row.querySelector(`[name="endpoint-name-${index}"]`)?.value || '',
          method: 'GET',
          path: row.querySelector(`[name="endpoint-path-${index}"]`)?.value || '',
          collection,
          filterField,
          filterValue,
          sortField,
          limit,
          sql_query: sqlQuery,
        };
      }),
    };
    saveSettingsContent(
      settingsSectionDefinition('cloud-config').path,
      buildCloudConfigJsonFromSimpleForm(draft, draft.schemaPaths, draft.endpoints),
      'Custom endpoints saved.'
    ).catch((error) => setSettingsStatus(String(error), 'error'));
  });

  endpointListNode.querySelectorAll('[data-remove-endpoint]').forEach((button) => {
    button.addEventListener('click', async () => {
      const index = Number(button.getAttribute('data-remove-endpoint'));
      const draft = {
        ...simpleCloudConfigDraft,
        endpoints: [...simpleCloudConfigDraft.endpoints],
      };
      draft.endpoints.splice(index, 1);
      simpleCloudConfigDraft = draft;
      await renderCustomEndpointsSection();
    });
  });
}

