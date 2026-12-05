<script lang="ts">
  import DashboardCharts from '../components/DashboardCharts.svelte';
  import PaginationControls from '../components/PaginationControls.svelte';
  import {
    exportInventoryValuationCsv,
    exportPurchaseOrderPdf,
    exportValuationPdf,
    getDashboardCharts,
    listDeadStock,
    listRestockRecommendations,
    normalizeCommandError,
    recalculateAllForecasts,
    type DashboardCharts as DashboardChartsData,
    type DeadStockItem,
    type RestockRecommendation,
  } from '../lib/tauri';

  const PAGE_LIMIT = 20;

  let activeSection = $state<'restock' | 'dead'>('restock');
  let windowDays = $state(60);
  let deadStockThresholdDays = $state(60);

  let restockItems = $state<RestockRecommendation[]>([]);
  let restockOffset = $state(0);
  let deadItems = $state<DeadStockItem[]>([]);
  let deadOffset = $state(0);

  let trendDays = $state<14 | 30>(14);
  let charts = $state<DashboardChartsData | null>(null);
  let chartsLoading = $state(false);
  let chartsError = $state<string | null>(null);

  let loading = $state(false);
  let recalculating = $state(false);
  let exportingKind = $state<'po-pdf' | 'val-pdf' | 'val-csv' | null>(null);
  let errorMessage = $state<string | null>(null);
  let statusNotice = $state<string | null>(null);

  const health = $derived(charts?.health_summary ?? null);

  const totalOutPeriod = $derived(
    (charts?.daily_out_trend ?? []).reduce((acc, item) => acc + item.total_out, 0),
  );
  const avgOutPerDay = $derived(totalOutPeriod / trendDays);

  const healthSegments = $derived.by(() => {
    if (!health || health.total_active_skus <= 0) {
      return {
        total: 0,
        healthyCount: 0,
        criticalCount: 0,
        deadCount: 0,
        healthyPct: 0,
        criticalPct: 0,
        deadPct: 0,
      };
    }
    const total = health.total_active_skus;
    return {
      total,
      healthyCount: health.healthy_count,
      criticalCount: health.critical_restock_count,
      deadCount: health.dead_stock_count,
      healthyPct: (health.healthy_count / total) * 100,
      criticalPct: (health.critical_restock_count / total) * 100,
      deadPct: (health.dead_stock_count / total) * 100,
    };
  });

  async function loadRestock() {
    loading = true;
    errorMessage = null;
    try {
      restockItems = await listRestockRecommendations(PAGE_LIMIT, restockOffset);
    } catch (err) {
      errorMessage = normalizeCommandError(err).message;
    } finally {
      loading = false;
    }
  }

  async function loadDeadStock() {
    loading = true;
    errorMessage = null;
    try {
      deadItems = await listDeadStock(deadStockThresholdDays, PAGE_LIMIT, deadOffset);
    } catch (err) {
      errorMessage = normalizeCommandError(err).message;
    } finally {
      loading = false;
    }
  }

  async function loadCharts() {
    chartsLoading = true;
    chartsError = null;
    try {
      charts = await getDashboardCharts(trendDays);
    } catch (err) {
      chartsError = normalizeCommandError(err).message;
    } finally {
      chartsLoading = false;
    }
  }

  async function handleRecalculateAll() {
    recalculating = true;
    errorMessage = null;
    statusNotice = null;
    try {
      const updatedCount = await recalculateAllForecasts(windowDays);
      statusNotice = `Prediksi diperbarui untuk ${updatedCount} produk (histori ${windowDays} hari).`;
      restockOffset = 0;
      deadOffset = 0;
      await Promise.all([loadRestock(), loadDeadStock(), loadCharts()]);
    } catch (err) {
      errorMessage = normalizeCommandError(err).message;
    } finally {
      recalculating = false;
    }
  }

  async function handleExport(kind: 'po-pdf' | 'val-pdf' | 'val-csv') {
    exportingKind = kind;
    errorMessage = null;
    statusNotice = null;
    try {
      if (kind === 'po-pdf') {
        const path = await exportPurchaseOrderPdf();
        statusNotice = `PO PDF tersimpan di: ${path}`;
      } else if (kind === 'val-pdf') {
        const path = await exportValuationPdf();
        statusNotice = `Laporan valuasi PDF tersimpan di: ${path}`;
      } else {
        const path = await exportInventoryValuationCsv();
        statusNotice = `CSV valuasi aset tersimpan di: ${path}`;
      }
    } catch (err) {
      errorMessage = normalizeCommandError(err).message;
    } finally {
      exportingKind = null;
    }
  }

  $effect(() => {
    void trendDays;
    void loadCharts();
  });

  $effect(() => {
    void restockOffset;
    void loadRestock();
  });

  $effect(() => {
    void deadOffset;
    void deadStockThresholdDays;
    void loadDeadStock();
  });

  function formatDecimal(val: number): string {
    return val.toFixed(1);
  }
