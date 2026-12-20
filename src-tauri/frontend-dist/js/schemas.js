function renderSimpleSchemaFieldRow(field, index) {
  return `
    <div class="grid gap-3 rounded-2xl border border-white/10 bg-white/5 p-4 lg:grid-cols-[1.2fr_0.7fr_0.7fr_auto]" data-schema-field-index="${index}">
      <label class="grid gap-2">
        <span class="settings-editor-label">Field name</span>
        <input class="settings-editor-input" name="field-name-${index}" value="${escapeHtml(field.name || '')}" placeholder="title" />
      </label>
      <label class="grid gap-2">
        <span class="settings-editor-label">Type</span>
        <select class="settings-editor-input" name="field-type-${index}">
          ${[
            ['text', 'Text'],
            ['number', 'Number'],
            ['checkbox', 'Checkbox'],
            ['date', 'Date'],
            ['file', 'File / Media'],
            ['relation', 'Relation'],
          ]
            .map(([value, label]) => `<option value="${value}" ${field.type === value ? 'selected' : ''}>${label}</option>`)
            .join('')}
        </select>
      </label>
      <label class="grid gap-2">
        <span class="settings-editor-label">Format / Relation</span>
        <input class="settings-editor-input" name="field-format-${index}" value="${escapeHtml(field.type === 'relation' ? field.relation || '' : field.format || '')}" placeholder="email, date, or collection name" />
      </label>
      <div class="flex items-end justify-between gap-3">
        <label class="flex items-center gap-2 text-xs uppercase tracking-[0.2em] text-slate-400">
          <input type="checkbox" name="field-required-${index}" ${field.required ? 'checked' : ''} />
          Required
        </label>
        <button type="button" class="settings-toolbar-button" data-remove-schema-field="${index}">Remove</button>
      </div>
    </div>
  `;
}

function readSimpleSchemaDraftFromDom() {
  const form = document.getElementById('simple-schema-form');
  const fields = Array.from(form.querySelectorAll('[data-schema-field-index]')).map((row) => {
    const index = row.getAttribute('data-schema-field-index');
    const type = form.querySelector(`[name="field-type-${index}"]`)?.value || 'text';
    const formatOrRelation = form.querySelector(`[name="field-format-${index}"]`)?.value || '';
    return {
      name: form.querySelector(`[name="field-name-${index}"]`)?.value.trim() || '',
      type,
      format: type === 'relation' ? '' : formatOrRelation,
      relation: type === 'relation' ? formatOrRelation : '',
      required: form.querySelector(`[name="field-required-${index}"]`)?.checked ?? false,
    };
  });

  return {
    title: form.querySelector('[name="schema-title"]')?.value || 'Schema',
    additionalProperties: form.querySelector('[name="schema-additional-properties"]')?.checked ?? true,
    fileUpload: form.querySelector('[name="schema-file-upload"]')?.checked ?? false,
    fields,
  };
}

