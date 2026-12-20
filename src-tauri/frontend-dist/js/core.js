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

