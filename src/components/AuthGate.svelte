<script lang="ts">
  import { tick } from 'svelte';
  import {
    loginWithPin,
    normalizeCommandError,
    type AuthStatus,
    type SessionUser,
  } from '../lib/tauri';

  interface Props {
    authStatus: AuthStatus;
    onAuthenticated: (user: SessionUser) => Promise<void> | void;
    onRetryStatus: () => Promise<void> | void;
  }

  let { authStatus, onAuthenticated, onRetryStatus }: Props = $props();

  let selectedUserId = $state<number | null>(null);
  let loginPin = $state('');
  let pinInputEl = $state<HTMLInputElement | null>(null);
  let profileButtonEls = $state<Array<HTMLButtonElement | null>>([]);

  let submitting = $state(false);
  let errorMessage = $state<string | null>(null);
  let lockSecondsRemaining = $state(0);

  const singleUser = $derived(
    authStatus.active_users.length === 1 ? authStatus.active_users[0] : null,
  );
  const selectedUser = $derived(
    authStatus.active_users.find((u) => u.id === selectedUserId) ?? null,
  );

  function sanitizePinDigits(raw: string): string {
    return raw.replace(/\D/g, '').slice(0, 6);
  }

  function extractLockoutSeconds(message: string): number {
    const match = message.match(/(\d+)\s*detik/i);
    if (!match) {
      return 0;
    }
    const parsed = Number.parseInt(match[1], 10);
    return Number.isFinite(parsed) && parsed > 0 ? parsed : 0;
  }

  $effect(() => {
    if (lockSecondsRemaining <= 0) {
      return;
    }
    const timer = setInterval(() => {
      lockSecondsRemaining = Math.max(0, lockSecondsRemaining - 1);
    }, 1000);
    return () => clearInterval(timer);
  });

  // Focus PIN input immediately when only 1 active profile exists, or first profile when multiple exist.
  $effect(() => {
    const users = authStatus.active_users;

    void (async () => {
      if (users.length === 1) {
        selectedUserId = users[0].id;
        await tick();
        pinInputEl?.focus();
        return;
      }

      if (selectedUserId !== null && !users.some((u) => u.id === selectedUserId)) {
        selectedUserId = null;
      }

      if (users.length > 1 && selectedUserId === null) {
        await tick();
        profileButtonEls[0]?.focus();
      }
    })();
  });

  async function selectProfile(userId: number, focusPin = true) {
    selectedUserId = userId;
    errorMessage = null;
    lockSecondsRemaining = 0;
    loginPin = '';
    if (focusPin) {
      await tick();
      pinInputEl?.focus();
    }
  }

  function handleProfileKeydown(event: KeyboardEvent, index: number) {
    const users = authStatus.active_users;
    if (users.length === 0) {
      return;
    }

    if (event.key === 'ArrowRight' || event.key === 'ArrowDown') {
      event.preventDefault();
      const nextIndex = (index + 1) % users.length;
      void selectProfile(users[nextIndex].id, false);
      profileButtonEls[nextIndex]?.focus();
    } else if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') {
      event.preventDefault();
      const prevIndex = (index - 1 + users.length) % users.length;
      void selectProfile(users[prevIndex].id, false);
      profileButtonEls[prevIndex]?.focus();
    } else if (event.key === 'Enter') {
      event.preventDefault();
      void selectProfile(users[index].id, true);
    }
  }

  async function handleLoginSubmit(event: SubmitEvent) {
    event.preventDefault();
    const targetUserId = singleUser?.id ?? selectedUserId;
    if (targetUserId === null) {
      errorMessage = 'Pilih profil pengguna terlebih dahulu.';
      profileButtonEls[0]?.focus();
      return;
    }
    if (!/^\d{4,6}$/.test(loginPin)) {
      errorMessage = 'Masukkan PIN 4 sampai 6 angka.';
      await tick();
      pinInputEl?.focus();
      return;
    }

    submitting = true;
    errorMessage = null;
    try {
      const sessionUser = await loginWithPin(targetUserId, loginPin);
      loginPin = '';
      lockSecondsRemaining = 0;
      await onAuthenticated(sessionUser);
    } catch (err) {
      const parsed = normalizeCommandError(err);
      errorMessage = parsed.message;
      const secs = extractLockoutSeconds(parsed.message);
      if (secs > 0) {
        lockSecondsRemaining = secs;
      }
      loginPin = '';
      await tick();
      pinInputEl?.focus();
    } finally {
      submitting = false;
    }
  }
</script>

