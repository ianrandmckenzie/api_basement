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

