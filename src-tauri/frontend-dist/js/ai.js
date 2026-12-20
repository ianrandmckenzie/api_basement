async function renderAiAssistantSection(renderVersion = settingsContentRenderVersion) {
  let snapshot;
  try {
    snapshot = await invoke('ai_snapshot');
  } catch (error) {
    snapshot = null;
  }
  if (activeView !== 'ai-assistant' || renderVersion !== settingsContentRenderVersion) {
    return;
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