</script>

<section aria-labelledby="dashboard-heading" class="space-y-4">
  <!-- Toolbar: Filter & Hitung Ulang (kiri) | Ekspor PDF/CSV (kanan) -->
  <div class="flex flex-wrap items-center justify-between gap-4 rounded-md border border-slate-300 bg-white p-4">
    <div class="flex flex-wrap items-end gap-3">
      <div class="mr-2">
        <h2 id="dashboard-heading" class="text-lg font-semibold text-slate-900">
          Ringkasan Restock dan Kesehatan Gudang
        </h2>
        <p class="mt-0.5 text-xs text-slate-600">
          Pantau SKU kritis di bawah ROP, dead stock, valuasi kategori, dan tren barang keluar.
        </p>
      </div>

      <div>
        <label for="forecast-window" class="block text-xs font-medium text-slate-700">
          Histori Penjualan
        </label>
        <select
          id="forecast-window"
          bind:value={windowDays}
          class="mt-1 rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-900"
        >
          <option value={30}>30 hari terakhir</option>
          <option value={60}>60 hari terakhir</option>
          <option value={90}>90 hari terakhir</option>
        </select>
      </div>

      <button
        type="button"
        onclick={handleRecalculateAll}
        disabled={recalculating || exportingKind !== null}
        class="rounded bg-[#0f766e] px-4 py-2 text-sm font-semibold text-white hover:bg-[#115e59] disabled:opacity-60"
      >
        {recalculating ? 'Menghitung...' : 'Hitung Ulang Prediksi'}
      </button>
    </div>

    <div
      role="group"
      aria-label="Ekspor laporan dan Purchase Order"
      class="flex flex-wrap items-center gap-2 border-t border-slate-200 pt-3 xl:border-t-0 xl:border-l xl:pt-0 xl:pl-4"
    >
      <button
        type="button"
        onclick={() => handleExport('po-pdf')}
        disabled={exportingKind !== null}
        class="rounded border border-slate-300 bg-white px-3 py-2 text-xs font-semibold text-slate-800 hover:bg-slate-100 disabled:opacity-50"
      >
        {exportingKind === 'po-pdf' ? 'Membuat PO...' : 'Cetak PO (PDF)'}
      </button>

      <button
        type="button"
        onclick={() => handleExport('val-pdf')}
        disabled={exportingKind !== null}
        class="rounded border border-slate-300 bg-white px-3 py-2 text-xs font-semibold text-slate-800 hover:bg-slate-100 disabled:opacity-50"
      >
        {exportingKind === 'val-pdf' ? 'Membuat PDF...' : 'Ekspor Valuasi (PDF)'}
      </button>

      <button
        type="button"
        onclick={() => handleExport('val-csv')}
        disabled={exportingKind !== null}
        class="rounded border border-slate-300 bg-white px-3 py-2 text-xs font-semibold text-slate-800 hover:bg-slate-100 disabled:opacity-50"
      >
        {exportingKind === 'val-csv' ? 'Mengekspor...' : 'Ekspor Valuasi (CSV)'}
      </button>
    </div>
  </div>

  {#if statusNotice}
    <div role="status" class="rounded border border-emerald-300 bg-emerald-50 px-4 py-2.5 text-sm font-medium text-emerald-900">
      {statusNotice}
    </div>
  {/if}

  {#if errorMessage}
    <div role="alert" class="rounded border border-red-300 bg-red-50 px-4 py-2.5 text-sm font-medium text-red-800">
      Gagal memuat data dashboard: {errorMessage}
    </div>
  {/if}

  <!-- Baris Atas: 4 Kartu KPI + 100% Segmented Stacked Bar Kesehatan Gudang -->
  <div class="space-y-3">
    <div class="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-4" aria-label="Ringkasan indikator gudang">
      <div
        class="rounded-md border border-slate-300 border-t-4 bg-white p-4 {(health?.critical_restock_count ?? 0) > 0
          ? 'border-t-red-700'
          : 'border-t-slate-400'}"
      >
        <div class="flex items-center justify-between gap-2">
          <span class="text-xs font-semibold text-slate-600">Wajib Pesan</span>
          <svg aria-hidden="true" viewBox="0 0 16 16" class="h-4 w-4 text-slate-600" fill="none" stroke="currentColor" stroke-width="1.6">
            <path d="M8 2.5 14 13H2L8 2.5Z" />
            <path d="M8 6.5v3" />
            <circle cx="8" cy="11.2" r="0.6" fill="currentColor" stroke="none" />
          </svg>
        </div>
        <p class="mt-2 text-2xl font-bold tracking-tight tabular-nums {(health?.critical_restock_count ?? 0) > 0 ? 'text-red-700' : 'text-slate-900'}">
          {health ? `${health.critical_restock_count.toLocaleString('id-ID')} SKU` : '-'}
        </p>
        <p class="mt-1 text-xs text-slate-600">
          {(health?.critical_restock_count ?? 0) > 0
            ? 'Stok aktual di bawah atau sama dengan ROP'
            : 'Tidak ada SKU kritis di bawah ROP'}
        </p>
      </div>

      <div
        class="rounded-md border border-slate-300 border-t-4 bg-white p-4 {(health?.dead_stock_count ?? 0) > 0
          ? 'border-t-amber-600'
          : 'border-t-slate-400'}"
      >
        <div class="flex items-center justify-between gap-2">
          <span class="text-xs font-semibold text-slate-600">Dead Stock</span>
          <svg aria-hidden="true" viewBox="0 0 16 16" class="h-4 w-4 text-slate-600" fill="none" stroke="currentColor" stroke-width="1.6">
            <circle cx="8" cy="8" r="5.5" />
            <path d="M8 4.8v3.5l2.2 1.4" />
          </svg>
        </div>
        <p class="mt-2 text-2xl font-bold tracking-tight tabular-nums {(health?.dead_stock_count ?? 0) > 0 ? 'text-amber-800' : 'text-slate-900'}">
          {health ? `${health.dead_stock_count.toLocaleString('id-ID')} SKU` : '-'}
        </p>
        <p class="mt-1 text-xs text-slate-600">
          Stok mengendap tanpa transaksi keluar &gt; 60 hari
        </p>
      </div>

      <div class="rounded-md border border-slate-300 border-t-4 border-t-slate-800 bg-white p-4">
        <div class="flex items-center justify-between gap-2">
          <span class="text-xs font-semibold text-slate-600">Total Valuasi Aset</span>
          <svg aria-hidden="true" viewBox="0 0 16 16" class="h-4 w-4 text-slate-700" fill="none" stroke="currentColor" stroke-width="1.6">
            <rect x="2.5" y="4" width="11" height="8" rx="1.2" />
            <circle cx="8" cy="8" r="1.8" />
          </svg>
        </div>
        <p
          class="mt-2 truncate text-2xl font-bold tracking-tight text-slate-900 tabular-nums"
          title={health ? `Rp ${health.total_valuation_idr.toLocaleString('id-ID')}` : undefined}
        >
          {health ? `Rp ${health.total_valuation_idr.toLocaleString('id-ID')}` : '-'}
        </p>
        <p class="mt-1 text-xs text-slate-600 tabular-nums">
          {health
            ? `${health.total_units.toLocaleString('id-ID')} unit dari ${health.total_active_skus.toLocaleString('id-ID')} SKU`
            : 'Memuat total aset gudang...'}
        </p>
      </div>

      <div class="rounded-md border border-slate-300 border-t-4 border-t-[#0f766e] bg-white p-4">
        <div class="flex items-center justify-between gap-2">
          <span class="text-xs font-semibold text-slate-600">Total Keluar ({trendDays} Hari)</span>
          <svg aria-hidden="true" viewBox="0 0 16 16" class="h-4 w-4 text-[#0f766e]" fill="none" stroke="currentColor" stroke-width="1.6">
            <path d="M2.5 13.5h11" />
            <path d="M4.5 11V8" />
            <path d="M8 11V5.5" />
            <path d="M11.5 11V3.5" />
          </svg>
        </div>
        <p class="mt-2 text-2xl font-bold tracking-tight text-slate-900 tabular-nums">
          {charts ? `${totalOutPeriod.toLocaleString('id-ID')} unit` : '-'}
        </p>
        <p class="mt-1 text-xs text-slate-600 tabular-nums">
          {charts ? `Rata-rata ${avgOutPerDay.toFixed(1)} unit/hari` : 'Memuat tren keluar...'}
        </p>
      </div>
    </div>

    <!-- 100% Segmented Stacked Bar: Proporsi Kesehatan Gudang -->
    <div class="rounded-md border border-slate-300 bg-white px-4 py-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="text-xs font-semibold text-slate-800">
          Komposisi Kesehatan Gudang ({healthSegments.total.toLocaleString('id-ID')} SKU Aktif)
        </span>
        <div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs tabular-nums text-slate-700">
          <span class="inline-flex items-center gap-1.5">
            <span aria-hidden="true" class="h-2.5 w-2.5 rounded-xs bg-[#0f766e]"></span>
            Sehat: <strong class="text-slate-900">{healthSegments.healthyCount}</strong> ({healthSegments.healthyPct.toFixed(1)}%)
          </span>
          <span class="inline-flex items-center gap-1.5">
            <span aria-hidden="true" class="h-2.5 w-2.5 rounded-xs bg-[#b91c1c]"></span>
            Wajib Pesan: <strong class="text-red-700">{healthSegments.criticalCount}</strong> ({healthSegments.criticalPct.toFixed(1)}%)
          </span>
          <span class="inline-flex items-center gap-1.5">
            <span aria-hidden="true" class="h-2.5 w-2.5 rounded-xs bg-[#d97706]"></span>
            Dead Stock: <strong class="text-amber-800">{healthSegments.deadCount}</strong> ({healthSegments.deadPct.toFixed(1)}%)
          </span>
        </div>
      </div>

      {#if healthSegments.total > 0}
        <div
          class="mt-2 flex h-3 w-full overflow-hidden rounded-xs bg-slate-200"
          role="img"
          aria-label={`Komposisi SKU: ${healthSegments.healthyCount} sehat, ${healthSegments.criticalCount} wajib pesan, ${healthSegments.deadCount} dead stock`}
        >
          {#if healthSegments.healthyCount > 0}
            <div
              class="h-full bg-[#0f766e]"
              style={`width: ${healthSegments.healthyPct.toFixed(2)}%`}
              title={`Sehat: ${healthSegments.healthyCount} SKU (${healthSegments.healthyPct.toFixed(1)}%)`}
            ></div>
          {/if}
          {#if healthSegments.criticalCount > 0}
            <div
              class="h-full bg-[#b91c1c]"
              style={`width: ${healthSegments.criticalPct.toFixed(2)}%`}
              title={`Wajib Pesan: ${healthSegments.criticalCount} SKU (${healthSegments.criticalPct.toFixed(1)}%)`}
            ></div>
          {/if}
          {#if healthSegments.deadCount > 0}
            <div
              class="h-full bg-[#d97706]"
              style={`width: ${healthSegments.deadPct.toFixed(2)}%`}
              title={`Dead Stock: ${healthSegments.deadCount} SKU (${healthSegments.deadPct.toFixed(1)}%)`}
            ></div>
          {/if}
        </div>
      {:else}
        <p class="mt-2 text-xs text-slate-600">
          Belum ada SKU terdaftar di gudang. Tambahkan produk atau muat data demo di tab Master Produk.
        </p>
      {/if}
    </div>
  </div>

  <DashboardCharts
    {charts}
    {trendDays}
    loading={chartsLoading}
    error={chartsError}
    onChangeTrendDays={(days) => {
      trendDays = days;
    }}
    onRetry={() => {
      void loadCharts();
    }}
  />

  <div class="rounded-md border border-slate-300 bg-white p-4">
    <div class="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 pb-3">
      <div role="tablist" aria-label="Kategori analisis stok" class="flex gap-2">
        <button
          type="button"
          role="tab"
          aria-selected={activeSection === 'restock'}
          onclick={() => {
            activeSection = 'restock';
          }}
          class="rounded px-3 py-1.5 text-sm font-semibold {activeSection === 'restock'
            ? 'bg-[#0f766e] text-white'
            : 'border border-slate-300 bg-white text-slate-700 hover:bg-slate-100'}"
        >
          Wajib Pesan Hari Ini ({health ? health.critical_restock_count : restockItems.length})
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeSection === 'dead'}
          onclick={() => {
            activeSection = 'dead';
          }}
          class="rounded px-3 py-1.5 text-sm font-semibold {activeSection === 'dead'
            ? 'bg-[#0f766e] text-white'
            : 'border border-slate-300 bg-white text-slate-700 hover:bg-slate-100'}"
        >
          Dead Stock ({deadItems.length})
        </button>
      </div>

      {#if activeSection === 'dead'}
        <div class="flex items-center gap-2">
          <label for="dead-threshold" class="text-xs font-medium text-slate-700">
            Tanpa transaksi keluar lebih dari:
          </label>
          <select
            id="dead-threshold"
            bind:value={deadStockThresholdDays}
            onchange={() => {
              deadOffset = 0;
            }}
            class="rounded border border-slate-300 bg-white px-2.5 py-1 text-sm text-slate-900"
          >
            <option value={30}>30 hari</option>
            <option value={60}>60 hari</option>
            <option value={90}>90 hari</option>
          </select>
        </div>
      {/if}
    </div>

    {#if loading}
      <p class="py-8 text-center text-sm text-slate-600">Memuat data analisis stok...</p>
    {:else if activeSection === 'restock'}
      {#if restockItems.length === 0}
        <p class="py-8 text-center text-sm text-slate-600">
          Belum ada produk di bawah batas ROP. Tambahkan produk/mutasi stok lalu klik "Hitung Ulang Prediksi".
        </p>
      {:else}
        <div class="mt-3 overflow-x-auto">
          <table class="w-full border-collapse text-left text-sm">
            <thead>
              <tr class="border-b border-slate-300 bg-slate-50 text-xs font-semibold uppercase text-slate-700">
                <th class="py-2 pr-3 pl-2">SKU</th>
                <th class="py-2 pr-3">Nama Produk</th>
                <th class="py-2 pr-3 text-right">Stok</th>
                <th class="py-2 pr-3 text-right">ROP</th>
                <th class="py-2 pr-3 text-right">Safety Stock</th>
                <th class="py-2 pr-3 text-right">Rata-rata/Hari</th>
                <th class="py-2 pr-2 text-right">Saran Pesan (Q)</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-slate-200 tabular-nums">
              {#each restockItems as item (item.product_id)}
                <tr class="hover:bg-slate-50">
                  <td class="py-2.5 pr-3 pl-2 font-mono text-xs text-slate-800">{item.sku}</td>
                  <td class="py-2.5 pr-3 font-medium text-slate-900">{item.name}</td>
                  <td class="py-2.5 pr-3 text-right">
                    <span class="inline-block rounded bg-[#fee2e2] px-2 py-0.5 font-mono text-xs font-semibold text-[#991b1b]">
                      {item.current_stock}
                    </span>
                  </td>
                  <td class="py-2.5 pr-3 text-right text-slate-700">{formatDecimal(item.reorder_point)}</td>
                  <td class="py-2.5 pr-3 text-right text-slate-700">{formatDecimal(item.safety_stock)}</td>
                  <td class="py-2.5 pr-3 text-right text-slate-700">{formatDecimal(item.predicted_daily_demand)}</td>
                  <td class="py-2.5 pr-2 text-right">
                    <span class="inline-block rounded bg-[#ccfbf1] px-2 py-0.5 font-mono text-xs font-semibold text-[#115e59]">
                      {Math.ceil(item.suggested_order_qty)}
                    </span>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        <PaginationControls
          offset={restockOffset}
          limit={PAGE_LIMIT}
          itemCount={restockItems.length}
          {loading}
          onPrev={() => {
            restockOffset = Math.max(0, restockOffset - PAGE_LIMIT);
          }}
          onNext={() => {
            restockOffset += PAGE_LIMIT;
          }}
        />
      {/if}
    {:else if deadItems.length === 0}
      <p class="py-8 text-center text-sm text-slate-600">
        Tidak ada dead stock dengan sisa stok positif melebihi {deadStockThresholdDays} hari.
      </p>
    {:else}
      <div class="mt-3 overflow-x-auto">
        <table class="w-full border-collapse text-left text-sm">
          <thead>
            <tr class="border-b border-slate-300 bg-slate-50 text-xs font-semibold uppercase text-slate-700">
              <th class="py-2 pr-3 pl-2">SKU</th>
              <th class="py-2 pr-3">Nama Produk</th>
              <th class="py-2 pr-3 text-right">Sisa Stok</th>
              <th class="py-2 pr-3">Keluar Terakhir</th>
              <th class="py-2 pr-2 text-right">Hari Mengendap</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-slate-200 tabular-nums">
            {#each deadItems as item (item.product_id)}
              <tr class="hover:bg-slate-50">
                <td class="py-2.5 pr-3 pl-2 font-mono text-xs text-slate-800">{item.sku}</td>
                <td class="py-2.5 pr-3 font-medium text-slate-900">{item.name}</td>
                <td class="py-2.5 pr-3 text-right font-semibold text-slate-900">{item.current_stock}</td>
                <td class="py-2.5 pr-3 text-slate-700">
                  {item.last_out_at ?? 'Belum pernah keluar'}
                </td>
                <td class="py-2.5 pr-2 text-right">
                  <span class="inline-block rounded bg-[#fef3c7] px-2 py-0.5 font-mono text-xs font-semibold text-[#92400e]">
                    {item.days_inactive} hari
                  </span>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <PaginationControls
        offset={deadOffset}
        limit={PAGE_LIMIT}
        itemCount={deadItems.length}
        {loading}
        onPrev={() => {
          deadOffset = Math.max(0, deadOffset - PAGE_LIMIT);
        }}
        onNext={() => {
          deadOffset += PAGE_LIMIT;
        }}
      />
    {/if}
  </div>
</section>
