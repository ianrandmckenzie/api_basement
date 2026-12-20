function renderSettingsBlank() {
  settingsBlankStateNode.classList.remove('hidden');
  settingsShellNode.classList.add('hidden');
  settingsSidebarNode.innerHTML = '';
  settingsContentNode.innerHTML = '';
  settingsModeToggleNode.classList.add('hidden');
  setSettingsStatus('');
}

function setSettingsMode(mode) {
  settingsEditorMode = mode;
  settingsModeToggleNode.dataset.mode = mode;
  settingsModeToggleNode.classList.remove('hidden');
  settingsModeSimpleButton.classList.toggle('font-semibold', mode === 'simple');
  settingsModeAdvancedButton.classList.toggle('font-semibold', mode === 'advanced');
}

async function loadSettingsContent(relativePath) {
  return invoke('settings_read_file', { relativePath });
}

async function saveSettingsContent(relativePath, contents, successMessage) {
  await invoke('settings_write_file', {
    relativePath,
    contents,
  });

  setSettingsStatus(successMessage, 'success');
  settingsSnapshot = await invoke('settings_snapshot');
  await refreshDashboard();
  await renderSettingsView();
}

async function renderCustomStylesSection() {
  const { path } = settingsSectionDefinition('custom-styles');
  const contents = await loadSettingsContent(path);

  settingsContentNode.innerHTML = `
    <div class="grid gap-4">
      <label class="grid gap-2">
        <span class="settings-editor-label">File path</span>
        <input class="settings-editor-input" value="${escapeHtml(path)}" disabled />
      </label>
      <label class="grid gap-2">
        <span class="settings-editor-label">Styles</span>
        <textarea id="settings-editor-textarea" class="settings-editor-textarea">${escapeHtml(contents)}</textarea>
      </label>
      <div class="flex flex-wrap gap-3">
        <button id="settings-save-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Save styles</button>
      </div>
    </div>
  `;

  document.getElementById('settings-save-button').addEventListener('click', () => {
    const textarea = document.getElementById('settings-editor-textarea');
    saveSettingsContent(path, textarea.value, 'Custom styles saved.').catch((error) => {
      setSettingsStatus(String(error), 'error');
    });
  });
}

async function renderCloudConfigSection() {
  const { path } = settingsSectionDefinition('cloud-config');
  const contents = await loadSettingsContent(path);

  settingsContentNode.innerHTML = `
    <div class="grid gap-4">
      <label class="grid gap-2">
        <span class="settings-editor-label">File path</span>
        <input class="settings-editor-input" value="${escapeHtml(path)}" disabled />
      </label>
      <label class="grid gap-2">
        <span class="settings-editor-label">Cloud config</span>
        <textarea id="settings-editor-textarea" class="settings-editor-textarea">${escapeHtml(contents)}</textarea>
      </label>
      <div class="flex flex-wrap gap-3">
        <button id="settings-save-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Save config</button>
      </div>
    </div>
  `;

  document.getElementById('settings-save-button').addEventListener('click', () => {
    const textarea = document.getElementById('settings-editor-textarea');
    saveSettingsContent(path, textarea.value, 'Cloud config saved.').catch((error) => {
      setSettingsStatus(String(error), 'error');
    });
  });
}

function renderSchemaListOptions(schemaPaths) {
  return schemaPaths
    .map((schemaPath) => `<option value="${escapeHtml(schemaPath)}">${escapeHtml(schemaPath)}</option>`)
    .join('');
}

function renderTailwindColorOptions(selectedColor) {
  return Object.keys(TAILWIND_COLORS)
    .map((colorName) => `<option value="${colorName}" ${colorName === selectedColor ? 'selected' : ''}>${colorName}</option>`)
    .join('');
}

function renderTailwindShadeOptions(selectedShade) {
  return TAILWIND_SHADES.map((shade) => `<option value="${shade}" ${String(shade) === String(selectedShade) ? 'selected' : ''}>${shade}</option>`).join('');
}

function renderColorControl(label, key, palette, customColor, useCustom) {
  return `
    <div class="grid gap-2 rounded-2xl border border-white/10 bg-white/5 p-4">
      <div class="flex items-center justify-between gap-3">
        <span class="settings-editor-label">${label}</span>
        <label class="flex items-center gap-2 text-xs uppercase tracking-[0.2em] text-slate-400">
          <input type="checkbox" name="${key}-use-custom" ${useCustom ? 'checked' : ''} />
          Custom
        </label>
      </div>
      <div class="grid gap-3 sm:grid-cols-[1fr_0.5fr_auto]">
        <select class="settings-editor-input" name="${key}-palette">
          ${renderTailwindColorOptions(palette.color || 'sky')}
        </select>
        <select class="settings-editor-input" name="${key}-shade">
          ${renderTailwindShadeOptions(palette.shade || '500')}
        </select>
        <input class="h-11 w-full rounded-xl border border-white/10 bg-transparent" type="color" name="${key}-custom" value="${customColor}" />
      </div>
      <div class="grid gap-2 text-xs uppercase tracking-[0.18em] text-slate-500 sm:grid-cols-[1fr_0.5fr_auto]">
        <span>Color family</span>
        <span>Shade</span>
        <span>Custom</span>
      </div>
    </div>
  `;
}

function readColorField(form, key, fallbackPalette = 'sky', fallbackCustom = tailwindColorHex('sky')) {
  const palette = form.querySelector(`[name="${key}-palette"]`)?.value || fallbackPalette;
  const useCustom = form.querySelector(`[name="${key}-use-custom"]`)?.checked ?? false;
  const custom = form.querySelector(`[name="${key}-custom"]`)?.value || fallbackCustom;
  return {
    palette,
    customColor: useCustom ? custom : '',
  };
}

