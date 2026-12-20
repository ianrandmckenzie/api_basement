const { invoke } = window.__TAURI__.core;

const customCssNode = document.getElementById('custom-css');
const brandNameNode = document.getElementById('brand-name');
const daemonBadgeNode = document.getElementById('daemon-badge');
const cpuUsageNode = document.getElementById('cpu-usage');
const memoryUsageNode = document.getElementById('memory-usage');
const diskUsageNode = document.getElementById('disk-usage');
const tunnelStatusNode = document.getElementById('tunnel-status');
const tunnelUrlNode = document.getElementById('tunnel-url');
const tunnelBackendNode = document.getElementById('tunnel-backend');
const tunnelDetailsNode = document.getElementById('tunnel-details');
const accentSwatchNode = document.getElementById('accent-swatch');
const accentValueNode = document.getElementById('accent-value');
const navDashboardButton = document.getElementById('nav-dashboard-button');
const navDataButton = document.getElementById('nav-data-button');
const navPairingButton = document.getElementById('nav-pairing-button');
const navSettingsButton = document.getElementById('nav-settings-button');
const navAiButton = document.getElementById('nav-ai-button');
const settingsModeToggleNode = document.getElementById('settings-mode-toggle');
const settingsModeSimpleButton = document.getElementById('settings-mode-simple-button');
const settingsModeAdvancedButton = document.getElementById('settings-mode-advanced-button');
const dashboardViewNode = document.getElementById('dashboard-view');
const dataViewNode = document.getElementById('data-view');
const settingsViewNode = document.getElementById('settings-view');
const settingsBlankStateNode = document.getElementById('settings-blank-state');
const settingsShellNode = document.getElementById('settings-shell');
const settingsSidebarNode = document.getElementById('settings-sidebar');
const settingsContentNode = document.getElementById('settings-content');
const settingsSectionEyebrowNode = document.getElementById('settings-section-eyebrow');
const settingsSectionTitleNode = document.getElementById('settings-section-title');
const settingsStatusNode = document.getElementById('settings-status');
const schemaTitleNode = document.getElementById('schema-title');
const rowCountNode = document.getElementById('row-count');
const explorerBannerNode = document.getElementById('explorer-banner');
const explorerSearchNode = document.getElementById('explorer-search');
const explorerResetButton = document.getElementById('explorer-reset-button');
const explorerPageSizeNode = document.getElementById('explorer-page-size');
const explorerPageSummaryNode = document.getElementById('explorer-page-summary');
const explorerPrevPageButton = document.getElementById('explorer-prev-page-button');
const explorerNextPageButton = document.getElementById('explorer-next-page-button');
const tableTabsNode = document.getElementById('table-tabs');
const columnsNode = document.getElementById('columns');
const rowsNode = document.getElementById('rows');
const refreshButton = document.getElementById('refresh-button');
const newRecordButton = document.getElementById('new-record-button');
const recordModalNode = document.getElementById('record-modal');
const recordModalCloseButton = document.getElementById('record-modal-close-button');
const recordEditorTitleNode = document.getElementById('record-editor-title');
const recordModeBadgeNode = document.getElementById('record-mode-badge');
const recordEditorNode = document.getElementById('record-editor');
const recordStatusNode = document.getElementById('record-status');
const saveRecordButton = document.getElementById('save-record-button');
const deleteRecordButton = document.getElementById('delete-record-button');
const cancelEditButton = document.getElementById('cancel-edit-button');
const daemonHealthNode = document.getElementById('daemon-health');
const storageHealthNode = document.getElementById('storage-health');
const explorerHealthNode = document.getElementById('explorer-health');
const tunnelHealthNode = document.getElementById('tunnel-health');
const onboardingModalNode = document.getElementById('onboarding-modal');
const onboardingTitleNode = document.getElementById('onboarding-title');
const onboardingStepNode = document.getElementById('onboarding-step');
const onboardingContentNode = document.getElementById('onboarding-content');
const onboardingBackButton = document.getElementById('onboarding-back-button');
const onboardingNextButton = document.getElementById('onboarding-next-button');

