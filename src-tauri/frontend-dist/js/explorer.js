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

