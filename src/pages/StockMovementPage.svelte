<script lang="ts">
  import { tick } from 'svelte';
  import PaginationControls from '../components/PaginationControls.svelte';
  import {
    exportStockMovementsCsv,
    findProductByCode,
    listRecentStockMovements,
    normalizeCommandError,
    recordStockMovement,
    type MovementType,
    type ProductWithStock,
    type StockMovementItem,
    type UserRole,
  } from '../lib/tauri';

  interface Props {
    userRole: UserRole;
  }

  let { userRole }: Props = $props();

  const isOwner = $derived(userRole === 'owner');
  const PAGE_LIMIT = 20;

  let barcodeInputEl = $state<HTMLInputElement | null>(null);
  let quantityInputEl = $state<HTMLInputElement | null>(null);

  let codeQuery = $state('');
  let selectedProduct = $state<ProductWithStock | null>(null);
  let movementType = $state<MovementType>('OUT');
  let quantityRaw = $state('1');
  let referenceNote = $state('');

  let recentMovements = $state<StockMovementItem[]>([]);
  let offset = $state(0);
  let loadingHistory = $state(false);
  let exportingCsv = $state(false);
  let submitting = $state(false);
  let scanning = $state(false);

  let feedback = $state<{ kind: 'success' | 'error'; text: string } | null>(null);

  const MOVEMENT_TYPES: Array<{ value: MovementType; label: string; shortcut: string }> = [
    { value: 'IN', label: 'Masuk (IN)', shortcut: 'Alt+I' },
    { value: 'OUT', label: 'Keluar (OUT)', shortcut: 'Alt+O' },
    { value: 'ADJUST', label: 'Opname (ADJUST)', shortcut: 'Alt+A' },
    { value: 'RETURN', label: 'Retur (RETURN)', shortcut: 'Alt+R' },
  ];

  const availableMovementTypes = $derived(
    isOwner ? MOVEMENT_TYPES : MOVEMENT_TYPES.filter((option) => option.value !== 'ADJUST'),
  );

  $effect(() => {
    if (!isOwner && movementType === 'ADJUST') {
      movementType = 'OUT';
    }
  });

  async function focusBarcodeField() {
    await tick();
    barcodeInputEl?.focus();
    barcodeInputEl?.select();
  }

  async function loadHistory() {
    loadingHistory = true;
    try {
      recentMovements = await listRecentStockMovements(PAGE_LIMIT, offset);
    } catch (err) {
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    } finally {
      loadingHistory = false;
    }
  }

  async function handleExportMovementsCsv() {
    exportingCsv = true;
    feedback = null;
    try {
      const path = await exportStockMovementsCsv();
      feedback = { kind: 'success', text: `Riwayat mutasi CSV tersimpan di: ${path}` };
    } catch (err) {
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    } finally {
      exportingCsv = false;
    }
  }

  $effect(() => {
    void focusBarcodeField();
  });

  $effect(() => {
    void offset;
    void loadHistory();
  });

  async function handleLookupCode() {
    const trimmed = codeQuery.trim();
    if (!trimmed) {
      feedback = { kind: 'error', text: 'Scan atau ketik Barcode / SKU terlebih dahulu.' };
      return;
    }

    scanning = true;
    feedback = null;
    try {
      const product = await findProductByCode(trimmed);
      selectedProduct = product;
      quantityRaw = '1';
      await tick();
      quantityInputEl?.focus();
      quantityInputEl?.select();
    } catch (err) {
      selectedProduct = null;
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
      await focusBarcodeField();
    } finally {
      scanning = false;
    }
  }

  async function handleBarcodeKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter') {
      event.preventDefault();
      await handleLookupCode();
    }
  }

  async function handleSubmitMovement(event: SubmitEvent) {
    event.preventDefault();
    if (!selectedProduct) {
      await handleLookupCode();
      return;
    }

    const parsed = Number.parseInt(quantityRaw.trim(), 10);
    if (!Number.isInteger(parsed) || parsed === 0) {
      feedback = { kind: 'error', text: 'Jumlah mutasi harus bilangan bulat selain 0.' };
      return;
    }
    if (movementType !== 'ADJUST' && parsed < 0) {
      feedback = { kind: 'error', text: 'Gunakan angka positif; arah OUT otomatis dikurangi.' };
      return;
    }

    const quantityChange = movementType === 'OUT' ? -Math.abs(parsed) : parsed;

    submitting = true;
    feedback = null;
    try {
      const saved = await recordStockMovement({
        product_id: selectedProduct.id,
        movement_type: movementType,
        quantity_change: quantityChange,
        reference_note: referenceNote.trim(),
      });

      const updatedStock = selectedProduct.current_stock + saved.quantity_change;
      feedback = {
        kind: 'success',
        text: `Tercatat ${saved.movement_type} (${saved.quantity_change > 0 ? `+${saved.quantity_change}` : saved.quantity_change}) untuk ${selectedProduct.sku}. Stok baru: ${updatedStock} ${selectedProduct.unit}.`,
      };

      selectedProduct = null;
      codeQuery = '';
      quantityRaw = '1';
      referenceNote = '';
      offset = 0;
      await loadHistory();
      await focusBarcodeField();
    } catch (err) {
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    } finally {
      submitting = false;
    }
  }

  function handleWindowKeydown(event: KeyboardEvent) {
    if (!event.altKey) {
      return;
    }
    const key = event.key.toLowerCase();
    if (key === 'i') {
      event.preventDefault();
      movementType = 'IN';
    } else if (key === 'o') {
      event.preventDefault();
      movementType = 'OUT';
    } else if (key === 'a' && isOwner) {
      event.preventDefault();
      movementType = 'ADJUST';
    } else if (key === 'r') {
      event.preventDefault();
      movementType = 'RETURN';
    }
  }
