<script lang="ts">
  interface Props {
    offset: number;
    limit: number;
    itemCount: number;
    loading?: boolean;
    onPrev: () => void;
    onNext: () => void;
  }

  let {
    offset,
    limit,
    itemCount,
    loading = false,
    onPrev,
    onNext,
  }: Props = $props();

  const currentPage = $derived(Math.floor(offset / limit) + 1);
  const canPrev = $derived(offset > 0 && !loading);
  const canNext = $derived(itemCount === limit && !loading);
</script>

<div class="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-slate-200 pt-3 text-sm text-slate-700">
  <span>Halaman {currentPage} ({itemCount} baris ditampilkan)</span>
  <div class="flex items-center gap-2">
    <button
      type="button"
      onclick={onPrev}
      disabled={!canPrev}
      class="rounded border border-slate-300 bg-white px-3 py-1.5 font-medium text-slate-800 hover:bg-slate-100 disabled:opacity-50"
    >
      Sebelumnya
    </button>
    <button
      type="button"
      onclick={onNext}
      disabled={!canNext}
      class="rounded border border-slate-300 bg-white px-3 py-1.5 font-medium text-slate-800 hover:bg-slate-100 disabled:opacity-50"
    >
      Berikutnya
    </button>
  </div>
</div>
