<script lang="ts">
  import AuthGate from './components/AuthGate.svelte';
  import {
    getAuthStatus,
    healthCheck,
    logout,
    normalizeCommandError,
    type AuthStatus,
    type SessionUser,
  } from './lib/tauri';
  import DashboardPage from './pages/DashboardPage.svelte';
  import MasterDataPage from './pages/MasterDataPage.svelte';
  import StockMovementPage from './pages/StockMovementPage.svelte';

  type TabId = 'dashboard' | 'ledger' | 'master';

  const STORAGE_INIT_ERROR = 'Penyimpanan lokal gagal dimuat. Coba mulai ulang aplikasi.';

  let activeTab = $state<TabId>('dashboard');
  let startupError = $state<string | null>(null);
  let authStatus = $state<AuthStatus | null>(null);
  let authLoading = $state(true);
  let authError = $state<string | null>(null);
  let locking = $state(false);
  let initialized = false;

  const ALL_TABS: Array<{ id: TabId; label: string; shortcut: string }> = [
    { id: 'dashboard', label: 'Dashboard Prediksi', shortcut: 'Alt+1' },
    { id: 'ledger', label: 'Mutasi Stok', shortcut: 'Alt+2' },
    { id: 'master', label: 'Master Produk & Supplier', shortcut: 'Alt+3' },
  ];

  const currentUser = $derived(authStatus?.current_user ?? null);
  const visibleTabs = $derived(
    currentUser?.role === 'owner' ? ALL_TABS : ALL_TABS.filter((tab) => tab.id === 'ledger'),
  );

  async function refreshAuthStatus() {
    authLoading = true;
    authError = null;
    try {
      const status = await getAuthStatus();
      authStatus = status;
      startupError = null;
      if (status.current_user?.role === 'cashier') {
        activeTab = 'ledger';
      }
    } catch {
      startupError = STORAGE_INIT_ERROR;
    } finally {
      authLoading = false;
    }
  }

  async function checkBackendAndAuth() {
    authLoading = true;
    startupError = null;
    try {
      await healthCheck();
      await refreshAuthStatus();
    } catch {
      startupError = STORAGE_INIT_ERROR;
      authLoading = false;
    }
  }

  $effect(() => {
    if (initialized) {
      return;
    }
    initialized = true;
    void checkBackendAndAuth();
  });

  // Never allow Cashier session to remain on Owner-only tabs.
  $effect(() => {
    if (currentUser?.role === 'cashier' && activeTab !== 'ledger') {
      activeTab = 'ledger';
    }
  });

  async function handleAuthenticated(user: SessionUser) {
    activeTab = user.role === 'cashier' ? 'ledger' : 'dashboard';
    try {
      authStatus = await getAuthStatus();
    } catch {
      authStatus = {
        has_owner: true,
        current_user: user,
        active_users: authStatus?.active_users ?? [{ id: user.id, name: user.name, role: user.role }],
      };
    }
  }

  async function handleUserUpdated(updatedUser: SessionUser) {
    try {
      authStatus = await getAuthStatus();
    } catch {
      if (authStatus) {
        authStatus = {
          ...authStatus,
          current_user: updatedUser,
          active_users: authStatus.active_users.map((u) =>
            u.id === updatedUser.id ? { id: u.id, name: updatedUser.name, role: u.role } : u,
          ),
        };
      }
    }
  }

  async function handleLockAccount() {
    if (locking) {
      return;
    }
    locking = true;
    authError = null;
    try {
      await logout();
      await refreshAuthStatus();
    } catch (err) {
      authError = normalizeCommandError(err).message;
    } finally {
      locking = false;
    }
  }

  function handleWindowKeydown(event: KeyboardEvent) {
    if (!currentUser) {
      return;
    }

    if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === 'l') {
      event.preventDefault();
      void handleLockAccount();
      return;
    }

    if (!event.altKey || event.ctrlKey || event.metaKey) {
      return;
    }

    if (event.key === '1' && currentUser.role === 'owner') {
      event.preventDefault();
      activeTab = 'dashboard';
    } else if (event.key === '2') {
      event.preventDefault();
      activeTab = 'ledger';
    } else if (event.key === '3' && currentUser.role === 'owner') {
      event.preventDefault();
      activeTab = 'master';
    }
  }
</script>

<svelte:window onkeydown={handleWindowKeydown} />

