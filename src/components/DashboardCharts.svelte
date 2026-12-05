<script lang="ts">
  import type { DashboardCharts } from '../lib/tauri';

  interface Props {
    charts: DashboardCharts | null;
    trendDays: 14 | 30;
    loading: boolean;
    error: string | null;
    onChangeTrendDays: (days: 14 | 30) => void;
    onRetry: () => void;
  }

  interface DonutSlice {
    name: string;
    total_value: number;
    total_units: number;
    pct: number;
    color: string;
    dashLength: number;
    dashOffset: number;
  }

  let {
    charts,
    trendDays,
    loading,
    error,
    onChangeTrendDays,
    onRetry,
  }: Props = $props();

  let activeTrendIndex = $state<number | null>(null);
  let activeSliceIndex = $state<number | null>(null);

  const criticalItems = $derived(charts?.critical_stock ?? []);
  const categoryItems = $derived(charts?.category_valuations ?? []);
  const trendItems = $derived(charts?.daily_out_trend ?? []);

  const activeCategories = $derived(categoryItems.filter((item) => item.total_value > 0));
  const zeroCategories = $derived(categoryItems.filter((item) => item.total_value <= 0));

  const totalDonutValue = $derived(
    activeCategories.reduce((acc, item) => acc + item.total_value, 0),
  );
  const totalDonutUnits = $derived(
    activeCategories.reduce((acc, item) => acc + item.total_units, 0),
  );

  const DONUT_COLORS = ['#0f766e', '#0284c7', '#4f46e5', '#d97706', '#64748b'];
  const OTHER_SLICE_COLOR = '#475569';
  const DONUT_RADIUS = 72;
  const DONUT_CIRCUMFERENCE = 2 * Math.PI * DONUT_RADIUS;

  const donutSlices = $derived.by((): DonutSlice[] => {
    if (activeCategories.length === 0 || totalDonutValue <= 0) {
      return [];
    }

    const top5 = activeCategories.slice(0, 5);
    const rest = activeCategories.slice(5);

    const grouped: Array<{ name: string; total_value: number; total_units: number; color: string }> =
      top5.map((item, idx) => ({
        name: item.category,
        total_value: item.total_value,
        total_units: item.total_units,
        color: DONUT_COLORS[idx] ?? OTHER_SLICE_COLOR,
      }));

    if (rest.length > 0) {
      grouped.push({
        name: `Lainnya (${rest.length} kategori)`,
        total_value: rest.reduce((acc, item) => acc + item.total_value, 0),
        total_units: rest.reduce((acc, item) => acc + item.total_units, 0),
        color: OTHER_SLICE_COLOR,
      });
    }

    let accumulatedOffset = 0;
    return grouped.map((entry) => {
      const share = entry.total_value / totalDonutValue;
      const dashLength = share * DONUT_CIRCUMFERENCE;
      const slice: DonutSlice = {
        name: entry.name,
        total_value: entry.total_value,
        total_units: entry.total_units,
        pct: share * 100,
        color: entry.color,
        dashLength,
        dashOffset: -accumulatedOffset,
      };
      accumulatedOffset += dashLength;
      return slice;
    });
  });

  const activeSlice = $derived(
    activeSliceIndex !== null ? (donutSlices[activeSliceIndex] ?? null) : null,
  );

  // Trend metrics & SVG coordinates
  const totalTrendOut = $derived(
    trendItems.reduce((acc, item) => acc + item.total_out, 0),
  );

  const avgTrendOut = $derived(
    trendItems.length > 0 ? totalTrendOut / trendItems.length : 0,
  );

  const peakTrend = $derived.by(() => {
    let maxVal = 0;
    let peakDate = '';
    let peakIdx = -1;
    trendItems.forEach((item, idx) => {
      if (item.total_out > maxVal) {
        maxVal = item.total_out;
        peakDate = item.date;
        peakIdx = idx;
      }
    });
    return { maxVal, peakDate, peakIdx };
  });

  const hasAnyTrendOut = $derived(peakTrend.maxVal > 0);

  const activeTrendPoint = $derived(
    activeTrendIndex !== null ? (trendItems[activeTrendIndex] ?? null) : null,
  );

  const SVG_WIDTH = 920;
  const SVG_HEIGHT = 264;
  const PAD_LEFT = 54;
  const PAD_RIGHT = 24;
  const PAD_TOP = 28;
  const PAD_BOTTOM = 44;
  const PLOT_WIDTH = SVG_WIDTH - PAD_LEFT - PAD_RIGHT;
  const PLOT_HEIGHT = SVG_HEIGHT - PAD_TOP - PAD_BOTTOM;

  const trendScaleMax = $derived(Math.max(1, peakTrend.maxVal));

  const trendPoints = $derived.by(() => {
    const count = trendItems.length;
    if (count === 0) {
      return [];
    }
    const stepX = count > 1 ? PLOT_WIDTH / (count - 1) : 0;
    return trendItems.map((item, idx) => {
      const x = count > 1 ? PAD_LEFT + idx * stepX : PAD_LEFT + PLOT_WIDTH / 2;
      const y = PAD_TOP + PLOT_HEIGHT * (1 - item.total_out / trendScaleMax);
      return {
        ...item,
        idx,
        x,
        y,
        isPeak: item.total_out > 0 && item.total_out === peakTrend.maxVal,
      };
    });
  });

  const polylinePointsAttr = $derived(
    trendPoints.map((pt) => `${pt.x.toFixed(1)},${pt.y.toFixed(1)}`).join(' '),
  );

  const areaPathAttr = $derived.by(() => {
    if (trendPoints.length === 0) {
      return '';
    }
    const baseY = PAD_TOP + PLOT_HEIGHT;
    const first = trendPoints[0];
    const last = trendPoints[trendPoints.length - 1];
    const lineSegs = trendPoints
      .map((pt) => `L ${pt.x.toFixed(1)} ${pt.y.toFixed(1)}`)
      .join(' ');
    return `M ${first.x.toFixed(1)} ${baseY.toFixed(1)} ${lineSegs} L ${last.x.toFixed(1)} ${baseY.toFixed(1)} Z`;
  });

  const visibleValueLabelIndices = $derived.by(() => {
    const shown = new Set<number>();
    if (trendPoints.length === 0) {
      return shown;
    }
    if (peakTrend.peakIdx >= 0) {
      shown.add(peakTrend.peakIdx);
    }
    if (activeTrendIndex !== null) {
      shown.add(activeTrendIndex);
    }
    if (trendPoints.length <= 14) {
      for (const pt of trendPoints) {
        if (pt.total_out <= 0) {
          continue;
        }
        const overlaps = Array.from(shown).some(
          (i) => Math.abs((trendPoints[i]?.x ?? 0) - pt.x) < 34,
        );
        if (!overlaps) {
          shown.add(pt.idx);
        }
      }
    }
    return shown;
  });

  $effect(() => {
    void trendDays;
    void charts;
    activeTrendIndex = null;
    activeSliceIndex = null;
  });

  function formatIdr(amount: number): string {
    return `Rp ${amount.toLocaleString('id-ID')}`;
  }

  function formatCompactIdr(amount: number): string {
    const abs = Math.abs(amount);
    if (abs >= 1_000_000_000) {
      return `Rp ${(amount / 1_000_000_000).toFixed(1).replace('.', ',')} M`;
    }
    if (abs >= 1_000_000) {
      return `Rp ${(amount / 1_000_000).toFixed(1).replace('.', ',')} Jt`;
    }
    if (abs >= 1_000) {
      return `Rp ${(amount / 1_000).toFixed(0)} Rb`;
    }
    return formatIdr(amount);
  }

  function formatShortDate(isoDate: string): string {
    const parts = isoDate.split('-');
    if (parts.length !== 3) {
      return isoDate;
    }
    return `${parts[2]}/${parts[1]}`;
  }

  function shouldShowDateTick(index: number, total: number): boolean {
    if (index === 0 || index === total - 1) {
      return true;
    }
    const step = total <= 14 ? 2 : 5;
    return index % step === 0 && total - 1 - index >= Math.ceil(step / 2);
  }