let activeView = 'dashboard';
let settingsContentRenderVersion = 0;
let activeTableName = null;
let activeTableSnapshot = null;
let lastExplorerSnapshot = null;
let settingsSnapshot = null;
let activeSettingsSection = 'custom-styles';
let activeSettingsSchemaPath = null;
let settingsEditorMode = 'simple';
let activeCloudConfigTab = 'schema-paths';
let aiChatMessages = [];
let activeExplorerQuery = '';
let activeExplorerSortColumn = null;
let activeExplorerSortDirection = 'asc';
let activeExplorerPageSize = 10;
let activeExplorerPage = 1;
let workspaceSnapshotPath = '';
let activePairingSnapshot = null;
let selectedRecordId = null;
let selectedRecordTableName = null;
let editorMode = 'create';
let editorOpen = false;
let lastDashboardSnapshot = null;
let onboardingStep = 1;
let onboardingDraft = {
  name: 'api_basement',
  primaryColor: '#0ea5e9',
  storageDir: '.cloud-shell/storage',
  packIds: [],
};
let onboardingTriggered = false;
let onboardingChoice = 'custom';

onboardingBackButton.addEventListener('click', async () => {
  readOnboardingStepDraft();
  if (onboardingStep > 1) {
    onboardingStep -= 1;
    await renderOnboardingStep();
  }
});

onboardingNextButton.addEventListener('click', async () => {
  readOnboardingStepDraft();
  if (onboardingStep < 3) {
    onboardingStep += 1;
    await renderOnboardingStep();
    return;
  }
  await finishOnboarding();
});

navDashboardButton.addEventListener('click', () => setActiveView('dashboard'));
navDataButton.addEventListener('click', () => setActiveView('data'));
navPairingButton.addEventListener('click', () => {
  setActiveView('pairing');
  renderDedicatedPairingView().catch((error) => setSettingsStatus(String(error), 'error'));
});
navSettingsButton.addEventListener('click', () => {
  setActiveView('settings');
  renderSettingsView().catch((error) => setSettingsStatus(String(error), 'error'));
});
navAiButton.addEventListener('click', () => {
  setActiveView('ai-assistant');
  renderDedicatedAiView().catch((error) => setSettingsStatus(String(error), 'error'));
});
settingsModeSimpleButton.addEventListener('click', async () => {
  setSettingsMode('simple');
  await renderSettingsView();
});
settingsModeAdvancedButton.addEventListener('click', async () => {
  setSettingsMode('advanced');
  await renderSettingsView();
});
newRecordButton.addEventListener('click', () => {
  openNewRecord().catch((error) => setStatus(String(error), 'error'));
});

refreshButton.addEventListener('click', () => {
  refreshDashboard().catch((error) => {
    console.error(error);
  });
});

recordModalCloseButton.addEventListener('click', hideRecordModal);
cancelEditButton.addEventListener('click', hideRecordModal);
recordModalNode.addEventListener('click', (event) => {
  if (event.target === recordModalNode) {
    hideRecordModal();
  }
});
recordEditorNode.addEventListener('submit', (event) => {
  event.preventDefault();
  saveRecord().catch((error) => setStatus(String(error), 'error'));
});
deleteRecordButton.addEventListener('click', () => {
  deleteRecord().catch((error) => setStatus(String(error), 'error'));
});

explorerSearchNode.addEventListener('input', () => {
  activeExplorerQuery = explorerSearchNode.value;
  activeExplorerPage = 1;

  if (lastExplorerSnapshot) {
    renderExplorer(lastExplorerSnapshot);
  }
});

explorerResetButton.addEventListener('click', () => {
  activeExplorerQuery = '';
  activeExplorerPage = 1;

  const table = getActiveTable();
  if (table) {
    activeExplorerSortColumn = table.columns[0] ?? null;
    activeExplorerSortDirection = 'asc';
  }

  explorerSearchNode.value = '';

  if (lastExplorerSnapshot) {
    renderExplorer(lastExplorerSnapshot);
  }
});

explorerPageSizeNode.addEventListener('change', () => {
  const nextPageSize = Number(explorerPageSizeNode.value);

  if (Number.isFinite(nextPageSize) && nextPageSize > 0) {
    setExplorerPageSize(nextPageSize);
  }
});

explorerPrevPageButton.addEventListener('click', () => {
  if (activeExplorerPage > 1) {
    setExplorerPage(activeExplorerPage - 1);
  }
});

explorerNextPageButton.addEventListener('click', () => {
  if (lastExplorerSnapshot) {
    const table = getActiveTable();
    if (!table) {
      return;
    }

    const pageCount = getExplorerPageCount(getVisibleExplorerRows(table).length);
    if (activeExplorerPage < pageCount) {
      setExplorerPage(activeExplorerPage + 1);
    }
  }
});

setActiveView('dashboard');
refreshDashboard().catch((error) => {
  console.error(error);
  rowsNode.innerHTML = `<tr><td class="px-5 py-4 text-red-300" colspan="5">${String(error)}</td></tr>`;
});

setInterval(() => {
  refreshDashboard().catch(console.error);
}, 3000);
