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