</script>

<div class="space-y-4">
  {#if error}
    <div role="alert" class="flex flex-wrap items-center justify-between gap-3 rounded-md border border-red-300 bg-red-50 px-4 py-3 text-sm text-red-800">
      <span>Gagal memuat grafik dashboard: {error}</span>
      <button
        type="button"
        onclick={onRetry}
        class="rounded border border-red-300 bg-white px-3 py-1 text-xs font-semibold text-red-800 hover:bg-red-100"
      >
        Coba Lagi
      </button>
    </div>
  {/if}

  <div class="grid gap-4 lg:grid-cols-2">
    <!-- Tengah Kiri: Bullet Chart - Stok Saat Ini vs Safety Stock & ROP (Top 8 Kritis) -->
    <section aria-labelledby="chart-bullet-heading" class="rounded-md border border-slate-300 bg-white p-4">
      <div class="flex flex-wrap items-start justify-between gap-2 border-b border-slate-200 pb-3">
        <div>
          <h3 id="chart-bullet-heading" class="text-base font-semibold text-slate-900">
            Stok Saat Ini vs Safety Stock dan ROP (Top 8 Kritis)
          </h3>
          <p class="text-xs text-slate-600">
            Bullet chart selisih stok aktual terhadap zona rawan Safety Stock dan batas ROP.
          </p>
        </div>
        <div class="flex flex-wrap items-center gap-3 text-xs font-medium text-slate-700">
          <span class="inline-flex items-center gap-1.5">
            <span aria-hidden="true" class="inline-block h-2 w-3 rounded-xs bg-[#b91c1c]"></span>
            Stok
          </span>
          <span class="inline-flex items-center gap-1.5">
            <span aria-hidden="true" class="inline-block h-3 w-3 rounded-xs border border-amber-300 bg-amber-100"></span>
            Zona Safety Stock
          </span>
          <span class="inline-flex items-center gap-1.5">
            <span aria-hidden="true" class="inline-flex flex-col items-center">
              <span class="h-1.5 w-1.5 rounded-full bg-slate-900"></span>
              <span class="h-2.5 w-0.5 bg-slate-900"></span>
            </span>
            Batas ROP
          </span>
        </div>
      </div>

      {#if loading && !charts}
        <p class="py-10 text-center text-sm text-slate-600">Memuat bullet chart stok kritis...</p>
      {:else if criticalItems.length === 0}
        <p class="py-10 text-center text-sm text-slate-600">
          Belum ada SKU di bawah batas ROP. Klik "Hitung Ulang Prediksi" setelah mencatat produk dan mutasi stok.
        </p>
      {:else}
        <ul class="mt-3 space-y-2.5" aria-label="Bullet chart 8 produk paling kritis">
          {#each criticalItems as item (item.sku)}
            {@const scaleMax = Math.max(1, item.reorder_point * 1.25, item.current_stock)}
            {@const safetyPct = Math.min(100, Math.max(0, (item.safety_stock / scaleMax) * 100))}
            {@const stockPct = Math.min(100, Math.max(0, (item.current_stock / scaleMax) * 100))}
            {@const ropPct = Math.min(100, Math.max(0, (item.reorder_point / scaleMax) * 100))}
            <li class="-mx-2 space-y-1.5 rounded px-2 py-1.5 hover:bg-slate-50">
              <div class="flex items-center justify-between gap-2 text-xs">
                <span class="truncate font-medium text-slate-900" title={`${item.sku} - ${item.name}`}>
                  <span class="font-mono text-slate-600">{item.sku}</span> {item.name}
                </span>
                <div class="flex shrink-0 items-center gap-2 tabular-nums">
                  <span class="font-mono text-slate-700">
                    Stok <strong class="text-red-700">{item.current_stock}</strong> | SS {item.safety_stock.toFixed(1)} | ROP {item.reorder_point.toFixed(1)}
                  </span>
                  <span class="rounded bg-[#ccfbf1] px-1.5 py-0.5 font-mono text-[11px] font-semibold text-[#115e59]">
                    Pesan {Math.ceil(item.suggested_order_qty)}
                  </span>
                </div>
              </div>

              <!-- Bullet chart track: reference -> safety stock zone -> actual bar -> ROP marker -->
              <div class="relative h-4 w-full rounded-xs bg-slate-200" aria-hidden="true">
                <div
                  class="bullet-safety-zone absolute top-0 bottom-0 left-0 rounded-l-xs border-r border-amber-400"
                  style={`width: ${safetyPct.toFixed(2)}%`}
                ></div>
                <div
                  class="absolute top-1 left-0 h-2 rounded-xs bg-[#b91c1c]"
                  style={`width: ${stockPct.toFixed(2)}%`}
                ></div>
                <div
                  class="absolute -top-1 -bottom-0.5 flex flex-col items-center"
                  style={`left: calc(${ropPct.toFixed(2)}% - 3px)`}
                  title={`Batas ROP: ${item.reorder_point.toFixed(1)}`}
                >
                  <span class="h-1.5 w-1.5 rounded-full bg-slate-900 ring-1 ring-white"></span>
                  <span class="w-0.5 flex-1 bg-slate-900"></span>
                </div>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <!-- Tengah Kanan: Donut Chart - Valuasi Aset per Kategori -->
    <section aria-labelledby="chart-donut-heading" class="rounded-md border border-slate-300 bg-white p-4">
      <div class="border-b border-slate-200 pb-3">
        <h3 id="chart-donut-heading" class="text-base font-semibold text-slate-900">
          Komposisi Valuasi Aset per Kategori
        </h3>
        <p class="text-xs text-slate-600">
          Proporsi nilai persediaan berbasis HPP untuk Top 5 kategori aktif dan lainnya.
        </p>
      </div>

      {#if loading && !charts}
        <p class="py-10 text-center text-sm text-slate-600">Memuat donut chart valuasi...</p>
      {:else if categoryItems.length === 0}
        <p class="py-10 text-center text-sm text-slate-600">
          Belum ada data produk untuk menghitung valuasi kategori. Tambahkan SKU di Master Produk.
        </p>
      {:else if donutSlices.length === 0}
        <p class="py-10 text-center text-sm text-slate-600">
          Seluruh {zeroCategories.length} kategori saat ini bernilai Rp 0 (stok 0 unit).
        </p>
      {:else}
        <div class="mt-4 flex flex-col items-center gap-5 sm:flex-row sm:items-center">
          <div class="relative h-52 w-52 shrink-0">
            <svg
              viewBox="0 0 220 220"
              class="h-full w-full"
              role="img"
              aria-label="Donut chart proporsi valuasi aset gudang per kategori"
            >
              <circle
                cx="110"
                cy="110"
                r={DONUT_RADIUS}
                fill="none"
                stroke="#e2e8f0"
                stroke-width="26"
              />
              <g transform="rotate(-90 110 110)">
                {#each donutSlices as slice, idx (slice.name)}
                  {@const isSelected = activeSliceIndex === idx}
                  {@const isDimmed = activeSliceIndex !== null && !isSelected}
                  <circle
                    cx="110"
                    cy="110"
                    r={DONUT_RADIUS}
                    fill="none"
                    stroke={slice.color}
                    stroke-width={isSelected ? 32 : 26}
                    stroke-dasharray={`${slice.dashLength.toFixed(2)} ${DONUT_CIRCUMFERENCE.toFixed(2)}`}
                    stroke-dashoffset={slice.dashOffset.toFixed(2)}
                    opacity={isDimmed ? 0.55 : 1}
                    role="button"
                    tabindex="0"
                    aria-label={`${slice.name}: ${slice.pct.toFixed(1)}% (${formatIdr(slice.total_value)})`}
                    class="cursor-pointer focus:outline-none"
                    onmouseenter={() => {
                      activeSliceIndex = idx;
                    }}
                    onmouseleave={() => {
                      if (activeSliceIndex === idx) {
                        activeSliceIndex = null;
                      }
                    }}
                    onfocus={() => {
                      activeSliceIndex = idx;
                    }}
                    onblur={() => {
                      if (activeSliceIndex === idx) {
                        activeSliceIndex = null;
                      }
                    }}
                    onclick={() => {
                      activeSliceIndex = activeSliceIndex === idx ? null : idx;
                    }}
                    onkeydown={(e: KeyboardEvent) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        activeSliceIndex = activeSliceIndex === idx ? null : idx;
                      }
                    }}
                  />
                {/each}
              </g>
            </svg>

            <div class="pointer-events-none absolute inset-0 flex flex-col items-center justify-center px-6 text-center">
              {#if activeSlice}
                <span class="max-w-full truncate text-[11px] font-semibold text-slate-600">
                  {activeSlice.name}
                </span>
                <span class="mt-0.5 text-base font-bold text-slate-900 tabular-nums">
                  {formatCompactIdr(activeSlice.total_value)}
                </span>
                <span class="text-xs font-semibold text-[#0f766e] tabular-nums">
                  {activeSlice.pct.toFixed(1)}% · {activeSlice.total_units.toLocaleString('id-ID')} unit
                </span>
              {:else}
                <span class="text-[11px] font-medium text-slate-600">Total Valuasi</span>
                <span class="mt-0.5 text-base font-bold text-slate-900 tabular-nums">
                  {formatCompactIdr(totalDonutValue)}
                </span>
                <span class="text-xs text-slate-600 tabular-nums">
                  {totalDonutUnits.toLocaleString('id-ID')} unit
                </span>
              {/if}
            </div>
          </div>

          <ul class="w-full space-y-1.5" aria-label="Legenda interaktif valuasi kategori">
            {#each donutSlices as slice, idx (slice.name)}
              {@const isSelected = activeSliceIndex === idx}
              <li>
                <button
                  type="button"
                  onmouseenter={() => {
                    activeSliceIndex = idx;
                  }}
                  onmouseleave={() => {
                    if (activeSliceIndex === idx) {
                      activeSliceIndex = null;
                    }
                  }}
                  onfocus={() => {
                    activeSliceIndex = idx;
                  }}
                  onblur={() => {
                    if (activeSliceIndex === idx) {
                      activeSliceIndex = null;
                    }
                  }}
                  onclick={() => {
                    activeSliceIndex = activeSliceIndex === idx ? null : idx;
                  }}
                  class="flex w-full items-center justify-between gap-2 rounded border px-2.5 py-1.5 text-left text-xs tabular-nums {isSelected
                    ? 'border-slate-400 bg-slate-100'
                    : 'border-transparent hover:bg-slate-50'}"
                >
                  <span class="flex min-w-0 items-center gap-2">
                    <span
                      aria-hidden="true"
                      class="h-2.5 w-2.5 shrink-0 rounded-xs"
                      style={`background-color: ${slice.color}`}
                    ></span>
                    <span class="truncate font-semibold text-slate-900">{slice.name}</span>
                  </span>
                  <span class="shrink-0 font-mono text-slate-700">
                    <strong class="text-slate-900">{slice.pct.toFixed(1)}%</strong> · {formatCompactIdr(slice.total_value)} ({slice.total_units.toLocaleString('id-ID')})
                  </span>
                </button>
              </li>
            {/each}
          </ul>
        </div>

        {#if zeroCategories.length > 0}
          <p class="mt-3 border-t border-slate-200 pt-2.5 text-xs text-slate-600">
            Catatan: {zeroCategories.length} kategori stok kosong (Rp 0) tidak ditampilkan pada donat: {zeroCategories.map((c) => c.category).join(', ')}.
          </p>
        {/if}
      {/if}
    </section>
  </div>

  <!-- Bawah Lebar Penuh: Area / Line Chart - Tren Barang Keluar (OUT) 14/30 Hari -->
  <section aria-labelledby="chart-trend-heading" class="rounded-md border border-slate-300 bg-white p-4">
    <div class="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 pb-3">
      <div>
        <h3 id="chart-trend-heading" class="text-base font-semibold text-slate-900">
          Tren Barang Keluar (OUT) {trendDays} Hari Terakhir
        </h3>
        <p class="text-xs text-slate-600">
          Pergerakan unit keluar harian dibandingkan terhadap garis rata-rata periode.
        </p>
      </div>

      <div role="radiogroup" aria-label="Rentang hari tren keluar" class="flex gap-1.5">
        <button
          type="button"
          role="radio"
          aria-checked={trendDays === 14}
          onclick={() => onChangeTrendDays(14)}
          class="rounded px-3 py-1.5 text-xs font-semibold {trendDays === 14
            ? 'bg-[#0f766e] text-white'
            : 'border border-slate-300 bg-white text-slate-800 hover:bg-slate-100'}"
        >
          14 Hari
        </button>
        <button
          type="button"
          role="radio"
          aria-checked={trendDays === 30}
          onclick={() => onChangeTrendDays(30)}
          class="rounded px-3 py-1.5 text-xs font-semibold {trendDays === 30
            ? 'bg-[#0f766e] text-white'
            : 'border border-slate-300 bg-white text-slate-800 hover:bg-slate-100'}"
        >
          30 Hari
        </button>
      </div>
    </div>

    <!-- Callout & Interactive Detail Strip -->
    <div
      class="mt-3 flex flex-wrap items-center justify-between gap-2 rounded border border-slate-200 bg-slate-50 px-3 py-2 text-xs tabular-nums"
      aria-live="polite"
    >
      <div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-slate-700">
        <span>
          Total: <strong class="font-semibold text-slate-900">{totalTrendOut.toLocaleString('id-ID')} unit</strong>
        </span>
        <span>
          Rata-rata/hari: <strong class="font-semibold text-amber-800">{avgTrendOut.toFixed(1)} unit</strong>
        </span>
        <span>
          Puncak:
          {#if peakTrend.maxVal > 0}
            <strong class="font-semibold text-[#134e4a]">{formatShortDate(peakTrend.peakDate)} ({peakTrend.maxVal.toLocaleString('id-ID')} unit)</strong>
          {:else}
            <strong class="font-semibold text-slate-900">0 unit</strong>
          {/if}
        </span>
      </div>

      <div>
        {#if activeTrendPoint}
          <span class="inline-block rounded bg-[#ccfbf1] px-2 py-0.5 font-mono font-semibold text-[#115e59]">
            {activeTrendPoint.date}: {activeTrendPoint.total_out.toLocaleString('id-ID')} unit keluar
          </span>
        {:else}
          <span class="text-slate-600">Arahkan kursor atau tekan Tab pada titik tanggal untuk detail unit</span>
        {/if}
      </div>
    </div>

    {#if loading && !charts}
      <p class="py-10 text-center text-sm text-slate-600">Memuat area chart tren barang keluar...</p>
    {:else if trendItems.length === 0 || !hasAnyTrendOut}
      <p class="py-10 text-center text-sm text-slate-600">
        Belum ada transaksi barang keluar (OUT) dalam {trendDays} hari terakhir. Catat mutasi OUT di tab Mutasi Stok.
      </p>
    {:else}
      {@const avgRatio = Math.min(1, Math.max(0, avgTrendOut / trendScaleMax))}
      {@const avgY = PAD_TOP + PLOT_HEIGHT * (1 - avgRatio)}
      <div class="mt-2 w-full overflow-x-auto">
        <svg
          viewBox={`0 0 ${SVG_WIDTH} ${SVG_HEIGHT}`}
          class="block w-full min-w-[560px]"
          role="img"
          aria-label={`Area chart tren barang keluar selama ${trendDays} hari terakhir`}
        >
          <!-- Y-axis label -->
          <text
            x="14"
            y={PAD_TOP + PLOT_HEIGHT / 2}
            text-anchor="middle"
            fill="#334155"
            font-size="11"
            font-weight="600"
            transform={`rotate(-90 14 ${PAD_TOP + PLOT_HEIGHT / 2})`}
          >
            Unit Keluar
          </text>

          <!-- Horizontal gridlines -->
          {#each [0, 0.5, 1] as ratio (ratio)}
            {@const yPos = PAD_TOP + PLOT_HEIGHT * (1 - ratio)}
            {@const tickValue = Math.round(trendScaleMax * ratio)}
            <line
              x1={PAD_LEFT}
              y1={yPos}
              x2={SVG_WIDTH - PAD_RIGHT}
              y2={yPos}
              stroke={ratio === 0 ? '#64748b' : '#e2e8f0'}
              stroke-dasharray={ratio === 0 ? undefined : '3 3'}
              stroke-width="1"
            />
            <text
              x={PAD_LEFT - 8}
              y={yPos + 3.5}
              text-anchor="end"
              fill="#475569"
              font-size="10.5"
              font-family="ui-monospace, monospace"
            >
              {tickValue}
            </text>
          {/each}

          <!-- Soft solid area fill & crisp trend line -->
          <path d={areaPathAttr} fill="#0f766e" fill-opacity="0.12" />
          <polyline
            points={polylinePointsAttr}
            fill="none"
            stroke="#0f766e"
            stroke-width="2.5"
            stroke-linejoin="round"
            stroke-linecap="round"
          />

          <!-- Average daily dashed reference line + inline label -->
          {#if avgTrendOut > 0}
            {@const avgLabel = `Rata-rata: ${avgTrendOut.toFixed(1)} unit/hari`}
            {@const avgBadgeY = Math.max(PAD_TOP + 2, avgY - 19)}
            <line
              x1={PAD_LEFT}
              y1={avgY}
              x2={SVG_WIDTH - PAD_RIGHT}
              y2={avgY}
              stroke="#92400e"
              stroke-dasharray="5 4"
              stroke-width="1.5"
            />
            <rect
              x={SVG_WIDTH - PAD_RIGHT - 156}
              y={avgBadgeY}
              width="154"
              height="16"
              rx="3"
              fill="#fffbeb"
              stroke="#fcd34d"
              stroke-width="1"
            />
            <text
              x={SVG_WIDTH - PAD_RIGHT - 79}
              y={avgBadgeY + 11.5}
              text-anchor="middle"
              fill="#92400e"
              font-size="10"
              font-weight="600"
              font-family="ui-monospace, monospace"
            >
              {avgLabel}
            </text>
          {/if}

          <!-- Interactive nodes, direct value labels, and date ticks -->
          {#each trendPoints as pt (pt.date)}
            {@const isActive = activeTrendIndex === pt.idx}
            {#if isActive}
              <line
                x1={pt.x}
                y1={PAD_TOP}
                x2={pt.x}
                y2={PAD_TOP + PLOT_HEIGHT}
                stroke="#94a3b8"
                stroke-dasharray="2 2"
                stroke-width="1"
              />
            {/if}

            <g
              role="button"
              tabindex="0"
              aria-label={`Tanggal ${pt.date}: ${pt.total_out} unit keluar`}
              class="cursor-pointer focus:outline-none"
              onmouseenter={() => {
                activeTrendIndex = pt.idx;
              }}
              onmouseleave={() => {
                if (activeTrendIndex === pt.idx) {
                  activeTrendIndex = null;
                }
              }}
              onfocus={() => {
                activeTrendIndex = pt.idx;
              }}
              onblur={() => {
                if (activeTrendIndex === pt.idx) {
                  activeTrendIndex = null;
                }
              }}
              onclick={() => {
                activeTrendIndex = pt.idx;
              }}
              onkeydown={(e: KeyboardEvent) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  activeTrendIndex = pt.idx;
                }
              }}
            >
              <!-- Generous invisible vertical column hit area for easy hover/tap -->
              <rect
                x={pt.x - PLOT_WIDTH / (Math.max(1, trendPoints.length) * 2)}
                y={PAD_TOP}
                width={PLOT_WIDTH / Math.max(1, trendPoints.length)}
                height={PLOT_HEIGHT}
                fill="transparent"
              />
              <circle
                cx={pt.x}
                cy={pt.y}
                r={isActive ? 6 : pt.isPeak ? 5.5 : pt.total_out > 0 ? 3.5 : 2.5}
                fill={pt.isPeak ? '#b91c1c' : pt.total_out > 0 ? '#0f766e' : '#94a3b8'}
                stroke={isActive ? '#0f172a' : '#ffffff'}
                stroke-width={isActive ? 2 : 1.5}
              />
            </g>

            {#if visibleValueLabelIndices.has(pt.idx)}
              <text
                x={pt.x}
                y={Math.max(12, pt.y - 9)}
                text-anchor="middle"
                fill={pt.isPeak ? '#991b1b' : '#0f172a'}
                font-size="10"
                font-weight="700"
                font-family="ui-monospace, monospace"
              >
                {pt.total_out}
              </text>
            {/if}

            {#if shouldShowDateTick(pt.idx, trendPoints.length)}
              <text
                x={pt.x}
                y={SVG_HEIGHT - 20}
                text-anchor="middle"
                fill="#475569"
                font-size="10"
                font-family="ui-monospace, monospace"
              >
                {formatShortDate(pt.date)}
              </text>
            {/if}
          {/each}

          <!-- X-axis label -->
          <text
            x={PAD_LEFT + PLOT_WIDTH / 2}
            y={SVG_HEIGHT - 4}
            text-anchor="middle"
            fill="#334155"
            font-size="11"
            font-weight="600"
          >
            Tanggal
          </text>
        </svg>
      </div>

      <!-- Legend -->
      <div class="mt-2 flex flex-wrap items-center gap-x-5 gap-y-1.5 border-t border-slate-200 pt-2.5 text-xs text-slate-700">
        <span class="inline-flex items-center gap-1.5">
          <span aria-hidden="true" class="inline-block h-0.5 w-4 bg-[#0f766e]"></span>
          Tren Keluar
        </span>
        <span class="inline-flex items-center gap-1.5">
          <span aria-hidden="true" class="inline-block h-2.5 w-2.5 rounded-full bg-[#b91c1c]"></span>
          Puncak Tertinggi
        </span>
        <span class="inline-flex items-center gap-1.5">
          <span aria-hidden="true" class="inline-block w-4 border-t-2 border-dashed border-amber-800"></span>
          Rata-rata Harian
        </span>
      </div>
    {/if}
  </section>
</div>

<style>
  .bullet-safety-zone {
    background-color: #fef3c7;
    background-image: repeating-linear-gradient(
      -45deg,
      rgba(217, 119, 6, 0.16),
      rgba(217, 119, 6, 0.16) 4px,
      transparent 4px,
      transparent 8px
    );
  }
</style>
