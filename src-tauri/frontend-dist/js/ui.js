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
  settingsContentRenderVersion += 1;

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