</script>

<svelte:window onkeydown={handleWindowKeydown} />

<section aria-labelledby="ledger-heading" class="grid gap-4 lg:grid-cols-12">
  <div class="rounded-md border border-slate-300 bg-white p-4 lg:col-span-5">
    <h2 id="ledger-heading" class="text-lg font-semibold text-slate-900">
      Input Mutasi Stok (Keyboard & Barcode)
    </h2>
    <p class="mt-1 text-sm text-slate-600">
      Scan barcode atau ketik SKU lalu tekan Enter untuk memilih produk.
    </p>

    <div class="mt-4 space-y-4">
      <div>
        <label for="scanner-code" class="block text-sm font-medium text-slate-800">
          Barcode / SKU
        </label>
        <div class="mt-1 flex gap-2">
          <input
            id="scanner-code"
            bind:this={barcodeInputEl}
            bind:value={codeQuery}
            onkeydown={handleBarcodeKeydown}
            type="text"
            autocomplete="off"
            placeholder="Scan barcode atau ketik SKU..."
            class="w-full rounded border border-slate-300 bg-white px-3 py-2 font-mono text-sm text-slate-900"
          />
          <button
            type="button"
            onclick={handleLookupCode}
            disabled={scanning}
            class="shrink-0 rounded border border-slate-300 bg-slate-100 px-3 py-2 text-sm font-medium text-slate-800 hover:bg-slate-200 disabled:opacity-50"
          >
            {scanning ? 'Cari...' : 'Cari'}
          </button>
        </div>
      </div>

      {#if selectedProduct}
        <div class="rounded border border-teal-300 bg-teal-50 p-3 text-sm">
          <div class="flex items-start justify-between gap-2">
            <div>
              <p class="font-semibold text-slate-900">{selectedProduct.name}</p>
              <p class="font-mono text-xs text-slate-700">
                SKU: {selectedProduct.sku}
                {#if selectedProduct.barcode}
                  | Barcode: {selectedProduct.barcode}
                {/if}
              </p>
            </div>
            <span class="rounded bg-white px-2 py-1 text-xs font-semibold text-slate-900 ring-1 ring-slate-300">
              Stok: {selectedProduct.current_stock} {selectedProduct.unit}
            </span>
          </div>
        </div>
      {/if}

      <form onsubmit={handleSubmitMovement} class="space-y-4">
        <fieldset>
          <legend class="text-sm font-medium text-slate-800">Tipe Mutasi</legend>
          <div
            role="radiogroup"
            aria-label="Tipe mutasi stok"
            class="mt-1.5 grid gap-2 {isOwner ? 'grid-cols-2' : 'grid-cols-1 sm:grid-cols-3'}"
          >
            {#each availableMovementTypes as option (option.value)}
              <button
                type="button"
                role="radio"
                aria-checked={movementType === option.value}
                onclick={() => {
                  movementType = option.value;
                }}
                class="flex items-center justify-between rounded border px-3 py-2 text-left text-xs font-semibold {movementType === option.value
                  ? 'border-[#0f766e] bg-[#0f766e] text-white'
                  : 'border-slate-300 bg-white text-slate-800 hover:bg-slate-100'}"
              >
                <span>{option.label}</span>
                <span class="font-mono opacity-80">{option.shortcut}</span>
              </button>
            {/each}
          </div>
        </fieldset>

        <div>
          <label for="movement-qty" class="block text-sm font-medium text-slate-800">
            Jumlah ({movementType === 'ADJUST' ? 'isi + atau - untuk selisih opname' : 'bilangan bulat positif'})
          </label>
          <input
            id="movement-qty"
            bind:this={quantityInputEl}
            bind:value={quantityRaw}
            type="number"
            step="1"
            required
            class="mt-1 w-full rounded border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900"
          />
        </div>

        <div>
          <label for="movement-note" class="block text-sm font-medium text-slate-800">
            Catatan Referensi (No. PO / Nota / Opname)
          </label>
          <input
            id="movement-note"
            bind:value={referenceNote}
            type="text"
            placeholder="Opsional, misal PO-2026-01 atau Kasir Shift 1"
            class="mt-1 w-full rounded border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900"
          />
        </div>

        <button
          type="submit"
          disabled={submitting || !selectedProduct}
          class="w-full rounded bg-[#0f766e] px-4 py-2.5 text-sm font-semibold text-white hover:bg-[#115e59] disabled:opacity-50"
        >
          {submitting ? 'Menyimpan...' : 'Catat Mutasi ke Ledger'}
        </button>
      </form>

      {#if feedback}
        <div
          role={feedback.kind === 'error' ? 'alert' : 'status'}
          class="rounded border px-3 py-2 text-sm font-medium {feedback.kind === 'error'
            ? 'border-red-300 bg-red-50 text-red-800'
            : 'border-emerald-300 bg-emerald-50 text-emerald-900'}"
        >
          {feedback.text}
        </div>
      {/if}
    </div>
  </div>

  <div class="rounded-md border border-slate-300 bg-white p-4 lg:col-span-7">
    <div class="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200 pb-3">
      <h3 class="text-base font-semibold text-slate-900">Riwayat Mutasi Terbaru</h3>
      <div class="flex items-center gap-2">
        {#if isOwner}
          <button
            type="button"
            onclick={handleExportMovementsCsv}
            disabled={exportingCsv}
            class="rounded border border-slate-300 bg-white px-3 py-1.5 text-xs font-medium text-slate-800 hover:bg-slate-100 disabled:opacity-50"
          >
            {exportingCsv ? 'Mengekspor...' : 'Ekspor Mutasi (CSV)'}
          </button>
        {/if}
        <button
          type="button"
          onclick={loadHistory}
          disabled={loadingHistory}
          class="rounded border border-slate-300 bg-white px-3 py-1.5 text-xs font-medium text-slate-800 hover:bg-slate-100 disabled:opacity-50"
        >
          Muat Ulang
        </button>
      </div>
    </div>

    {#if loadingHistory}
      <p class="py-8 text-center text-sm text-slate-600">Memuat riwayat mutasi...</p>
    {:else if recentMovements.length === 0}
      <p class="py-8 text-center text-sm text-slate-600">
        Belum ada catatan mutasi stok. Scan SKU di panel kiri untuk mencatat transaksi pertama.
      </p>
    {:else}
      <div class="mt-3 overflow-x-auto">
        <table class="w-full border-collapse text-left text-sm">
          <thead>
            <tr class="border-b border-slate-300 text-xs font-semibold uppercase text-slate-700">
              <th class="py-2 pr-3">Waktu</th>
              <th class="py-2 pr-3">SKU</th>
              <th class="py-2 pr-3">Produk</th>
              <th class="py-2 pr-3">Tipe</th>
              <th class="py-2 pr-3 text-right">Perubahan</th>
              <th class="py-2 pr-3">Petugas</th>
              <th class="py-2">Catatan</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-slate-200">
            {#each recentMovements as row (row.id)}
              <tr class="hover:bg-slate-50">
                <td class="py-2 pr-3 text-xs text-slate-600">{row.timestamp}</td>
                <td class="py-2 pr-3 font-mono text-xs text-slate-800">{row.sku}</td>
                <td class="py-2 pr-3 font-medium text-slate-900">{row.product_name}</td>
                <td class="py-2 pr-3 text-xs font-semibold text-slate-800">{row.movement_type}</td>
                <td
                  class="py-2 pr-3 text-right font-semibold tabular-nums {row.quantity_change >= 0
                    ? 'text-[#065f46]'
                    : 'text-[#b91c1c]'}"
                >
                  {row.quantity_change > 0 ? `+${row.quantity_change}` : row.quantity_change}
                </td>
                <td class="py-2 pr-3 text-xs font-medium text-slate-800">
                  {row.actor_name?.trim() || 'Sistem'}
                </td>
                <td class="py-2 text-xs text-slate-700">{row.reference_note || '-'}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <PaginationControls
        {offset}
        limit={PAGE_LIMIT}
        itemCount={recentMovements.length}
        loading={loadingHistory}
        onPrev={() => {
          offset = Math.max(0, offset - PAGE_LIMIT);
        }}
        onNext={() => {
          offset += PAGE_LIMIT;
        }}
      />
    {/if}
  </div>
</section>
