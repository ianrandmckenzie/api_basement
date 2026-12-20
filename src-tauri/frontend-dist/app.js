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

const TAILWIND_COLORS = {
  slate: '#64748b',
  gray: '#6b7280',
  zinc: '#71717a',
  neutral: '#737373',
  stone: '#78716c',
  red: '#ef4444',
  orange: '#f97316',
  amber: '#f59e0b',
  yellow: '#eab308',
  lime: '#84cc16',
  green: '#22c55e',
  emerald: '#10b981',
  teal: '#14b8a6',
  cyan: '#06b6d4',
  sky: '#0ea5e9',
  blue: '#3b82f6',
  indigo: '#6366f1',
  violet: '#8b5cf6',
  purple: '#a855f7',
  fuchsia: '#d946ef',
  pink: '#ec4899',
  rose: '#f43f5e',
};

const TAILWIND_SHADES = ['50', '100', '200', '300', '400', '500', '600', '700', '800', '900', '950'];

const SIMPLE_FONT_OPTIONS = {
  sans: 'Inter, ui-sans-serif, system-ui, sans-serif',
  serif: 'ui-serif, Georgia, Cambria, "Times New Roman", Times, serif',
  mono: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
};

const SIMPLE_RADIUS_OPTIONS = {
  none: '0rem',
  sm: '0.5rem',
  md: '0.75rem',
  lg: '1rem',
  xl: '1.25rem',
  '2xl': '1.5rem',
  full: '9999px',
};

const SIMPLE_BORDER_OPTIONS = {
  solid: 'solid',
  dashed: 'dashed',
  dotted: 'dotted',
};