async function renderSimpleDataSchemasSection() {
  const schemaPaths = settingsSnapshot?.schema_paths ?? [];
  if (!activeSettingsSchemaPath || !schemaPaths.includes(activeSettingsSchemaPath)) {
    activeSettingsSchemaPath = schemaPaths[0] ?? null;
  }

  if (!simpleSchemaDraft) {
    const schemaContents = activeSettingsSchemaPath ? await loadSettingsContent(activeSettingsSchemaPath) : '{}';
    simpleSchemaDraft = readSimpleSchemaConfig(schemaContents, activeSettingsSchemaPath || 'schemas/new.schema.json');
  }

  settingsContentNode.innerHTML = `
    <form id="simple-schema-form" class="grid gap-5">
      <div class="grid gap-4 lg:grid-cols-[0.6fr_0.4fr]">
        <label class="grid gap-2">
          <span class="settings-editor-label">Schema file</span>
          <select id="settings-schema-select" class="settings-editor-input">
            ${schemaPaths.length ? renderSchemaListOptions(schemaPaths) : '<option value="">No schemas yet</option>'}
          </select>
        </label>

        <label class="grid gap-2">
          <span class="settings-editor-label">Schema version</span>
          <div class="flex items-center justify-between gap-2 rounded-2xl border border-white/10 bg-white/5 px-4 py-3">
            <span class="text-sm text-slate-300">Current version</span>
            <span class="rounded-full border border-white/10 bg-slate-950/60 px-3 py-1 text-sm text-white">v${escapeHtml(String(simpleSchemaDraft.schemaVersion || 1))}</span>
          </div>
        </label>
        <div class="lg:col-span-2 grid gap-3 rounded-2xl border border-white/10 bg-slate-950/60 p-4">
          <div class="flex items-center justify-between gap-3">
            <div>
              <p class="settings-editor-label">Schema paths</p>
              <p class="mt-2 text-sm text-slate-400">Choose which schema files are exposed by this workspace.</p>
            </div>
            <button id="settings-add-schema-path-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Add path</button>
          </div>
          <div id="simple-schema-path-list" class="settings-path-list"></div>
        </div>
        <div class="lg:col-span-2 grid gap-3 rounded-2xl border border-white/10 bg-slate-950/60 p-4">
          <div>
            <p class="settings-editor-label">App Packs</p>
            <p class="mt-2 text-sm text-slate-400">Provision compatible collections and schemas in one click.</p>
          </div>
          <div id="app-pack-list" class="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
            <span class="text-sm text-slate-400">Loading App Packs...</span>
          </div>
        </div>
        <label class="grid gap-2 lg:col-span-2">
          <span class="settings-editor-label">Create new schema</span>
          <div class="flex gap-2">
            <input id="settings-new-schema-name" class="settings-editor-input" placeholder="albums, tracks, playlists" />
            <button id="settings-add-schema-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary whitespace-nowrap">Add</button>
          </div>
        </label>
      </div>

      <div class="grid gap-4 lg:grid-cols-3">
        <label class="grid gap-2 lg:col-span-2">
          <span class="settings-editor-label">Schema title</span>
          <input class="settings-editor-input" name="schema-title" value="${escapeHtml(simpleSchemaDraft.title)}" />
        </label>
        <label class="flex items-center gap-3 rounded-2xl border border-white/10 bg-white/5 px-4 py-3 text-sm text-slate-300">
          <input type="checkbox" name="schema-file-upload" ${simpleSchemaDraft.fileUpload ? 'checked' : ''} />
          File upload schema
        </label>
      </div>

      <div class="grid gap-4 sm:grid-cols-2">
        <label class="flex items-center gap-3 rounded-2xl border border-white/10 bg-white/5 px-4 py-3 text-sm text-slate-300">
          <input type="checkbox" name="schema-additional-properties" ${simpleSchemaDraft.additionalProperties ? 'checked' : ''} />
          Allow additional properties
        </label>
        <div class="flex items-center justify-end gap-3">
          <button id="settings-restore-schema-button" type="button" class="settings-toolbar-button">Restore version</button>
          <button id="settings-add-field-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Add field</button>
          <button id="settings-delete-schema-button" type="button" class="settings-toolbar-button">Delete schema</button>
          <button id="settings-save-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Save schema</button>
        </div>
      </div>

      <div id="simple-schema-fields" class="grid gap-3"></div>
    </form>
  `;

  const schemaSelect = document.getElementById('settings-schema-select');
  const fieldsNode = document.getElementById('simple-schema-fields');
  const addFieldButton = document.getElementById('settings-add-field-button');
  const restoreSchemaButton = document.getElementById('settings-restore-schema-button');
  const newSchemaInput = document.getElementById('settings-new-schema-name');
  const schemaPathListNode = document.getElementById('simple-schema-path-list');

  schemaPathListNode.innerHTML = (schemaPaths.length ? schemaPaths : [''])
    .map((schemaPath, index) => `
      <div class="flex items-center gap-3 rounded-xl border border-white/10 bg-slate-950/40 px-3 py-2">
        <input class="settings-editor-input flex-1" name="schema-path-item" value="${escapeHtml(schemaPath)}" placeholder="schemas/tracks.schema.json" />
        <button type="button" class="settings-toolbar-button" data-remove-schema-path="${index}">Remove</button>
      </div>
    `)
    .join('');

  document.getElementById('settings-add-schema-path-button').addEventListener('click', () => {
    const row = document.createElement('div');
    row.className = 'flex items-center gap-3 rounded-xl border border-white/10 bg-slate-950/40 px-3 py-2';
    row.innerHTML = `
      <input class="settings-editor-input flex-1" name="schema-path-item" value="" placeholder="schemas/tracks.schema.json" />
      <button type="button" class="settings-toolbar-button" data-remove-schema-path>Remove</button>
    `;
    row.querySelector('[data-remove-schema-path]').addEventListener('click', () => {
      row.remove();
    });
    schemaPathListNode.appendChild(row);
  });
  schemaPathListNode.querySelectorAll('[data-remove-schema-path]').forEach((button) => {
    button.addEventListener('click', () => {
      button.closest('[class*="rounded-xl"]').remove();
    });
  });

  if (activeSettingsSchemaPath) {
    schemaSelect.value = activeSettingsSchemaPath;
  }

  const appPackListNode = document.getElementById('app-pack-list');
  try {
    const appPacks = await invoke('settings_list_app_packs');
    appPackListNode.innerHTML = appPacks.length
      ? appPacks.map((pack) => `
          <button type="button" data-app-pack="${escapeHtml(pack.id)}" class="settings-toolbar-button text-left">
            <span class="block text-sm font-semibold text-white">${escapeHtml(pack.name)}</span>
            <span class="mt-1 block text-xs text-slate-400">${escapeHtml(pack.description)}</span>
          </button>
        `).join('')
      : '<span class="text-sm text-slate-400">No App Pack JSON files found.</span>';
  } catch (error) {
    appPackListNode.innerHTML = `<span class="text-sm text-rose-300">${escapeHtml(String(error))}</span>`;
  }

  settingsContentNode.querySelectorAll('[data-app-pack]').forEach((button) => {
    button.addEventListener('click', async () => {
      try {
        const packId = button.getAttribute('data-app-pack');
        const createdPaths = await invoke('settings_install_app_pack', { packId });
        const existingCount = createdPaths.length === 0 ? ' (schemas already present)' : '';
        setSettingsStatus(`Installed ${packId} App Pack${existingCount}. Restart the app or restart the daemon to load new schemas.`, 'success');
        activeSettingsSchemaPath = null;
        simpleSchemaDraft = null;
        settingsSnapshot = await invoke('settings_snapshot');
        await renderSettingsView();
      } catch (error) {
        setSettingsStatus(String(error), 'error');
      }
    });
  });

  fieldsNode.innerHTML = simpleSchemaDraft.fields.length
    ? simpleSchemaDraft.fields.map((field, index) => renderSimpleSchemaFieldRow(field, index)).join('')
    : '<div class="rounded-2xl border border-dashed border-white/15 px-4 py-6 text-sm text-slate-400">Add a field to start shaping the schema.</div>';

  schemaSelect.addEventListener('change', async () => {
    activeSettingsSchemaPath = schemaSelect.value || null;
    simpleSchemaDraft = null;
    await renderSettingsView();
  });

  addFieldButton.addEventListener('click', async () => {
    const formDraft = readSimpleSchemaDraftFromDom();
    simpleSchemaDraft = {
      ...formDraft,
      fields: [...formDraft.fields, { name: '', type: 'string', format: '', required: false }],
    };
    await renderSimpleDataSchemasSection();
  });

  fieldsNode.querySelectorAll('[data-remove-schema-field]').forEach((button) => {
    button.addEventListener('click', async () => {
      const index = Number(button.getAttribute('data-remove-schema-field'));
      const formDraft = readSimpleSchemaDraftFromDom();
      formDraft.fields.splice(index, 1);
      simpleSchemaDraft = formDraft;
      await renderSimpleDataSchemasSection();
    });
  });

  document.getElementById('settings-save-button').addEventListener('click', () => {
    if (!activeSettingsSchemaPath) {
      setSettingsStatus('Choose a schema first.', 'error');
      return;
    }

    const draft = readSimpleSchemaDraftFromDom();
    const nextVersion = Number(simpleSchemaDraft?.schemaVersion || 1) + 1;
    simpleSchemaDraft = {
      ...draft,
      schemaVersion: nextVersion,
    };

    const schemaPaths = Array.from(schemaPathListNode.querySelectorAll('[name="schema-path-item"]'))
      .map((input) => input.value.trim())
      .filter(Boolean);
    saveSettingsContent(
      activeSettingsSchemaPath,
      buildSchemaJsonFromSimpleForm(simpleSchemaDraft, draft.fields),
      `Schema saved at version v${nextVersion}.`
    )
      .then(async () => {
        try {
          const configContents = await loadSettingsContent(settingsSectionDefinition('cloud-config').path);
          const configDraft = readSimpleCloudConfig(configContents);
          configDraft.schemaPaths = schemaPaths;
          await saveSettingsContent(
            settingsSectionDefinition('cloud-config').path,
            buildCloudConfigJsonFromSimpleForm(
              {
                branding: configDraft.branding,
                customCssPath: configDraft.customCssPath,
                storageDir: configDraft.storageDir,
                tunnel: configDraft.tunnel,
                corsOrigins: configDraft.corsOrigins,
                appPacks: configDraft.appPacks,
                compatibilityRoutes: configDraft.compatibilityRoutes,
              },
              schemaPaths,
              configDraft.endpoints
            ),
            'Schema paths saved.'
          );
        } catch (error) {
          setSettingsStatus(String(error), 'error');
        }
      })
      .catch((error) => {
        setSettingsStatus(String(error), 'error');
      });
  });

  restoreSchemaButton.addEventListener('click', async () => {
    if (!activeSettingsSchemaPath) {
      setSettingsStatus('Choose a schema first.', 'error');
      return;
    }

    try {
      const message = await invoke('settings_restore_schema_version', {
        relativePath: activeSettingsSchemaPath,
      });

      setSettingsStatus(String(message), 'success');
      simpleSchemaDraft = null;
      settingsSnapshot = await invoke('settings_snapshot');
      await renderSettingsView();
    } catch (error) {
      setSettingsStatus(String(error), 'error');
    }
  });

  document.getElementById('settings-add-schema-button').addEventListener('click', async () => {
    try {
      const schemaName = newSchemaInput.value.trim();
      if (!schemaName) {
        setSettingsStatus('Enter a schema name first.', 'error');
        return;
      }

      const createdPath = await invoke('settings_create_schema', {
        schemaName,
      });

      setSettingsStatus(`Created ${createdPath}.`, 'success');
      activeSettingsSchemaPath = createdPath;
      simpleSchemaDraft = null;
      settingsSnapshot = await invoke('settings_snapshot');
      await renderSettingsView();
    } catch (error) {
      setSettingsStatus(String(error), 'error');
    }
  });

  document.getElementById('settings-delete-schema-button').addEventListener('click', async () => {
    try {
      if (!activeSettingsSchemaPath) {
        setSettingsStatus('Choose a schema first.', 'error');
        return;
      }

      await invoke('settings_delete_schema', {
        relativePath: activeSettingsSchemaPath,
      });

      setSettingsStatus(`Deleted ${activeSettingsSchemaPath}.`, 'success');
      activeSettingsSchemaPath = null;
      simpleSchemaDraft = null;
      settingsSnapshot = await invoke('settings_snapshot');
      await renderSettingsView();
    } catch (error) {
      setSettingsStatus(String(error), 'error');
    }
  });
}

