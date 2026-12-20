async function renderDedicatedPairingView() {
  settingsBlankStateNode.classList.add('hidden');
  settingsShellNode.classList.remove('hidden');
  settingsModeToggleNode.classList.add('hidden');
  settingsShellNode.classList.remove('lg:grid');
  settingsShellNode.classList.remove('lg:grid-cols-[0.28fr_0.72fr]');
  const sidebar = document.getElementById('settings-sidebar-shell');
  if (sidebar) sidebar.classList.add('hidden');
  settingsSectionEyebrowNode.textContent = 'Pairing';
  settingsSectionTitleNode.textContent = 'Pairing';
  await renderPairingSection();
}

async function renderDedicatedAiView() {
  const renderVersion = settingsContentRenderVersion;
  settingsBlankStateNode.classList.add('hidden');
  settingsShellNode.classList.remove('hidden');
  settingsModeToggleNode.classList.add('hidden');
  settingsShellNode.classList.remove('lg:grid');
  settingsShellNode.classList.remove('lg:grid-cols-[0.28fr_0.72fr]');
  const sidebar = document.getElementById('settings-sidebar-shell');
  if (sidebar) sidebar.classList.add('hidden');
  settingsSectionEyebrowNode.textContent = 'AI Assistant';
  settingsSectionTitleNode.textContent = 'AI Assistant';
  settingsContentNode.innerHTML = '<div class="text-sm text-slate-400">Loading AI assistant...</div>';

  await renderAiAssistantSection(renderVersion);
}

async function renderSettingsView() {
  if (!settingsSnapshot?.enabled) {
    renderSettingsBlank();
    return;
  }

  settingsBlankStateNode.classList.add('hidden');
  settingsShellNode.classList.remove('hidden');
  settingsShellNode.classList.add('lg:grid');
  settingsShellNode.classList.add('lg:grid-cols-[0.28fr_0.72fr]');
  const settingsSidebar = document.getElementById('settings-sidebar-shell');
  if (settingsSidebar) settingsSidebar.classList.remove('hidden');
  settingsModeToggleNode.classList.remove('hidden');
  settingsModeToggleNode.dataset.mode = settingsEditorMode;
  settingsModeSimpleButton.classList.toggle('font-semibold', settingsEditorMode === 'simple');
  settingsModeAdvancedButton.classList.toggle('font-semibold', settingsEditorMode === 'advanced');

  const sections = [
    settingsSectionDefinition('cloud-config'),
    settingsSectionDefinition('data-schemas'),
    settingsSectionDefinition('tunneling'),
    settingsSectionDefinition('custom-endpoints'),
    settingsSectionDefinition('custom-styles'),
  ];

  settingsSidebarNode.innerHTML = sections
    .map(
      (section) => `
        <button type="button" data-settings-section="${section.key}" class="settings-sidebar-button ${section.key === activeSettingsSection ? 'settings-sidebar-button-active' : ''}">
          <span class="block text-sm font-semibold text-white">${section.label}</span>
          <span class="mt-1 block text-xs uppercase tracking-[0.2em] text-slate-400">Open editor</span>
        </button>
      `
    )
    .join('');

  settingsSidebarNode.querySelectorAll('button[data-settings-section]').forEach((button) => {
    button.addEventListener('click', async () => {
      activeSettingsSection = button.getAttribute('data-settings-section');
      await renderSettingsView();
    });
  });

  const section = settingsSectionDefinition(activeSettingsSection);
  settingsSectionEyebrowNode.textContent = section.label;
  settingsSectionTitleNode.textContent = section.title;

  settingsContentNode.innerHTML = '<div class="text-sm text-slate-400">Loading...</div>';

  if (settingsEditorMode === 'simple') {
    if (activeSettingsSection === 'data-schemas') {
      await renderSimpleDataSchemasSection();
    } else if (activeSettingsSection === 'cloud-config') {
      await renderSimpleCloudConfigSection();
    } else if (activeSettingsSection === 'tunneling') {
      await renderTunnelingSection();
    } else if (activeSettingsSection === 'custom-endpoints') {
      await renderCustomEndpointsSection();
    } else {
      await renderSimpleCustomStylesSection();
    }
  } else {
    if (activeSettingsSection === 'data-schemas') {
      await renderDataSchemasSection();
    } else if (activeSettingsSection === 'cloud-config') {
      await renderCloudConfigSection();
    } else if (activeSettingsSection === 'tunneling') {
      await renderTunnelingSection();
    } else if (activeSettingsSection === 'custom-endpoints') {
      await renderCustomEndpointsSection();
    } else {
      await renderCustomStylesSection();
    }
  }
}

