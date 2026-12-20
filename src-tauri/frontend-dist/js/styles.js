let simpleStylesDraft = null;
let simpleSchemaDraft = null;
let simpleCloudConfigDraft = null;

function readSimpleStylesDraft(form) {
  return {
    palette: {
      primary: {
        color: form.querySelector('[name="primary-palette"]')?.value || 'sky',
        shade: form.querySelector('[name="primary-shade"]')?.value || '500',
      },
      background: {
        color: form.querySelector('[name="background-palette"]')?.value || 'slate',
        shade: form.querySelector('[name="background-shade"]')?.value || '950',
      },
      surface: {
        color: form.querySelector('[name="surface-palette"]')?.value || 'slate',
        shade: form.querySelector('[name="surface-shade"]')?.value || '900',
      },
      accent: {
        color: form.querySelector('[name="accent-palette"]')?.value || 'cyan',
        shade: form.querySelector('[name="accent-shade"]')?.value || '400',
      },
    },
    customColors: {
      ...(form.querySelector('[name="primary-use-custom"]')?.checked ? { primary: form.querySelector('[name="primary-custom"]')?.value || tailwindColorHex('sky') } : {}),
      ...(form.querySelector('[name="background-use-custom"]')?.checked ? { background: form.querySelector('[name="background-custom"]')?.value || tailwindColorHex('slate') } : {}),
      ...(form.querySelector('[name="surface-use-custom"]')?.checked ? { surface: form.querySelector('[name="surface-custom"]')?.value || tailwindColorHex('slate') } : {}),
      ...(form.querySelector('[name="accent-use-custom"]')?.checked ? { accent: form.querySelector('[name="accent-custom"]')?.value || tailwindColorHex('cyan') } : {}),
    },
    fontFamily: form.querySelector('[name="font-family"]')?.value || 'sans',
    borderRadius: form.querySelector('[name="border-radius"]')?.value || 'xl',
    borderStyle: form.querySelector('[name="border-style"]')?.value || 'solid',
    glassBlur: form.querySelector('[name="glass-blur"]')?.checked ?? true,
  };
}

async function renderSimpleCustomStylesSection() {
  const { path } = settingsSectionDefinition('custom-styles');
  const contents = await loadSettingsContent(path);
  simpleStylesDraft = readSimpleStyleConfig(contents);

  settingsContentNode.innerHTML = `
    <form id="simple-styles-form" class="grid gap-5">
      <div class="grid gap-4 lg:grid-cols-2">
        ${renderColorControl('Primary color', 'primary', simpleStylesDraft.palette?.primary || { color: 'sky', shade: '500' }, simpleStylesDraft.customColors?.primary || tailwindColorHex('sky'), Boolean(simpleStylesDraft.customColors?.primary))}
        ${renderColorControl('Background color', 'background', simpleStylesDraft.palette?.background || { color: 'slate', shade: '950' }, simpleStylesDraft.customColors?.background || tailwindColorHex('slate'), Boolean(simpleStylesDraft.customColors?.background))}
        ${renderColorControl('Surface color', 'surface', simpleStylesDraft.palette?.surface || { color: 'slate', shade: '900' }, simpleStylesDraft.customColors?.surface || tailwindColorHex('slate'), Boolean(simpleStylesDraft.customColors?.surface))}
        ${renderColorControl('Accent color', 'accent', simpleStylesDraft.palette?.accent || { color: 'cyan', shade: '400' }, simpleStylesDraft.customColors?.accent || tailwindColorHex('cyan'), Boolean(simpleStylesDraft.customColors?.accent))}
      </div>

      <div class="grid gap-4 lg:grid-cols-3">
        <label class="grid gap-2">
          <span class="settings-editor-label">Font family</span>
          <select class="settings-editor-input" name="font-family">
            <option value="sans" ${simpleStylesDraft.fontFamily === 'sans' ? 'selected' : ''}>Sans</option>
            <option value="serif" ${simpleStylesDraft.fontFamily === 'serif' ? 'selected' : ''}>Serif</option>
            <option value="mono" ${simpleStylesDraft.fontFamily === 'mono' ? 'selected' : ''}>Mono</option>
          </select>
        </label>

        <label class="grid gap-2">
          <span class="settings-editor-label">Border radius</span>
          <select class="settings-editor-input" name="border-radius">
            ${Object.keys(SIMPLE_RADIUS_OPTIONS)
              .map((radius) => `<option value="${radius}" ${simpleStylesDraft.borderRadius === radius ? 'selected' : ''}>${radius}</option>`)
              .join('')}
          </select>
        </label>

        <label class="grid gap-2">
          <span class="settings-editor-label">Border style</span>
          <select class="settings-editor-input" name="border-style">
            ${Object.keys(SIMPLE_BORDER_OPTIONS)
              .map((style) => `<option value="${style}" ${simpleStylesDraft.borderStyle === style ? 'selected' : ''}>${style}</option>`)
              .join('')}
          </select>
        </label>
      </div>

      <label class="flex items-center gap-3 rounded-2xl border border-white/10 bg-white/5 px-4 py-3 text-sm text-slate-300">
        <input type="checkbox" name="glass-blur" ${simpleStylesDraft.glassBlur !== false ? 'checked' : ''} />
        Use glass blur on panels
      </label>

      <div class="flex flex-wrap gap-3">
        <button id="simple-styles-save-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Save styles</button>
      </div>
    </form>
  `;

  document.getElementById('simple-styles-save-button').addEventListener('click', () => {
    const form = document.getElementById('simple-styles-form');
    const draft = readSimpleStylesDraft(form);
    saveSettingsContent(path, buildSimpleStyleCss(draft), 'Custom styles saved.').catch((error) => {
      setSettingsStatus(String(error), 'error');
    });
  });
}