async function renderDataSchemasSection() {
  const schemaPaths = settingsSnapshot?.schema_paths ?? [];
  if (!activeSettingsSchemaPath || !schemaPaths.includes(activeSettingsSchemaPath)) {
    activeSettingsSchemaPath = schemaPaths[0] ?? null;
  }

  const schemaContents = activeSettingsSchemaPath
    ? await loadSettingsContent(activeSettingsSchemaPath)
    : '{\n  "$schema": "https://json-schema.org/draft/2020-12/schema",\n  "title": "New Schema",\n  "type": "object",\n  "properties": {\n    "id": { "type": "string" },\n    "name": { "type": "string" }\n  },\n  "required": ["id", "name"],\n  "additionalProperties": false\n}';

  settingsContentNode.innerHTML = `
    <div class="grid gap-5">
      <div class="grid gap-4 lg:grid-cols-[0.58fr_0.42fr]">
        <label class="grid gap-2">
          <span class="settings-editor-label">Schema file</span>
          <select id="settings-schema-select" class="settings-editor-input">
            ${schemaPaths.length ? renderSchemaListOptions(schemaPaths) : '<option value="">No schemas yet</option>'}
          </select>
        </label>

        <label class="grid gap-2">
          <span class="settings-editor-label">New schema name</span>
          <input id="settings-new-schema-name" class="settings-editor-input" placeholder="albums, tracks, playlists" />
        </label>
      </div>

      <div class="grid gap-4 sm:grid-cols-2">
        <button id="settings-add-schema-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Add schema</button>
        <button id="settings-delete-schema-button" type="button" class="settings-toolbar-button">Delete selected schema</button>
      </div>

      <label class="grid gap-2">
        <span class="settings-editor-label">Schema JSON</span>
        <textarea id="settings-editor-textarea" class="settings-editor-textarea">${escapeHtml(schemaContents)}</textarea>
      </label>

      <div class="flex flex-wrap gap-3">
        <button id="settings-save-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Save schema</button>
      </div>
    </div>
  `;

  const schemaSelect = document.getElementById('settings-schema-select');
  const newSchemaInput = document.getElementById('settings-new-schema-name');
  const textarea = document.getElementById('settings-editor-textarea');

  if (activeSettingsSchemaPath) {
    schemaSelect.value = activeSettingsSchemaPath;
  }

  schemaSelect.addEventListener('change', async () => {
    activeSettingsSchemaPath = schemaSelect.value || null;
    await renderSettingsView();
  });

  document.getElementById('settings-save-button').addEventListener('click', () => {
    if (!activeSettingsSchemaPath) {
      setSettingsStatus('Choose a schema first.', 'error');
      return;
    }

    saveSettingsContent(activeSettingsSchemaPath, textarea.value, 'Schema saved.').catch((error) => {
      setSettingsStatus(String(error), 'error');
    });
  });

  document.getElementById('settings-add-schema-button').addEventListener('click', async () => {
    try {
      const schemaName = newSchemaInput.value.trim();
      if (!schemaName) {
        setSettingsStatus('Enter a schema name first.', 'error');
        return;
      }

      const createdPath = await invoke('settings_create_schema', {
        schemaName,
      });

      setSettingsStatus(`Created ${createdPath}.`, 'success');
      activeSettingsSchemaPath = createdPath;
      settingsSnapshot = await invoke('settings_snapshot');
      await renderSettingsView();
    } catch (error) {
      setSettingsStatus(String(error), 'error');
    }
  });

  document.getElementById('settings-delete-schema-button').addEventListener('click', async () => {
    try {
      if (!activeSettingsSchemaPath) {
        setSettingsStatus('Choose a schema first.', 'error');
        return;
      }

      await invoke('settings_delete_schema', {
        relativePath: activeSettingsSchemaPath,
      });

      setSettingsStatus(`Deleted ${activeSettingsSchemaPath}.`, 'success');
      activeSettingsSchemaPath = null;
      settingsSnapshot = await invoke('settings_snapshot');
      await renderSettingsView();
    } catch (error) {
      setSettingsStatus(String(error), 'error');
    }
  });
}