<div class="flex min-h-screen items-center justify-center bg-slate-100 px-4 py-8 text-slate-900">
  <section
    aria-labelledby="auth-gate-title"
    class="w-full max-w-md rounded-md border border-slate-300 border-t-4 border-t-[#0f766e] bg-white p-6"
  >
    <div class="flex items-center gap-3 border-b border-slate-200 pb-4">
      <div
        aria-hidden="true"
        class="flex h-10 w-10 shrink-0 items-center justify-center rounded bg-[#0f766e] font-mono text-sm font-bold text-white"
      >
        SP
      </div>
      <div>
        <h1 id="auth-gate-title" class="text-lg font-bold tracking-tight text-slate-900">
          StockPilot
        </h1>
        <p class="text-xs font-medium text-slate-700">Masuk dengan PIN Petugas</p>
      </div>
    </div>

    {#if authStatus.active_users.length === 0}
      <div class="mt-5 space-y-4">
        <div
          role="alert"
          class="rounded border border-amber-300 bg-amber-50 px-3 py-3 text-sm font-medium text-[#92400e]"
        >
          Tidak ada profil akun aktif yang tersedia. Muat ulang status sistem untuk memeriksa kembali.
        </div>
        <button
          type="button"
          onclick={() => {
            void onRetryStatus();
          }}
          class="min-h-11 w-full rounded border border-slate-300 bg-white px-4 py-2 text-sm font-semibold text-slate-800 hover:bg-slate-100"
        >
          Muat Ulang Status Akun
        </button>
      </div>
    {:else}
      <div class="mt-5 space-y-5">
        {#if singleUser}
          <div class="flex items-center justify-between gap-2 rounded border border-slate-300 bg-slate-50 px-3 py-2.5">
            <div>
              <p class="text-xs font-medium text-slate-600">Akun Aktif</p>
              <p class="text-sm font-semibold text-slate-900">{singleUser.name}</p>
            </div>
            <span
              class="shrink-0 rounded border px-2 py-0.5 text-xs font-semibold {singleUser.role === 'owner'
                ? 'border-teal-300 bg-teal-50 text-[#0f766e]'
                : 'border-slate-300 bg-white text-slate-800'}"
            >
              {singleUser.role === 'owner' ? 'Owner' : 'Kasir'}
            </span>
          </div>
        {:else}
          <div>
            <p id="profile-group-label" class="text-sm font-medium text-slate-800">
              Pilih Profil Akun ({authStatus.active_users.length} aktif)
            </p>
            <div
              role="radiogroup"
              aria-labelledby="profile-group-label"
              class="mt-2 grid gap-2 sm:grid-cols-2"
            >
              {#each authStatus.active_users as user, index (user.id)}
                <button
                  type="button"
                  bind:this={profileButtonEls[index]}
                  role="radio"
                  aria-checked={selectedUserId === user.id}
                  onclick={() => {
                    void selectProfile(user.id, true);
                  }}
                  onkeydown={(event) => handleProfileKeydown(event, index)}
                  class="flex min-h-11 items-center justify-between gap-2 rounded px-3 py-2.5 text-left {selectedUserId === user.id
                    ? 'border-2 border-[#0f766e] bg-teal-50 text-slate-900'
                    : 'border border-slate-300 bg-white text-slate-900 hover:bg-slate-50'}"
                >
                  <span class="truncate text-sm font-semibold text-slate-900">{user.name}</span>
                  <span
                    class="shrink-0 rounded border px-2 py-0.5 text-xs font-semibold {user.role === 'owner'
                      ? 'border-teal-300 bg-white text-[#0f766e]'
                      : 'border-slate-300 bg-slate-100 text-slate-800'}"
                  >
                    {user.role === 'owner' ? 'Owner' : 'Kasir'}
                  </span>
                </button>
              {/each}
            </div>
            <p class="mt-1.5 text-xs text-slate-600">
              Gunakan klik, Tab, atau tombol panah untuk memilih profil.
            </p>
          </div>
        {/if}

        <form
          onsubmit={handleLoginSubmit}
          class="space-y-4 {singleUser ? '' : 'border-t border-slate-200 pt-4'}"
        >
          <div>
            <div class="flex items-center justify-between gap-2">
              <label for="login-pin" class="block text-sm font-medium text-slate-800">
                Masukkan PIN
              </label>
              {#if !singleUser && selectedUser}
                <span class="text-xs font-medium text-slate-700">
                  Akun: <strong class="text-slate-900">{selectedUser.name}</strong>
                </span>
              {/if}
            </div>
            <input
              id="login-pin"
              bind:this={pinInputEl}
              value={loginPin}
              oninput={(e) => {
                loginPin = sanitizePinDigits((e.currentTarget as HTMLInputElement).value);
              }}
              type="password"
              inputmode="numeric"
              pattern={"[0-9]{4,6}"}
              maxlength={6}
              autocomplete="current-password"
              disabled={(singleUser === null && selectedUserId === null) || submitting}
              placeholder="PIN 4-6 digit"
              class="mt-1 w-full rounded border border-slate-300 bg-white px-3 py-2.5 font-mono text-lg tracking-[0.3em] tabular-nums text-slate-900 disabled:bg-slate-100"
            />
          </div>

          {#if errorMessage}
            <div
              role="alert"
              class="rounded border px-3 py-2 text-sm font-medium {lockSecondsRemaining > 0
                ? 'border-amber-300 bg-amber-50 text-[#92400e]'
                : 'border-red-300 bg-red-50 text-[#b91c1c]'}"
            >
              <p>{errorMessage}</p>
              {#if lockSecondsRemaining > 0}
                <p class="mt-1 font-mono text-xs font-semibold tabular-nums">
                  Sisa waktu kunci: {lockSecondsRemaining} detik
                </p>
              {/if}
            </div>
          {/if}

          <button
            type="submit"
            disabled={(singleUser === null && selectedUserId === null) ||
              submitting ||
              lockSecondsRemaining > 0}
            class="min-h-11 w-full rounded bg-[#0f766e] px-4 py-2.5 text-sm font-semibold text-white hover:bg-[#115e59] disabled:opacity-50"
          >
            {submitting
              ? 'Memverifikasi PIN...'
              : lockSecondsRemaining > 0
                ? `Terkunci (${lockSecondsRemaining} dtk)`
                : 'Masuk dengan PIN'}
          </button>
        </form>
      </div>
    {/if}
  </section>
</div>