function escapeHtml(value) {
  return String(value)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

function safeJsonParse(contents, fallback) {
  try {
    return JSON.parse(contents);
  } catch (_error) {
    return fallback;
  }
}

function tailwindColorHex(name) {
  return TAILWIND_COLORS[name] ?? TAILWIND_COLORS.sky;
}

function mixTailwindShade(hexValue, shade) {
  const shadeValue = Number(shade) || 500;

  if (shadeValue === 500) {
    return hexValue;
  }

  if (shadeValue < 500) {
    const whiteMix = 100 - (shadeValue / 500) * 100;
    return `color-mix(in srgb, ${hexValue} ${100 - whiteMix}%, white ${whiteMix}%)`;
  }

  const blackMix = ((shadeValue - 500) / 450) * 100;
  return `color-mix(in srgb, ${hexValue} ${100 - blackMix}%, black ${blackMix}%)`;
}

function tailwindColorValue(colorName, shade) {
  return mixTailwindShade(tailwindColorHex(colorName), shade);
}

function readSimpleStyleConfig(contents) {
  const match = contents.match(/\/\* cloud-shell-simple-styles:(.*?) \*\//s);
  const fallback = {
    palette: {
      primary: { color: 'sky', shade: '500' },
      background: { color: 'slate', shade: '950' },
      surface: { color: 'slate', shade: '900' },
      accent: { color: 'cyan', shade: '400' },
    },
    customColors: {},
    fontFamily: 'sans',
    borderRadius: 'xl',
    borderStyle: 'solid',
    glassBlur: true,
  };

  if (!match) {
    return fallback;
  }

  const parsed = safeJsonParse(match[1].trim(), fallback);

  return {
    ...fallback,
    ...parsed,
    palette: {
      primary: typeof parsed.palette?.primary === 'string'
        ? { color: parsed.palette.primary, shade: '500' }
        : { ...fallback.palette.primary, ...(parsed.palette?.primary || {}) },
      background: typeof parsed.palette?.background === 'string'
        ? { color: parsed.palette.background, shade: '950' }
        : { ...fallback.palette.background, ...(parsed.palette?.background || {}) },
      surface: typeof parsed.palette?.surface === 'string'
        ? { color: parsed.palette.surface, shade: '900' }
        : { ...fallback.palette.surface, ...(parsed.palette?.surface || {}) },
      accent: typeof parsed.palette?.accent === 'string'
        ? { color: parsed.palette.accent, shade: '400' }
        : { ...fallback.palette.accent, ...(parsed.palette?.accent || {}) },
    },
    customColors: parsed.customColors || {},
  };
}

function buildSimpleStyleCss(config) {
  const primaryColor = config.customColors?.primary || tailwindColorValue(config.palette?.primary?.color || 'sky', config.palette?.primary?.shade || '500');
  const backgroundColor = config.customColors?.background || tailwindColorValue(config.palette?.background?.color || 'slate', config.palette?.background?.shade || '950');
  const surfaceColor = config.customColors?.surface || tailwindColorValue(config.palette?.surface?.color || 'slate', config.palette?.surface?.shade || '900');
  const accentColor = config.customColors?.accent || tailwindColorValue(config.palette?.accent?.color || 'cyan', config.palette?.accent?.shade || '400');
  const fontFamily = SIMPLE_FONT_OPTIONS[config.fontFamily] ?? SIMPLE_FONT_OPTIONS.sans;
  const radius = SIMPLE_RADIUS_OPTIONS[config.borderRadius] ?? SIMPLE_RADIUS_OPTIONS.xl;
  const borderStyle = SIMPLE_BORDER_OPTIONS[config.borderStyle] ?? SIMPLE_BORDER_OPTIONS.solid;
  const glassBlur = config.glassBlur === false ? 'none' : 'blur(18px)';

  return `/* cloud-shell-simple-styles:${JSON.stringify(config)} */
:root {
  --brand-primary: ${primaryColor};
  --brand-accent: ${accentColor};
  --brand-background: ${backgroundColor};
  --brand-surface: ${surfaceColor};
}

html,
body {
  margin: 0;
  font-family: ${fontFamily};
  background:
    radial-gradient(circle at top left, color-mix(in srgb, ${primaryColor} 22%, transparent), transparent 30%),
    radial-gradient(circle at bottom right, color-mix(in srgb, ${accentColor} 14%, transparent), transparent 28%),
    ${backgroundColor};
}

.panel,
.glass,
.metric-card,
.nav-chip,
.settings-sidebar-button,
.settings-toolbar-button,
.record-action-button,
.settings-mode-toggle {
  border-radius: ${radius};
}

.glass {
  border: 1px ${borderStyle} color-mix(in srgb, ${surfaceColor} 85%, white 15%);
  background: linear-gradient(180deg, color-mix(in srgb, ${surfaceColor} 92%, black 8%), color-mix(in srgb, ${surfaceColor} 78%, black 22%));
  backdrop-filter: ${glassBlur};
}

.metric-card,
.settings-sidebar-button,
.settings-toolbar-button,
.record-action-button,
.nav-chip {
  border-style: ${borderStyle};
}

.metric-card {
  background: color-mix(in srgb, ${surfaceColor} 82%, transparent);
}

#brand-name,
#schema-title,
#record-editor-title,
#settings-section-title {
  color: ${primaryColor} !important;
}

#tunnel-url,
#accent-value,
#settings-section-eyebrow,
.metric-label,
.settings-editor-label {
  color: ${accentColor} !important;
}

#accent-swatch {
  background: ${accentColor} !important;
}

#daemon-badge,
#record-mode-badge {
  border-color: ${primaryColor} !important;
  color: ${primaryColor} !important;
  background: color-mix(in srgb, ${primaryColor} 14%, transparent) !important;
}

#nav-dashboard-button.nav-chip-active,
#nav-data-button.nav-chip-active,
#nav-settings-button.nav-chip-active,
#new-record-button,
#save-record-button,
#settings-save-button,
#settings-add-schema-button,
#settings-add-field-button,
#settings-add-schema-path-button,
#settings-add-endpoint-button,
#simple-styles-save-button {
  border-color: ${primaryColor} !important;
  background: color-mix(in srgb, ${primaryColor} 18%, transparent) !important;
  color: white !important;
}

#nav-dashboard-button.nav-chip-active,
#nav-data-button.nav-chip-active,
#nav-settings-button.nav-chip-active,
#new-record-button,
#save-record-button,
#settings-save-button,
#settings-add-schema-button,
#settings-add-field-button,
#settings-add-schema-path-button,
#settings-add-endpoint-button,
#simple-styles-save-button:hover {
  box-shadow: 0 0 0 1px color-mix(in srgb, ${primaryColor} 22%, transparent);
}

.settings-mode-toggle[data-mode="simple"] .settings-mode-toggle-thumb {
  background: ${primaryColor};
}

.settings-mode-toggle[data-mode="advanced"] .settings-mode-toggle-thumb {
  background: ${accentColor};
}
`;
}

function readSimpleSchemaConfig(contents, schemaPath = '') {
  const parsed = safeJsonParse(contents, {});
  const properties = parsed.properties && typeof parsed.properties === 'object' ? parsed.properties : {};
  const required = Array.isArray(parsed.required) ? parsed.required : [];

  return {
    filePath: schemaPath,
    title: parsed.title || schemaPath.split('/').pop()?.replace('.schema.json', '') || 'Schema',
    schemaVersion: Number(parsed['x-schema-version'] || parsed.version || parsed.cloudShell?.schemaVersion || 1) || 1,
    additionalProperties: parsed.additionalProperties !== false,
    fileUpload: Boolean(parsed['x-file-upload'] || parsed.cloudShell?.fileUpload),
    fields: Object.entries(properties).map(([name, definition]) => {
      let type = 'text';
      if (definition.type === 'integer' || definition.type === 'number') type = 'number';
      if (definition.type === 'boolean') type = 'checkbox';
      if (definition.format === 'date') type = 'date';
      if (definition['x-file-field']) type = 'file';
      if (definition['x-relation']) type = 'relation';
      return {
        name,
        type,
        format: definition.format || '',
        relation: definition['x-relation'] || '',
        required: required.includes(name),
      };
    }),
  };
}

function buildSchemaJsonFromSimpleForm(draft, fields) {
  const properties = {};
  const required = [];

  fields.forEach((field) => {
    if (!field.name) {
      return;
    }

    let definition = { type: 'string' };
    if (field.type === 'number') definition = { type: 'number' };
    if (field.type === 'checkbox') definition = { type: 'boolean' };
    if (field.type === 'date') definition = { type: 'string', format: 'date' };
    if (field.type === 'file') definition = { type: 'string', 'x-file-field': true };
    if (field.type === 'relation') {
      definition = { type: 'string', 'x-relation': field.relation || '' };
    }

    properties[field.name] = definition;
    if (field.required) {
      required.push(field.name);
    }
  });

  const output = {
    $schema: 'https://json-schema.org/draft/2020-12/schema',
    title: draft.title,
    type: 'object',
    properties,
    required,
    additionalProperties: Boolean(draft.additionalProperties),
    'x-schema-version': Number(draft.schemaVersion || 1),
  };

  if (draft.fileUpload) {
    output['x-file-upload'] = true;
  }

  return JSON.stringify(output, null, 2);
}

function readSimpleCloudConfig(contents) {
  const parsed = safeJsonParse(contents, {});

  return {
    branding: {
      name: parsed.branding?.name || 'Cloud Shell',
      primaryColor: parsed.branding?.primary_color || '#0ea5e9',
      logoPath: parsed.branding?.logo_path || 'assets/logo.svg',
    },
    customCssPath: parsed.custom_css_path || 'styles/custom.css',
    storageDir: parsed.storage_dir || '.cloud-shell/storage',
    schemaPaths: Array.isArray(parsed.schema_paths) ? [...parsed.schema_paths] : [],
    endpoints: Array.isArray(parsed.custom_endpoints)
      ? parsed.custom_endpoints.map((endpoint) => ({
          method: endpoint.method || 'GET',
          path: endpoint.path || '/api/v1/items',
          sql_query: endpoint.sql_query || 'SELECT id, name FROM items LIMIT 10;',
          name: '',
          collection: '',
          filterField: '',
          filterValue: '',
          sortField: '',
          limit: 10,
        }))
      : [],
    tunnel: {
      domain: parsed.tunnel?.domain || '',
      subdomain: parsed.tunnel?.subdomain || '',
      mode: parsed.tunnel?.mode || 'lan',
      tailscaleHostname: parsed.tunnel?.tailscale_hostname || '',
      cloudflaredToken: parsed.tunnel?.cloudflared_token || '',
    },
    corsOrigins: Array.isArray(parsed.cors_origins) ? parsed.cors_origins : [],
    appPacks: Array.isArray(parsed.app_packs) ? parsed.app_packs : [],
    compatibilityRoutes: Array.isArray(parsed.compatibility_routes) ? parsed.compatibility_routes : [],
  };
}

function buildCloudConfigJsonFromSimpleForm(draft, schemaPaths, endpoints) {
  return JSON.stringify(
    {
      branding: {
        name: draft.branding.name,
        primary_color: draft.branding.primaryColor,
        logo_path: draft.branding.logoPath,
      },
      custom_css_path: draft.customCssPath,
      storage_dir: draft.storageDir,
      schema_paths: schemaPaths,
      custom_endpoints: endpoints,
      cors_origins: draft.corsOrigins || [],
      app_packs: draft.appPacks || [],
      compatibility_routes: draft.compatibilityRoutes || [],
      tunnel: {
        domain: draft.tunnel.domain,
        subdomain: draft.tunnel.subdomain,
        mode: draft.tunnel.mode || 'lan',
        ...(draft.tunnel.tailscaleHostname ? { tailscale_hostname: draft.tunnel.tailscaleHostname } : {}),
        ...(draft.tunnel.cloudflaredToken ? { cloudflared_token: draft.tunnel.cloudflaredToken } : {}),
      },
    },
    null,
    2
  );
}

function generateRecordId() {
  if (window.crypto && typeof window.crypto.randomUUID === 'function') {
    return window.crypto.randomUUID();
  }

  return `${Date.now()}-${Math.random().toString(16).slice(2, 10)}`;
}

function defaultRecordValues(columns) {
  const values = {};

  columns.forEach((column) => {
    values[column] = column === 'id' ? generateRecordId() : '';
  });

  return values;
}

function getActiveTable(snapshot = lastExplorerSnapshot) {
  if (!snapshot) {
    return null;
  }

  return snapshot.tables?.find((table) => table.schema_name === activeTableName) ?? snapshot.tables?.[0] ?? null;
}

function explorerCellText(value) {
  return String(value ?? '').trim();
}

function explorerRowMatchesQuery(row, query) {
  if (!query) {
    return true;
  }

  const needle = query.trim().toLowerCase();

  return Object.values(row.values).some((value) => explorerCellText(value).toLowerCase().includes(needle));
}

function explorerSortRows(rows, table) {
  if (!activeExplorerSortColumn || !table.columns.includes(activeExplorerSortColumn)) {
    return rows;
  }

  return [...rows].sort((left, right) => {
    const leftValue = explorerCellText(left.values[activeExplorerSortColumn]);
    const rightValue = explorerCellText(right.values[activeExplorerSortColumn]);

    if (!leftValue && !rightValue) {
      return 0;
    }

    if (!leftValue) {
      return 1;
    }

    if (!rightValue) {
      return -1;
    }

    const comparison = leftValue.localeCompare(rightValue, undefined, { numeric: true, sensitivity: 'base' });
    return activeExplorerSortDirection === 'desc' ? -comparison : comparison;
  });
}

function getVisibleExplorerRows(table) {
  const filteredRows = table.rows.filter((row) => explorerRowMatchesQuery(row, activeExplorerQuery));
  return explorerSortRows(filteredRows, table);
}

function getExplorerPageCount(rowCount) {
  return Math.max(1, Math.ceil(rowCount / activeExplorerPageSize));
}

function getPagedExplorerRows(rows) {
  const pageCount = getExplorerPageCount(rows.length);
  activeExplorerPage = Math.min(Math.max(activeExplorerPage, 1), pageCount);
  const startIndex = (activeExplorerPage - 1) * activeExplorerPageSize;
  return rows.slice(startIndex, startIndex + activeExplorerPageSize);
}

function setExplorerPage(page) {
  activeExplorerPage = page;

  if (lastExplorerSnapshot) {
    renderExplorer(lastExplorerSnapshot);
  }
}

function setExplorerPageSize(size) {
  activeExplorerPageSize = size;
  activeExplorerPage = 1;

  if (lastExplorerSnapshot) {
    renderExplorer(lastExplorerSnapshot);
  }
}

function ensureExplorerSortColumn(table) {
  if (table.columns.includes(activeExplorerSortColumn)) {
    return;
  }

  activeExplorerSortColumn = table.columns[0] ?? null;
  activeExplorerSortDirection = 'asc';
}

function setExplorerSort(column) {
  if (activeExplorerSortColumn === column) {
    activeExplorerSortDirection = activeExplorerSortDirection === 'asc' ? 'desc' : 'asc';
  } else {
    activeExplorerSortColumn = column;
    activeExplorerSortDirection = 'asc';
  }

  activeExplorerPage = 1;

  if (lastExplorerSnapshot) {
    renderExplorer(lastExplorerSnapshot);
  }
}

function formatBytes(value) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let current = value;
  let unitIndex = 0;

  while (current >= 1024 && unitIndex < units.length - 1) {
    current /= 1024;
    unitIndex += 1;
  }

  return `${current.toFixed(unitIndex === 0 ? 0 : 1)} ${units[unitIndex]}`;
}

function setStatus(message, tone = 'neutral') {
  recordStatusNode.textContent = message;
  recordStatusNode.className = `mt-4 text-sm ${tone === 'error' ? 'text-rose-300' : tone === 'success' ? 'text-emerald-300' : 'text-slate-400'}`;
}

function extractSchemaProposal(content) {
  return extractSchemaProposals(content)[0]?.schemaJson || null;
}

function extractSchemaProposals(content) {
  const text = String(content);
  const proposals = [];
  const blockPattern = /```json\s*([\s\S]*?)```/gi;
  let match;
  while ((match = blockPattern.exec(text)) !== null) {
    try {
      const value = JSON.parse(match[1].trim());
      if (
        value &&
        typeof value === 'object' &&
        value.type === 'object' &&
        value.properties &&
        typeof value.properties === 'object'
      ) {
        const before = text.slice(Math.max(0, match.index - 500), match.index);
        const headingMatch = before.match(/(?:###\s*)?[`"]?([a-zA-Z0-9_-]+)\.schema\.json[`"]?\s*$/i)
          || before.match(/([a-zA-Z0-9_-]+)\.schema\.json/i);
        const titleName = value.title
          ? String(value.title).trim().replace(/[^a-zA-Z0-9_-]+/g, '_')
          : '';
        const name = headingMatch?.[1] || titleName || `generated_${proposals.length + 1}`;
        proposals.push({
          name: name.toLowerCase().replace(/[^a-zA-Z0-9_-]/g, '_'),
          title: value.title || name,
          schemaJson: JSON.stringify(value, null, 2),
        });
      }
    } catch (_error) {
      continue;
    }
  }
  return proposals;
}

function highlightValidationField(errorText) {
  recordEditorNode.querySelectorAll('.record-field-input').forEach((input) => {
    input.classList.remove('ring-2', 'ring-rose-400');
  });
  const message = String(errorText);
  const match = message.match(/metadata failed validation:\s*([A-Za-z_][A-Za-z0-9_.-]*):/i)
    || message.match(/([A-Za-z_][A-Za-z0-9_.-]*):/);
  if (!match) return;
  const fieldName = match[1].split('.').pop();
  const input = recordEditorNode.querySelector(`[name="${CSS.escape(fieldName)}"]`);
  if (input) {
    input.classList.add('ring-2', 'ring-rose-400');
    input.focus();
  }
}

function setHealthPill(node, value) {
  const lower = String(value || '').toLowerCase();
  node.textContent = value;
  node.className = 'health-pill';

  if (['running', 'ready', 'connected', 'ok'].includes(lower)) {
    node.classList.add('health-pill-good');
  } else if (['empty', 'starting'].includes(lower)) {
    node.classList.add('health-pill-warn');
  } else {
    node.classList.add('health-pill-bad');
  }
}

function setActiveView(view) {
  activeView = view;

  dashboardViewNode.classList.toggle('hidden', view !== 'dashboard');
  dataViewNode.classList.toggle('hidden', view !== 'data');
  settingsViewNode.classList.toggle('hidden', view !== 'settings' && view !== 'pairing' && view !== 'ai-assistant');

  navDashboardButton.classList.toggle('nav-chip-active', view === 'dashboard');
  navDataButton.classList.toggle('nav-chip-active', view === 'data');
  navPairingButton.classList.toggle('nav-chip-active', view === 'pairing');
  navSettingsButton.classList.toggle('nav-chip-active', view === 'settings');
  navAiButton.classList.toggle('nav-chip-active', view === 'ai-assistant');

  if (view !== 'data' && editorOpen) {
    hideRecordModal();
  }
}

function showRecordModal() {
  recordModalNode.classList.remove('hidden');
  recordModalNode.classList.add('flex');
  editorOpen = true;
}

function hideRecordModal() {
  recordModalNode.classList.add('hidden');
  recordModalNode.classList.remove('flex');
  editorOpen = false;
}

function syncEditorFields(table, values) {
  recordEditorNode.innerHTML = table.columns
    .map(
      (column) => `
        <label class="record-field">
          <span class="record-field-label">${escapeHtml(column)}</span>
          <input
            class="record-field-input"
            name="${escapeHtml(column)}"
            value="${escapeHtml(values[column] ?? '')}"
            ${column === 'id' || column === 'name' ? 'required' : ''}
            autocomplete="off"
            spellcheck="false"
          />
        </label>
      `
    )
    .join('');
}

function openRecordModal(table, values, mode, originalId) {
  activeTableSnapshot = table;
  editorMode = mode;
  selectedRecordId = originalId ?? values.id ?? null;
  selectedRecordTableName = table.schema_name;

  recordEditorTitleNode.textContent = mode === 'update' ? `Edit ${table.title}` : `Create ${table.title}`;
  recordModeBadgeNode.textContent = mode === 'update' ? 'Editing' : 'New';
  saveRecordButton.textContent = mode === 'update' ? 'Update' : 'Create';
  deleteRecordButton.classList.toggle('hidden', mode !== 'update');

  syncEditorFields(table, values);
  setStatus(mode === 'update' ? `Editing record ${selectedRecordId}.` : 'Fill the fields and create a new record.');
  showRecordModal();
}

function readEditorValues(table) {
  const values = {};

  table.columns.forEach((column) => {
    const input = recordEditorNode.querySelector(`[name="${CSS.escape(column)}"]`);
    values[column] = input?.value ?? '';
  });

  return values;
}

function setSettingsStatus(message, tone = 'neutral') {
  settingsStatusNode.textContent = message;
  settingsStatusNode.className = `text-sm ${tone === 'error' ? 'text-rose-300' : tone === 'success' ? 'text-emerald-300' : 'text-slate-400'}`;
}

function settingsSectionDefinition(section) {
  switch (section) {
    case 'data-schemas':
      return {
        key: section,
        label: 'Data schemas',
        title: 'Data schemas',
        path: null,
      };
    case 'cloud-config':
      return {
        key: section,
        label: 'Cloud config',
        title: 'Cloud config',
        path: settingsSnapshot?.cloud_config_path ?? 'cloud.config.json',
      };
    case 'tunneling':
      return {
        key: section,
        label: 'Tunneling',
        title: 'Tunneling',
        path: null,
      };
    case 'custom-endpoints':
      return {
        key: section,
        label: 'Custom endpoints',
        title: 'Custom endpoints',
        path: null,
      };
    case 'custom-styles':
    default:
      return {
        key: 'custom-styles',
        label: 'Custom styles',
        title: 'Custom styles',
        path: settingsSnapshot?.custom_css_path ?? 'styles/custom.css',
      };
  }
}

async function renderOnboardingStep() {
  onboardingStepNode.textContent = `Step ${onboardingStep} of 3`;
  onboardingBackButton.classList.toggle('hidden', onboardingStep === 1);
  onboardingNextButton.textContent = onboardingStep === 3 ? 'Finish setup' : 'Next';

  if (onboardingStep === 1) {
    onboardingTitleNode.textContent = 'Name & Theme';
    onboardingContentNode.innerHTML = `
      <div class="grid gap-4 lg:grid-cols-2">
        <label class="grid gap-2">
          <span class="settings-editor-label">Project name</span>
          <input id="onboarding-name" class="settings-editor-input" value="${escapeHtml(onboardingDraft.name)}" />
        </label>
        <label class="grid gap-2">
          <span class="settings-editor-label">Accent color</span>
          <input id="onboarding-color" class="settings-editor-input h-12" type="color" value="${escapeHtml(onboardingDraft.primaryColor)}" />
        </label>
      </div>
    `;
  } else if (onboardingStep === 2) {
    onboardingTitleNode.textContent = 'Where to store files';
    onboardingContentNode.innerHTML = `
      <div class="grid gap-4">
        <label class="grid gap-2">
          <span class="settings-editor-label">Local folder or mounted drive</span>
          <div class="flex gap-2">
            <input id="onboarding-storage" class="settings-editor-input flex-1" value="${escapeHtml(onboardingDraft.storageDir)}" placeholder=".cloud-shell/storage" />
            <button id="onboarding-browse-storage" type="button" class="settings-toolbar-button whitespace-nowrap">Browse...</button>
          </div>
        </label>
        <p class="text-sm text-slate-400">Use a local relative folder, or paste an absolute external drive or NAS path.</p>
      </div>
    `;
    document.getElementById('onboarding-browse-storage').addEventListener('click', async () => {
      try {
        const selected = await invoke('settings_pick_storage_directory');
        if (selected) {
          onboardingDraft.storageDir = selected;
          document.getElementById('onboarding-storage').value = selected;
        }
      } catch (error) {
        setSettingsStatus(String(error), 'error');
      }
    });
  } else {
    onboardingTitleNode.textContent = 'What do you want to host?';
    let packs = [];
    try {
      packs = await invoke('settings_list_app_packs');
    } catch (error) {
      onboardingContentNode.innerHTML = `<p class="text-sm text-rose-300">${escapeHtml(String(error))}</p>`;
      return;
    }
    onboardingContentNode.innerHTML = `
      <div class="grid gap-4">
        <div>
          <p class="settings-editor-label">App Packs</p>
          ${packs.length
            ? `<div class="mt-3 grid gap-3 sm:grid-cols-2">${packs.map((pack) => `
                <label class="flex items-start gap-3 rounded-2xl border border-white/10 bg-white/5 p-4">
                  <input type="checkbox" value="${escapeHtml(pack.id)}" data-onboarding-pack ${onboardingDraft.packIds.includes(pack.id) ? 'checked' : ''} />
                  <span>
                    <span class="block text-sm font-semibold text-white">${escapeHtml(pack.name)}</span>
                    <span class="mt-1 block text-xs text-slate-400">${escapeHtml(pack.description)}</span>
                  </span>
                </label>
              `).join('')}</div>`
            : '<p class="mt-3 text-sm text-slate-400">No App Packs are available.</p>'}
        </div>
        <div class="grid gap-3 sm:grid-cols-2">
          <button id="onboarding-custom-choice" type="button" class="settings-toolbar-button text-left">
            <span class="block text-sm font-semibold text-white">Custom</span>
            <span class="mt-1 block text-xs text-slate-400">I will set this up myself</span>
          </button>
          <button id="onboarding-ai-choice" type="button" class="settings-toolbar-button text-left">
            <span class="block text-sm font-semibold text-white">AI Assistant</span>
            <span class="mt-1 block text-xs text-slate-400">Get help with documentation links</span>
          </button>
        </div>
        <div id="onboarding-choice-status" class="hidden rounded-2xl border border-cyan-400/20 bg-cyan-400/5 p-4 text-sm text-cyan-100"></div>
      </div>
    `;
    document.getElementById('onboarding-custom-choice').addEventListener('click', async () => {
      onboardingChoice = 'custom';
      readOnboardingStepDraft();
      await finishOnboarding();
    });
    document.getElementById('onboarding-ai-choice').addEventListener('click', () => {
      onboardingChoice = 'ai';
      readOnboardingStepDraft();
      finishOnboarding().then(async () => {
        setActiveView('ai-assistant');
        await renderDedicatedAiView();
      });
    });
  }
}

function readOnboardingStepDraft() {
  if (onboardingStep === 1) {
    onboardingDraft.name = document.getElementById('onboarding-name')?.value.trim() || onboardingDraft.name;
    onboardingDraft.primaryColor = document.getElementById('onboarding-color')?.value || onboardingDraft.primaryColor;
  } else if (onboardingStep === 2) {
    onboardingDraft.storageDir = document.getElementById('onboarding-storage')?.value.trim() || onboardingDraft.storageDir;
  } else {
    onboardingDraft.packIds = Array.from(onboardingContentNode.querySelectorAll('[data-onboarding-pack]:checked'))
      .map((input) => input.value);
  }
}

async function showOnboarding() {
  onboardingStep = 1;
  await renderOnboardingStep();
  onboardingModalNode.classList.remove('hidden');
  onboardingModalNode.classList.add('flex');
}

function hideOnboarding() {
  onboardingModalNode.classList.add('hidden');
  onboardingModalNode.classList.remove('flex');
}

async function finishOnboarding() {
  try {
    await invoke('settings_complete_onboarding', {
      name: onboardingDraft.name,
      primaryColor: onboardingDraft.primaryColor,
      storageDir: onboardingDraft.storageDir,
      packIds: onboardingDraft.packIds,
    });
    hideOnboarding();
    settingsSnapshot = await invoke('settings_snapshot');
    await refreshDashboard();
  } catch (error) {
    setSettingsStatus(String(error), 'error');
  }
}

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

async function renderPairingSection() {
  settingsContentNode.innerHTML = '<div class="text-sm text-slate-400">Loading pairing status...</div>';
  let pairing;
  try {
    pairing = await invoke('auth_pairing_snapshot');
  } catch (error) {
    settingsContentNode.innerHTML = `<p class="text-sm text-rose-300">${escapeHtml(String(error))}</p>`;
    return;
  }

  const renderSnapshot = (snapshot) => {
    activePairingSnapshot = snapshot;
    settingsContentNode.innerHTML = `
      <div class="grid gap-5">
        <div class="grid gap-2 lg:grid-cols-[0.45fr_0.55fr] rounded-2xl border border-white/10 bg-slate-950/60 p-4">
          <span class="text-sm uppercase tracking-[0.2em] text-slate-400">Status</span>
          <span id="pairing-status-value" class="text-sm text-white">${escapeHtml(snapshot.status)}</span>
          <span class="text-sm uppercase tracking-[0.2em] text-slate-400">Secret path</span>
          <span id="pairing-secret-path" class="break-all text-sm text-slate-300">${escapeHtml(snapshot.secret_path)}</span>
          <span class="text-sm uppercase tracking-[0.2em] text-slate-400">Server URL</span>
          <span id="pairing-server-url" class="break-all text-sm text-cyan-300">${escapeHtml(snapshot.server_url)}</span>
        </div>
        <div class="grid gap-4 lg:grid-cols-[220px_1fr]">
          <div id="pairing-qr" class="flex min-h-[220px] items-center justify-center rounded-2xl border border-white/10 bg-white p-3">${snapshot.qr_svg || '<span class="text-sm text-slate-500">QR unavailable</span>'}</div>
          <div class="grid gap-3">
            <label class="grid gap-2">
              <span class="settings-editor-label">App name</span>
              <input id="pairing-app-name" class="settings-editor-input" placeholder="Ian's Phone - LocalListener" />
            </label>
            <div class="flex flex-wrap gap-3">
              <button id="pairing-copy-url-button" type="button" class="settings-toolbar-button">Copy server URL</button>
              <button id="pairing-copy-token-button" type="button" class="settings-toolbar-button">Copy API token</button>
              <button id="pairing-issue-token-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Issue named token</button>
            </div>
          </div>
        </div>
        <label class="grid gap-2">
          <span class="settings-editor-label">Setup token</span>
          <textarea id="pairing-setup-token" class="settings-editor-textarea settings-editor-textarea-compact" readonly>${escapeHtml(snapshot.setup_token)}</textarea>
        </label>
        <div id="pairing-app-token-list" class="grid gap-2">
          ${snapshot.app_tokens?.length
            ? snapshot.app_tokens.map((token) => `
                <div class="flex items-center justify-between gap-3 rounded-xl border border-white/10 bg-slate-950/40 px-3 py-2">
                  <span class="text-sm ${token.revoked ? 'text-slate-500 line-through' : 'text-slate-200'}">${escapeHtml(token.name)}</span>
                  ${token.revoked ? '' : `<button type="button" class="settings-toolbar-button" data-revoke-app-token="${escapeHtml(token.id)}">Revoke</button>`}
                </div>
              `).join('')
            : '<p class="text-sm text-slate-400">No named app tokens yet.</p>'}
        </div>
        <div class="flex flex-wrap gap-3">
          <button id="pairing-generate-token-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Generate token</button>
          <button id="pairing-rotate-token-button" type="button" class="settings-toolbar-button">Rotate secret and reissue</button>
        </div>
      </div>
    `;

    document.getElementById('pairing-copy-url-button').addEventListener('click', async () => {
      await navigator.clipboard.writeText(snapshot.server_url);
      setSettingsStatus('Copied server URL.', 'success');
    });
    document.getElementById('pairing-copy-token-button').addEventListener('click', async () => {
      await navigator.clipboard.writeText(snapshot.setup_token);
      setSettingsStatus('Copied API token.', 'success');
    });
    document.getElementById('pairing-generate-token-button').addEventListener('click', async () => {
      activePairingSnapshot = await invoke('auth_pairing_snapshot');
      renderSnapshot(activePairingSnapshot);
      setSettingsStatus('Generated a fresh setup token.', 'success');
    });
    document.getElementById('pairing-rotate-token-button').addEventListener('click', async () => {
      activePairingSnapshot = await invoke('auth_reissue_pairing_token');
      renderSnapshot(activePairingSnapshot);
      setSettingsStatus('Rotated the pairing secret and issued a new token.', 'success');
    });
    document.getElementById('pairing-issue-token-button').addEventListener('click', async () => {
      const appName = document.getElementById('pairing-app-name').value.trim();
      if (!appName) {
        setSettingsStatus('Enter a name for the app token.', 'error');
        return;
      }
      activePairingSnapshot = await invoke('auth_issue_app_token', { name: appName });
      renderSnapshot(activePairingSnapshot);
      setSettingsStatus(`Issued named token for ${appName}.`, 'success');
    });
    settingsContentNode.querySelectorAll('[data-revoke-app-token]').forEach((button) => {
      button.addEventListener('click', async () => {
        activePairingSnapshot = await invoke('auth_revoke_app_token', {
          tokenId: button.getAttribute('data-revoke-app-token'),
        });
        renderSnapshot(activePairingSnapshot);
        setSettingsStatus('Revoked the named app token.', 'success');
      });
    });
  };

  renderSnapshot(pairing);
}

async function renderAiAssistantSection() {
  let snapshot;
  try {
    snapshot = await invoke('ai_snapshot');
  } catch (error) {
    snapshot = null;
  }
  const provider = snapshot?.provider || 'openai';
  const baseUrl = snapshot?.base_url || (provider === 'ollama'
    ? 'http://127.0.0.1:11434'
    : 'https://api.openai.com/v1');
  const models = snapshot?.models || [];
  const model = snapshot?.model || '';
  const status = snapshot?.status || 'Configure a provider to begin.';

  settingsContentNode.innerHTML = `
    <div class="grid gap-5">
      <div class="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-white/10 bg-slate-950/60 px-4 py-3">
        <div>
          <p id="ai-model-status" class="text-sm ${models.length ? 'text-emerald-300' : 'text-slate-400'}">${escapeHtml(status)}</p>
        </div>
        <button id="ai-config-button" type="button" class="settings-toolbar-button settings-toolbar-button-primary">AI Configuration</button>
      </div>

      <div class="ai-chat-shell grid gap-4 rounded-2xl border border-white/10 bg-slate-950/60 p-4">
        <div>
          <p class="settings-editor-label">Assistant</p>
          <p class="mt-2 text-sm text-slate-400">Ask about app styling, schemas, API documentation, or what api_basement can support.</p>
          <p id="ai-notice" class="mt-2 hidden text-sm"></p>
        </div>
        <div id="ai-chat-messages" class="ai-chat-messages grid gap-3 pr-1"></div>
        <div class="grid gap-3 lg:grid-cols-[1fr_auto] lg:items-end">
          <label class="grid gap-2">
            <span class="settings-editor-label">Message or documentation URL</span>
            <textarea id="ai-chat-input" class="settings-editor-textarea settings-editor-textarea-compact" placeholder="I'm building a photo library app. Here's my API documentation: https://..."></textarea>
          </label>
          <button id="ai-chat-send" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Send</button>
        </div>
      </div>

      <div id="ai-config-modal" class="fixed inset-0 z-[70] hidden items-center justify-center bg-slate-950/80 px-4 py-8 backdrop-blur-sm">
        <div class="glass modal-shell w-full max-w-2xl border border-white/10 p-6">
          <div class="flex items-start justify-between gap-4">
            <div>
              <p class="text-xs uppercase tracking-[0.3em] text-slate-400">AI Provider</p>
              <h3 class="mt-2 text-2xl font-semibold text-white">AI Configuration</h3>
            </div>
            <button id="ai-config-close" type="button" class="rounded-full border border-white/10 bg-white/5 px-3 py-2 text-sm text-slate-200">Close</button>
          </div>
          <div class="mt-5 grid gap-4 lg:grid-cols-2">
            <label class="grid gap-2">
              <span class="settings-editor-label">AI platform</span>
              <select id="ai-provider" class="settings-editor-input">
                ${[
                  ['openai', 'OpenAI'],
                  ['anthropic', 'Anthropic'],
                  ['ollama', 'Ollama'],
                  ['openai-compatible', 'OpenAI-compatible'],
                ].map(([value, label]) => `<option value="${value}" ${provider === value ? 'selected' : ''}>${label}</option>`).join('')}
              </select>
            </label>
            <label class="grid gap-2">
              <span class="settings-editor-label">Base URL</span>
              <input id="ai-base-url" class="settings-editor-input" value="${escapeHtml(baseUrl)}" />
            </label>
            <label class="grid gap-2">
              <span class="settings-editor-label">API key</span>
              <input id="ai-api-key" class="settings-editor-input" type="password" placeholder="${snapshot?.api_key_configured ? 'Stored locally; leave blank to keep it' : 'Paste API key'}" />
            </label>
            <label class="grid gap-2">
              <span class="settings-editor-label">Model</span>
              <select id="ai-model" class="settings-editor-input">
                ${models.length
                  ? models.map((item) => `<option value="${escapeHtml(item)}" ${model === item ? 'selected' : ''}>${escapeHtml(item)}</option>`).join('')
                  : '<option value="">No models available</option>'}
              </select>
            </label>
          </div>
          <div class="mt-5 flex flex-wrap justify-end gap-3">
            <button id="ai-save-config" type="button" class="settings-toolbar-button settings-toolbar-button-primary">Save & discover models</button>
          </div>
        </div>
      </div>
    </div>
  `;

  const providerNode = document.getElementById('ai-provider');
  const configModal = document.getElementById('ai-config-modal');
  const openConfigModal = () => {
    configModal.classList.remove('hidden');
    configModal.classList.add('flex');
  };
  const closeConfigModal = () => {
    configModal.classList.add('hidden');
    configModal.classList.remove('flex');
  };
  document.getElementById('ai-config-button').addEventListener('click', openConfigModal);
  document.getElementById('ai-config-close').addEventListener('click', closeConfigModal);

  const configured = snapshot?.api_key_configured || provider === 'ollama';
  if (!configured) {
    openConfigModal();
  }

  providerNode.addEventListener('change', () => {
    const baseUrlNode = document.getElementById('ai-base-url');
    if (providerNode.value === 'anthropic') baseUrlNode.value = 'https://api.anthropic.com';
    if (providerNode.value === 'ollama') baseUrlNode.value = 'http://127.0.0.1:11434';
    if (providerNode.value === 'openai') baseUrlNode.value = 'https://api.openai.com/v1';
  });

  document.getElementById('ai-save-config').addEventListener('click', async () => {
    try {
      const next = await invoke('ai_save_config', {
        provider: providerNode.value,
        baseUrl: document.getElementById('ai-base-url').value.trim(),
        apiKey: document.getElementById('ai-api-key').value,
        model: document.getElementById('ai-model').value,
      });
      setSettingsStatus(next.status, next.models.length ? 'success' : 'neutral');
      closeConfigModal();
      await renderAiAssistantSection();
      const notice = document.getElementById('ai-notice');
      if (notice) {
        notice.classList.remove('hidden');
        notice.className = `mt-2 text-sm ${next.models.length ? 'text-emerald-300' : 'text-amber-300'}`;
        notice.textContent = next.status;
      }
    } catch (error) {
      setSettingsStatus(String(error), 'error');
    }
  });

  document.getElementById('ai-model').addEventListener('change', async (event) => {
    try {
      await invoke('ai_save_config', {
        provider: providerNode.value,
        baseUrl: document.getElementById('ai-base-url').value.trim(),
        apiKey: '',
        model: event.target.value,
      });
      setSettingsStatus(`Saved AI model ${event.target.value}.`, 'success');
      const notice = document.getElementById('ai-notice');
      if (notice) {
        notice.classList.remove('hidden');
        notice.className = 'mt-2 text-sm text-emerald-300';
        notice.textContent = `Saved AI model ${event.target.value}.`;
      }
    } catch (error) {
      setSettingsStatus(String(error), 'error');
    }
  });

  const renderChat = () => {
    const messagesNode = document.getElementById('ai-chat-messages');
    messagesNode.innerHTML = aiChatMessages.length
      ? aiChatMessages.map((message, messageIndex) => {
          const suggestedSchemas = message.role === 'assistant'
            ? extractSchemaProposals(message.content)
            : [];
          const proposalStatuses = message.proposalStatuses || {};
          return `
            <div class="rounded-2xl border border-white/10 ${message.role === 'user' ? 'bg-cyan-400/10 ml-12' : 'bg-white/5 mr-12'} p-4">
              <p class="text-xs uppercase tracking-[0.18em] text-slate-400">${message.role === 'user' ? 'You' : 'Assistant'}</p>
              <div class="mt-2 whitespace-pre-wrap text-sm leading-6 text-slate-200">${escapeHtml(message.content)}</div>
              ${suggestedSchemas.length ? `
                <div class="mt-3 grid gap-3" data-schema-proposals="${messageIndex}">
                  <p class="text-sm text-cyan-100">${suggestedSchemas.length} schema${suggestedSchemas.length === 1 ? '' : 's'} proposed. Review and choose what to add.</p>
                  ${suggestedSchemas.map((proposal, proposalIndex) => {
                    const proposalKey = `${proposal.name}:${proposalIndex}`;
                    const statusValue = proposalStatuses[proposalKey] || 'pending';
                    const status = typeof statusValue === 'object'
                      ? (statusValue.status || 'pending')
                      : statusValue;
                    return `
                      <div class="rounded-2xl border border-white/10 bg-slate-950/40 p-3">
                        ${status === 'pending' ? `
                          <div class="flex flex-wrap items-center justify-between gap-3">
                            <div>
                              <p class="text-sm font-semibold text-white">${escapeHtml(proposal.title)}</p>
                              <p class="mt-1 text-xs text-slate-400">${escapeHtml(proposal.name)}.schema.json</p>
                            </div>
                            <div class="flex items-center gap-2">
                              <input id="ai-schema-name-${messageIndex}-${proposalIndex}" class="settings-editor-input max-w-xs" value="${escapeHtml(proposal.name)}" />
                              <button type="button" class="settings-toolbar-button settings-toolbar-button-primary" data-accept-ai-schema="${messageIndex}" data-proposal-index="${proposalIndex}" data-proposal-key="${escapeHtml(proposalKey)}">Accept</button>
                              <button type="button" class="settings-toolbar-button" data-deny-ai-schema="${messageIndex}" data-proposal-key="${escapeHtml(proposalKey)}">Deny</button>
                            </div>
                          </div>
                        ` : status === 'accepted' ? `
                          <p class="text-sm text-emerald-300">Accepted and applied: ${escapeHtml(typeof statusValue === 'object'
                            ? (statusValue.path || proposal.name + '.schema.json')
                            : proposal.name + '.schema.json')}</p>
                        ` : `
                          <p class="text-sm text-slate-400">Denied: ${escapeHtml(proposal.title)}</p>
                        `}
                      </div>
                    `;
                  }).join('')}
                  ${suggestedSchemas.some((proposal, proposalIndex) =>
                    (proposalStatuses[`${proposal.name}:${proposalIndex}`] || 'pending') === 'pending'
                  ) ? `
                    <div class="flex flex-wrap gap-2">
                      <button type="button" class="settings-toolbar-button settings-toolbar-button-primary" data-accept-all-ai-schemas="${messageIndex}">Accept all</button>
                      <button type="button" class="settings-toolbar-button" data-deny-all-ai-schemas="${messageIndex}">Deny all</button>
                    </div>
                  ` : ''}
                </div>
              ` : ''}
            </div>
          `;
        }).join('')
      : '<p class="text-sm text-slate-500">Start with what you want to build and paste API documentation links if you have them.</p>';
    messagesNode.scrollTop = messagesNode.scrollHeight;
    messagesNode.querySelectorAll('[data-accept-ai-schema]').forEach((button) => {
      button.addEventListener('click', async () => {
        const messageIndex = Number(button.getAttribute('data-accept-ai-schema'));
        const proposalIndex = Number(button.getAttribute('data-proposal-index'));
        const message = aiChatMessages[messageIndex];
        const proposals = extractSchemaProposals(message?.content || '');
        const proposal = proposals[proposalIndex];
        if (!proposal) return;
        const nameInput = document.getElementById(`ai-schema-name-${messageIndex}-${proposalIndex}`);
        try {
          const proposedName = nameInput?.value.trim() || 'generated';
          const created = await invoke('ai_apply_suggested_schema', {
            name: proposedName,
            schemaJson: proposal.schemaJson,
          });
          const schemaName = created
            .replace(/^schemas\//, '')
            .replace(/\.schema\.json$/, '')
            .replace(/-/g, '_');
          activeTableName = schemaName;
          message.proposalStatuses = message.proposalStatuses || {};
          message.proposalStatuses[button.getAttribute('data-proposal-key')] = {
            status: 'accepted',
            path: created,
          };
          setSettingsStatus(`Applied schema ${created}.`, 'success');
          renderChat();
          settingsSnapshot = await invoke('settings_snapshot');
          await refreshDashboard();
          await renderAiAssistantSection();
          const notice = document.getElementById('ai-notice');
          if (notice) {
            notice.classList.remove('hidden');
            notice.className = 'mt-2 text-sm text-emerald-300';
            notice.textContent = `Applied schema ${created}. The Data view is now refreshed.`;
          }
        } catch (error) {
          setSettingsStatus(String(error), 'error');
        }
      });
    });
    messagesNode.querySelectorAll('[data-deny-ai-schema]').forEach((button) => {
      button.addEventListener('click', () => {
        const messageIndex = Number(button.getAttribute('data-deny-ai-schema'));
        const message = aiChatMessages[messageIndex];
        if (!message) return;
        message.proposalStatuses = message.proposalStatuses || {};
        message.proposalStatuses[button.getAttribute('data-proposal-key')] = 'denied';
        renderChat();
        setSettingsStatus('Schema proposal denied.', 'neutral');
      });
    });
    messagesNode.querySelectorAll('[data-accept-all-ai-schemas]').forEach((button) => {
      button.addEventListener('click', async () => {
        const messageIndex = Number(button.getAttribute('data-accept-all-ai-schemas'));
        const message = aiChatMessages[messageIndex];
        const proposals = extractSchemaProposals(message?.content || '');
        for (let proposalIndex = 0; proposalIndex < proposals.length; proposalIndex += 1) {
          const proposal = proposals[proposalIndex];
          const proposalKey = `${proposal.name}:${proposalIndex}`;
          const statusValue = message.proposalStatuses?.[proposalKey] || 'pending';
          if (statusValue !== 'pending') continue;
          const nameInput = document.getElementById(`ai-schema-name-${messageIndex}-${proposalIndex}`);
          const proposedName = nameInput?.value.trim() || proposal.name;
          try {
            const created = await invoke('ai_apply_suggested_schema', {
              name: proposedName,
              schemaJson: proposal.schemaJson,
            });
            message.proposalStatuses = message.proposalStatuses || {};
            message.proposalStatuses[proposalKey] = {
              status: 'accepted',
              path: created,
            };
          } catch (error) {
            setSettingsStatus(String(error), 'error');
          }
        }
        await refreshDashboard();
        await renderAiAssistantSection();
        setSettingsStatus('Processed all schema proposals.', 'success');
      });
    });
    messagesNode.querySelectorAll('[data-deny-all-ai-schemas]').forEach((button) => {
      button.addEventListener('click', () => {
        const messageIndex = Number(button.getAttribute('data-deny-all-ai-schemas'));
        const message = aiChatMessages[messageIndex];
        const proposals = extractSchemaProposals(message?.content || '');
        message.proposalStatuses = message.proposalStatuses || {};
        proposals.forEach((proposal, proposalIndex) => {
          const proposalKey = `${proposal.name}:${proposalIndex}`;
          if ((message.proposalStatuses[proposalKey] || 'pending') === 'pending') {
            message.proposalStatuses[proposalKey] = 'denied';
          }
        });
        renderChat();
        setSettingsStatus('Denied all pending schema proposals.', 'neutral');
      });
    });
  };
  renderChat();

  const sendAiMessage = async () => {
    const input = document.getElementById('ai-chat-input');
    const content = input.value.trim();
    if (!content) return;
    aiChatMessages.push({ role: 'user', content });
    input.value = '';
    aiChatMessages.push({ role: 'assistant', content: 'Thinking...' });
    renderChat();
    try {
      const response = await invoke('ai_chat', { messages: aiChatMessages.slice(0, -1) });
      aiChatMessages[aiChatMessages.length - 1] = { role: 'assistant', content: response.reply };
      renderChat();
    } catch (error) {
      aiChatMessages[aiChatMessages.length - 1] = { role: 'assistant', content: `Error: ${String(error)}` };
      renderChat();
    }
  };

  document.getElementById('ai-chat-send').addEventListener('click', sendAiMessage);
  document.getElementById('ai-chat-input').addEventListener('keydown', (event) => {
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      sendAiMessage();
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
  settingsBlankStateNode.classList.add('hidden');
  settingsShellNode.classList.remove('hidden');
  settingsModeToggleNode.classList.add('hidden');
  settingsShellNode.classList.remove('lg:grid');
  settingsShellNode.classList.remove('lg:grid-cols-[0.28fr_0.72fr]');
  const sidebar = document.getElementById('settings-sidebar-shell');
  if (sidebar) sidebar.classList.add('hidden');
  settingsSectionEyebrowNode.textContent = 'AI Assistant';
  settingsSectionTitleNode.textContent = 'AI Assistant';
  await renderAiAssistantSection();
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

function renderExplorer(snapshot) {
  lastExplorerSnapshot = snapshot;
  const tables = snapshot.tables ?? [];
  const activeTable = getActiveTable(snapshot);

  if (!activeTable) {
    schemaTitleNode.textContent = 'No tables configured';
    rowCountNode.textContent = '0 rows';
    tableTabsNode.innerHTML = '';
    columnsNode.innerHTML = '';
    rowsNode.innerHTML = '<tr><td class="px-5 py-4 text-slate-500" colspan="5">No schema files were loaded.</td></tr>';
    return;
  }

  activeTableName = activeTable.schema_name;
  ensureExplorerSortColumn(activeTable);

  const visibleRows = getVisibleExplorerRows(activeTable);
  const pageCount = getExplorerPageCount(visibleRows.length);
  const pagedRows = getPagedExplorerRows(visibleRows);
  const pageStart = visibleRows.length === 0 ? 0 : ((activeExplorerPage - 1) * activeExplorerPageSize) + 1;
  const pageEnd = visibleRows.length === 0 ? 0 : Math.min(activeExplorerPage * activeExplorerPageSize, visibleRows.length);
  schemaTitleNode.textContent = activeTable.title;
  rowCountNode.textContent = activeExplorerQuery.trim()
    ? `${visibleRows.length} of ${activeTable.rows.length} row${activeTable.rows.length === 1 ? '' : 's'}`
    : `${visibleRows.length} row${visibleRows.length === 1 ? '' : 's'}`;
  explorerPageSummaryNode.textContent = `Page ${activeExplorerPage} of ${pageCount}${visibleRows.length ? ` · ${pageStart}-${pageEnd} of ${visibleRows.length}` : ''}`;
  explorerPrevPageButton.disabled = activeExplorerPage <= 1;
  explorerNextPageButton.disabled = activeExplorerPage >= pageCount;

  tableTabsNode.innerHTML = tables
    .map(
      (table) => `
        <button
          data-table="${table.schema_name}"
          class="rounded-full border px-4 py-2 text-sm transition ${
            table.schema_name === activeTable.schema_name
              ? 'border-[color:var(--brand-primary)] bg-[color:var(--brand-primary)]/15 text-white'
              : 'border-white/10 bg-white/5 text-slate-300 hover:bg-white/10'
          }"
          type="button"
        >
          ${table.title}
        </button>
      `
    )
    .join('');

  tableTabsNode.querySelectorAll('button[data-table]').forEach((button) => {
    button.addEventListener('click', () => {
      activeTableName = button.getAttribute('data-table');
      selectedRecordId = null;
      activeExplorerPage = 1;
      if (editorOpen) {
        hideRecordModal();
      }
      renderExplorer(snapshot);
    });
  });

  columnsNode.innerHTML = `
    <tr>
      ${activeTable.columns
        .map((column) => {
          const isActiveSort = activeExplorerSortColumn === column;
          const sortIndicator = isActiveSort ? (activeExplorerSortDirection === 'asc' ? '↑' : '↓') : '↕';

          return `
            <th class="px-5 py-4">
              <button
                type="button"
                data-sort-column="${escapeHtml(column)}"
                class="inline-flex items-center gap-2 text-left text-xs uppercase tracking-[0.2em] text-slate-400 transition hover:text-slate-200"
              >
                <span>${escapeHtml(column)}</span>
                <span class="text-[10px] ${isActiveSort ? 'text-white' : 'text-slate-500'}">${sortIndicator}</span>
              </button>
            </th>
          `;
        })
        .join('')}
      <th class="px-5 py-4">Actions</th>
    </tr>
  `;

  columnsNode.querySelectorAll('button[data-sort-column]').forEach((button) => {
    button.addEventListener('click', () => {
      const column = button.getAttribute('data-sort-column');

      if (column) {
        setExplorerSort(column);
      }
    });
  });

  rowsNode.innerHTML = pagedRows.length
    ? pagedRows
        .map(
          (row) => `
            <tr class="cursor-pointer hover:bg-white/5 ${row.values.id && row.values.id === selectedRecordId ? 'record-row-selected' : ''}" data-record-id="${escapeHtml(row.values.id ?? '')}">
              ${activeTable.columns
                .map((column) => `<td class="px-5 py-4 text-slate-200">${row.values[column] ?? ''}</td>`)
                .join('')}
              <td class="px-5 py-4 text-slate-200">
                <button
                  type="button"
                  class="record-action-button"
                  data-edit-record="${escapeHtml(row.values.id ?? '')}"
                >
                  Edit
                </button>
              </td>
            </tr>
          `
        )
        .join('')
    : `<tr><td class="px-5 py-4 text-slate-500" colspan="${activeTable.columns.length + 1}">${activeTable.rows.length ? 'No rows match your search.' : 'This table has no rows yet.'}</td></tr>`;

  rowsNode.querySelectorAll('tr[data-record-id]').forEach((rowElement) => {
    rowElement.addEventListener('click', () => {
      const selectedId = rowElement.getAttribute('data-record-id');
      const selectedRow = activeTable.rows.find((row) => row.values.id === selectedId);

      if (selectedRow) {
        selectedRecordId = selectedId;
        openRecordModal(activeTable, { ...selectedRow.values }, 'update', selectedId);
      }
    });
  });

  rowsNode.querySelectorAll('button[data-edit-record]').forEach((button) => {
    button.addEventListener('click', (event) => {
      event.stopPropagation();
      const recordId = button.getAttribute('data-edit-record');
      const selectedRow = activeTable.rows.find((row) => row.values.id === recordId);

      if (selectedRow) {
        selectedRecordId = recordId;
        openRecordModal(activeTable, { ...selectedRow.values }, 'update', recordId);
      }
    });
  });
}

async function refreshDashboard() {
  const [dashboardResult, explorerResult, settingsResult] = await Promise.allSettled([
    invoke('dashboard_snapshot'),
    invoke('data_explorer_snapshot'),
    invoke('settings_snapshot'),
  ]);

  if (settingsResult.status === 'fulfilled') {
    settingsSnapshot = settingsResult.value;
    if (settingsSnapshot.onboarding_required && !onboardingTriggered) {
      onboardingTriggered = true;
      showOnboarding().catch((error) => console.error(error));
    }
  }

  if (dashboardResult.status === 'fulfilled') {
    lastDashboardSnapshot = dashboardResult.value;
    const dashboardSnapshot = dashboardResult.value;

    customCssNode.textContent = dashboardSnapshot.custom_css;
    brandNameNode.textContent = dashboardSnapshot.brand_name;
    daemonBadgeNode.textContent = dashboardSnapshot.daemon_status.toUpperCase();
    cpuUsageNode.textContent = `${dashboardSnapshot.cpu_usage.toFixed(1)}%`;
    memoryUsageNode.textContent = `${formatBytes(dashboardSnapshot.memory_used)} / ${formatBytes(dashboardSnapshot.memory_total)}`;
    diskUsageNode.textContent = `${formatBytes(dashboardSnapshot.disk_used)} / ${formatBytes(dashboardSnapshot.disk_total)}`;
    tunnelStatusNode.textContent = dashboardSnapshot.tunnel_status;
    tunnelUrlNode.textContent = dashboardSnapshot.tunnel_url ?? 'Waiting for tunnel...';
    tunnelBackendNode.textContent = dashboardSnapshot.tunnel_backend;
    tunnelDetailsNode.textContent = dashboardSnapshot.tunnel_details;
    accentSwatchNode.style.background = dashboardSnapshot.primary_color;
    accentValueNode.textContent = dashboardSnapshot.primary_color;

    setHealthPill(daemonHealthNode, dashboardSnapshot.daemon_status);
    setHealthPill(storageHealthNode, dashboardSnapshot.storage_status);
    setHealthPill(tunnelHealthNode, dashboardSnapshot.tunnel_status);
  } else {
    setHealthPill(daemonHealthNode, 'failed');
    setHealthPill(storageHealthNode, 'failed');
    setHealthPill(tunnelHealthNode, 'failed');
    explorerBannerNode.textContent = String(dashboardResult.reason);
    explorerBannerNode.className = 'mt-4 rounded-2xl border border-rose-400/30 bg-rose-400/10 px-4 py-3 text-sm text-rose-100';
  }

  if (explorerResult.status === 'fulfilled') {
    const explorerSnapshot = explorerResult.value;

    if (!activeTableName) {
      activeTableName = explorerSnapshot.active_table ?? null;
    }

    const hasTables = (explorerSnapshot.tables ?? []).length > 0;
    setHealthPill(explorerHealthNode, hasTables ? 'ready' : 'empty');
    explorerBannerNode.textContent = hasTables ? 'Explorer data loaded.' : 'No schema files were loaded.';
    explorerBannerNode.className = hasTables
      ? 'mt-4 rounded-2xl border border-emerald-400/30 bg-emerald-400/10 px-4 py-3 text-sm text-emerald-100'
      : 'mt-4 rounded-2xl border border-amber-400/30 bg-amber-400/10 px-4 py-3 text-sm text-amber-100';

    renderExplorer(explorerSnapshot);
  } else {
    setHealthPill(explorerHealthNode, 'failed');
    explorerBannerNode.textContent = String(explorerResult.reason);
    explorerBannerNode.className = 'mt-4 rounded-2xl border border-rose-400/30 bg-rose-400/10 px-4 py-3 text-sm text-rose-100';
    rowsNode.innerHTML = `<tr><td class="px-5 py-4 text-rose-300" colspan="${(lastExplorerSnapshot?.tables?.[0]?.columns.length ?? 0) + 1}">Failed to load explorer snapshot.</td></tr>`;
  }
}

function getCurrentTableOrThrow() {
  const table = getActiveTable();

  if (!table) {
    throw new Error('No table is available.');
  }

  return table;
}

async function openNewRecord() {
  setActiveView('data');

  const table = getCurrentTableOrThrow();
  selectedRecordId = null;
  openRecordModal(table, defaultRecordValues(table.columns), 'create', null);
}

async function saveRecord() {
  const table = activeTableSnapshot ?? getCurrentTableOrThrow();
  const values = readEditorValues(table);

  try {
    if (editorMode === 'update' && selectedRecordId) {
      await invoke('data_explorer_update_record', {
        tableName: table.schema_name,
        originalId: selectedRecordId,
        values,
      });
      setStatus(`Updated ${table.title}.`, 'success');
    } else {
      await invoke('data_explorer_create_record', {
        tableName: table.schema_name,
        values,
      });
      setStatus(`Created a new ${table.title} record.`, 'success');
    }

    selectedRecordId = null;
    hideRecordModal();
    await refreshDashboard();
  } catch (error) {
    highlightValidationField(String(error));
    setStatus(String(error), 'error');
  }
}

async function deleteRecord() {
  const tableName = selectedRecordTableName ?? activeTableSnapshot?.schema_name;
  const recordId = selectedRecordId;

  if (!tableName || !recordId) {
    setStatus('Select a record before deleting it.', 'error');
    return;
  }

  setStatus(`Deleting ${recordId}...`);

  try {
    await invoke('data_explorer_delete_record', {
      tableName,
      id: recordId,
    });

    selectedRecordId = null;
    selectedRecordTableName = null;
    hideRecordModal();
    await refreshDashboard();
    setStatus('Record deleted.', 'success');
  } catch (error) {
    setStatus(String(error), 'error');
  }
}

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