{#if authLoading && !authStatus && !startupError}
  <main class="flex min-h-screen items-center justify-center bg-slate-100 px-4 text-slate-900">
    <div class="w-full max-w-md rounded-md border border-slate-300 bg-white p-6 text-center">
      <h1 class="text-lg font-bold text-slate-900">StockPilot</h1>
      <p class="mt-2 text-sm text-slate-700">Memuat penyimpanan lokal dan status akun...</p>
    </div>
  </main>
{:else if startupError && !authStatus}
  <main class="flex min-h-screen items-center justify-center bg-slate-100 px-4 text-slate-900">
    <div class="w-full max-w-md rounded-md border border-red-300 bg-white p-6">
      <h1 class="text-lg font-bold text-slate-900">StockPilot</h1>
      <div
        role="alert"
        class="mt-3 rounded border border-red-300 bg-red-50 px-3 py-2 text-sm font-medium text-[#b91c1c]"
      >
        {startupError}
      </div>
      <button
        type="button"
        onclick={() => {
          void checkBackendAndAuth();
        }}
        class="mt-4 min-h-11 w-full rounded bg-[#0f766e] px-4 py-2 text-sm font-semibold text-white hover:bg-[#115e59]"
      >
        Coba Muat Ulang
      </button>
    </div>
  </main>
{:else if !authStatus || !currentUser}
  <main>
    <AuthGate
      authStatus={authStatus ?? { has_owner: true, current_user: null, active_users: [] }}
      onAuthenticated={handleAuthenticated}
      onRetryStatus={checkBackendAndAuth}
    />
  </main>
{:else}
  <div class="min-h-screen bg-slate-100 text-slate-900">
    <header class="border-b border-slate-300 bg-white">
      <div class="mx-auto flex max-w-7xl flex-wrap items-center justify-between gap-3 px-4 py-3">
        <div class="flex items-center gap-3">
          <div
            aria-hidden="true"
            class="flex h-8 w-8 items-center justify-center rounded bg-[#0f766e] font-mono text-sm font-bold text-white"
          >
            SP
          </div>
          <div>
            <h1 class="text-base font-bold tracking-tight text-slate-900">StockPilot</h1>
            <p class="text-xs text-slate-600">Inventaris Offline & Prediksi Restock</p>
          </div>
        </div>

        <nav aria-label="Navigasi utama">
          <div role="tablist" class="flex flex-wrap gap-2">
            {#each visibleTabs as tab (tab.id)}
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === tab.id}
                onclick={() => {
                  activeTab = tab.id;
                }}
                class="flex min-h-10 items-center gap-2 rounded px-3 py-2 text-sm font-semibold {activeTab === tab.id
                  ? 'bg-[#0f766e] text-white'
                  : 'border border-slate-300 bg-white text-slate-800 hover:bg-slate-100'}"
              >
                <span>{tab.label}</span>
                <span class="font-mono text-xs opacity-80">{tab.shortcut}</span>
              </button>
            {/each}
          </div>
        </nav>

        <div class="flex flex-wrap items-center gap-2">
          <div
            class="flex items-center gap-2 rounded border border-slate-300 bg-slate-50 px-2.5 py-1.5"
            aria-label="Petugas aktif"
          >
            <span class="text-xs font-semibold text-slate-900">{currentUser.name}</span>
            <span
              class="rounded border px-1.5 py-0.5 text-xs font-semibold {currentUser.role === 'owner'
                ? 'border-teal-300 bg-teal-50 text-[#0f766e]'
                : 'border-slate-300 bg-white text-slate-800'}"
            >
              {currentUser.role === 'owner' ? 'Owner' : 'Kasir'}
            </span>
          </div>

          <button
            type="button"
            onclick={() => {
              void handleLockAccount();
            }}
            disabled={locking}
            class="flex min-h-10 items-center gap-1.5 rounded border border-slate-300 bg-white px-3 py-1.5 text-xs font-semibold text-slate-800 hover:bg-slate-100 disabled:opacity-50"
          >
            <span>{locking ? 'Mengunci...' : 'Kunci / Ganti Akun'}</span>
            <span class="font-mono text-xs text-slate-600">Ctrl+L</span>
          </button>
        </div>
      </div>

      {#if startupError || authError}
        <div
          role="alert"
          class="mx-auto max-w-7xl border-t border-red-200 bg-red-50 px-4 py-2 text-xs font-medium text-[#b91c1c]"
        >
          {startupError || authError}
        </div>
      {/if}
    </header>

    <main class="mx-auto max-w-7xl px-4 py-5">
      {#if activeTab === 'dashboard' && currentUser.role === 'owner'}
        <DashboardPage />
      {:else if activeTab === 'master' && currentUser.role === 'owner'}
        <MasterDataPage {currentUser} onUserUpdated={handleUserUpdated} />
      {:else}
        <StockMovementPage userRole={currentUser.role} />
      {/if}
    </main>
  </div>
{/if}
