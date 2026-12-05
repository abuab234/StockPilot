<script lang="ts">
  import { tick } from 'svelte';
  import PaginationControls from '../components/PaginationControls.svelte';
  import {
    createProduct,
    createSupplier,
    createUser,
    deleteProduct,
    deleteSupplier,
    importProductsCsv,
    listSuppliers,
    listUsers,
    normalizeCommandError,
    resetUserPin,
    searchProducts,
    seedDemoData,
    toggleUserActive,
    updateOwnAccount,
    updateProduct,
    updateSupplier,
    type CsvRowError,
    type ProductWithStock,
    type SessionUser,
    type Supplier,
    type UserRecord,
    type UserRole,
  } from '../lib/tauri';

  interface Props {
    currentUser: SessionUser;
    onUserUpdated?: (user: SessionUser) => Promise<void> | void;
  }

  let { currentUser, onUserUpdated }: Props = $props();

  const PAGE_LIMIT = 20;

  let activeTab = $state<'products' | 'suppliers' | 'users'>('products');

  // Product state
  let productSearchInput = $state('');
  let productQuery = $state('');
  let productOffset = $state(0);
  let products = $state<ProductWithStock[]>([]);
  let loadingProducts = $state(false);
  let editingProductId = $state<number | null>(null);
  let confirmDeleteProductId = $state<number | null>(null);

  let sku = $state('');
  let barcode = $state('');
  let productName = $state('');
  let category = $state('');
  let unit = $state('pcs');
  let costPrice = $state('0');
  let sellPrice = $state('0');
  let leadTimeDays = $state('1');
  let supplierId = $state<string>('');

  // Supplier state
  let supplierSearchInput = $state('');
  let supplierQuery = $state('');
  let supplierOffset = $state(0);
  let suppliers = $state<Supplier[]>([]);
  let supplierOptions = $state<Supplier[]>([]);
  let loadingSuppliers = $state(false);
  let editingSupplierId = $state<number | null>(null);
  let confirmDeleteSupplierId = $state<number | null>(null);

  let supplierName = $state('');
  let supplierContact = $state('');
  let supplierLeadTime = $state('1');

  let saving = $state(false);
  let importingCsv = $state(false);
  let seedingDemo = $state(false);
  let confirmSeedDemo = $state(false);
  let csvFileInputEl = $state<HTMLInputElement | null>(null);
  let importErrors = $state<CsvRowError[]>([]);
  let feedback = $state<{ kind: 'success' | 'error'; text: string } | null>(null);

  // User account management state
  let users = $state<UserRecord[]>([]);
  let loadingUsers = $state(false);
  let savingUserAction = $state(false);
  let ownDisplayName = $state('');
  let ownNewPin = $state('');
  let ownConfirmPin = $state('');
  let newUserName = $state('');
  let newUserRole = $state<UserRole>('cashier');
  let newUserPin = $state('');
  let resettingPinUserId = $state<number | null>(null);
  let inlineResetPin = $state('');
  let inlinePinInputEl = $state<HTMLInputElement | null>(null);
  let confirmToggleUserId = $state<number | null>(null);

  const activeOwnerCount = $derived(
    users.filter((u) => u.role === 'owner' && u.is_active).length,
  );

  function sanitizePinDigits(raw: string): string {
    return raw.replace(/\D/g, '').slice(0, 6);
  }

  $effect(() => {
    ownDisplayName = currentUser.name;
  });

  // Debounce product search so typing quickly does not flood local database queries.
  $effect(() => {
    const raw = productSearchInput;
    const timer = setTimeout(() => {
      if (productQuery !== raw) {
        productOffset = 0;
        productQuery = raw;
      }
    }, 250);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const raw = supplierSearchInput;
    const timer = setTimeout(() => {
      if (supplierQuery !== raw) {
        supplierOffset = 0;
        supplierQuery = raw;
      }
    }, 250);
    return () => clearTimeout(timer);
  });

  async function loadProducts() {
    loadingProducts = true;
    try {
      products = await searchProducts(productQuery.trim() || null, PAGE_LIMIT, productOffset);
    } catch (err) {
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    } finally {
      loadingProducts = false;
    }
  }

  async function loadSuppliers() {
    loadingSuppliers = true;
    try {
      suppliers = await listSuppliers(supplierQuery.trim() || null, PAGE_LIMIT, supplierOffset);
    } catch (err) {
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    } finally {
      loadingSuppliers = false;
    }
  }

  async function loadSupplierDropdown() {
    try {
      supplierOptions = await listSuppliers(null, 200, 0);
    } catch {
      supplierOptions = [];
    }
  }

  async function loadUsers() {
    loadingUsers = true;
    try {
      users = await listUsers();
    } catch (err) {
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    } finally {
      loadingUsers = false;
    }
  }

  $effect(() => {
    void productQuery;
    void productOffset;
    void loadProducts();
  });

  $effect(() => {
    void supplierQuery;
    void supplierOffset;
    void loadSuppliers();
  });

  $effect(() => {
    void loadSupplierDropdown();
  });

  $effect(() => {
    if (activeTab === 'users') {
      void loadUsers();
    }
  });

  function resetProductForm() {
    editingProductId = null;
    sku = '';
    barcode = '';
    productName = '';
    category = '';
    unit = 'pcs';
    costPrice = '0';
    sellPrice = '0';
    leadTimeDays = '1';
    supplierId = '';
  }

  function startEditProduct(p: ProductWithStock) {
    editingProductId = p.id;
    sku = p.sku;
    barcode = p.barcode ?? '';
    productName = p.name;
    category = p.category;
    unit = p.unit;
    costPrice = String(p.cost_price);
    sellPrice = String(p.sell_price);
    leadTimeDays = String(p.lead_time_days);
    supplierId = p.supplier_id ? String(p.supplier_id) : '';
    feedback = null;
  }

  async function handleSaveProduct(event: SubmitEvent) {
    event.preventDefault();
    saving = true;
    feedback = null;
    try {
      const payload = {
        sku,
        barcode: barcode.trim() || null,
        name: productName,
        category,
        unit,
        cost_price: Number.parseInt(costPrice, 10) || 0,
        sell_price: Number.parseInt(sellPrice, 10) || 0,
        lead_time_days: Number.parseInt(leadTimeDays, 10) || 0,
        supplier_id: supplierId ? Number.parseInt(supplierId, 10) : null,
      };

      if (editingProductId !== null) {
        const updated = await updateProduct(editingProductId, payload);
        feedback = { kind: 'success', text: `Produk ${updated.sku} berhasil diperbarui.` };
      } else {
        const created = await createProduct(payload);
        feedback = { kind: 'success', text: `Produk ${created.sku} berhasil ditambahkan.` };
      }

      resetProductForm();
      await loadProducts();
    } catch (err) {
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    } finally {
      saving = false;
    }
  }

  async function handleDeleteProduct(id: number) {
    feedback = null;
    try {
      await deleteProduct(id);
      confirmDeleteProductId = null;
      if (editingProductId === id) {
        resetProductForm();
      }
      feedback = { kind: 'success', text: 'Produk dihapus.' };
      await loadProducts();
    } catch (err) {
      confirmDeleteProductId = null;
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    }
  }

  function resetSupplierForm() {
    editingSupplierId = null;
    supplierName = '';
    supplierContact = '';
    supplierLeadTime = '1';
  }

  function startEditSupplier(s: Supplier) {
    editingSupplierId = s.id;
    supplierName = s.name;
    supplierContact = s.contact;
    supplierLeadTime = String(s.avg_lead_time_days);
    feedback = null;
  }

  async function handleSaveSupplier(event: SubmitEvent) {
    event.preventDefault();
    saving = true;
    feedback = null;
    try {
      const payload = {
        name: supplierName,
        contact: supplierContact,
        avg_lead_time_days: Number.parseInt(supplierLeadTime, 10) || 0,
      };

      if (editingSupplierId !== null) {
        const updated = await updateSupplier(editingSupplierId, payload);
        feedback = { kind: 'success', text: `Supplier ${updated.name} berhasil diperbarui.` };
      } else {
        const created = await createSupplier(payload);
        feedback = { kind: 'success', text: `Supplier ${created.name} berhasil ditambahkan.` };
      }

      resetSupplierForm();
      await Promise.all([loadSuppliers(), loadSupplierDropdown()]);
    } catch (err) {
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    } finally {
      saving = false;
    }
  }

  async function handleDeleteSupplier(id: number) {
    feedback = null;
    try {
      await deleteSupplier(id);
      confirmDeleteSupplierId = null;
      if (editingSupplierId === id) {
        resetSupplierForm();
      }
      feedback = { kind: 'success', text: 'Supplier dihapus.' };
      await Promise.all([loadSuppliers(), loadSupplierDropdown()]);
    } catch (err) {
      confirmDeleteSupplierId = null;
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    }
  }

  async function handleImportCsvFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) {
      return;
    }

    importingCsv = true;
    feedback = null;
    importErrors = [];
    try {
      const content = await file.text();
      const summary = await importProductsCsv(file.name, content);
      importErrors = summary.errors;
      feedback = {
        kind: summary.failed_count > 0 && summary.imported_count === 0 ? 'error' : 'success',
        text: `Impor CSV selesai: ${summary.imported_count} berhasil, ${summary.failed_count} gagal (dari ${summary.total_rows} baris).`,
      };
      productOffset = 0;
      await loadProducts();
    } catch (err) {
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    } finally {
      input.value = '';
      importingCsv = false;
    }
  }

  async function handleSeedDemo() {
    seedingDemo = true;
    feedback = null;
    importErrors = [];
    try {
      const summary = await seedDemoData();
      confirmSeedDemo = false;
      if (summary.already_seeded) {
        feedback = {
          kind: 'success',
          text: 'Data demo 1 tahun sudah ada di database (tidak diduplikasi).',
        };
      } else {
        feedback = {
          kind: 'success',
          text: `Data demo dimuat: ${summary.suppliers_added} supplier, ${summary.products_added} SKU, ${summary.movements_added} mutasi, ${summary.forecasts_updated} prediksi dihitung.`,
        };
      }
      productOffset = 0;
      supplierOffset = 0;
      await Promise.all([loadProducts(), loadSuppliers(), loadSupplierDropdown()]);
    } catch (err) {
      confirmSeedDemo = false;
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    } finally {
      seedingDemo = false;
    }
  }

  async function handleUpdateOwnAccount(event: SubmitEvent) {
    event.preventDefault();
    const cleanName = ownDisplayName.trim();
    if (!cleanName) {
      feedback = { kind: 'error', text: 'Nama tampilan Owner wajib diisi.' };
      return;
    }
    if (ownNewPin.length > 0) {
      if (!/^\d{4,6}$/.test(ownNewPin)) {
        feedback = { kind: 'error', text: 'PIN baru harus terdiri dari 4 sampai 6 angka.' };
        return;
      }
      if (ownNewPin !== ownConfirmPin) {
        feedback = { kind: 'error', text: 'Konfirmasi PIN baru tidak cocok.' };
        ownConfirmPin = '';
        return;
      }
    }

    savingUserAction = true;
    feedback = null;
    try {
      const updated = await updateOwnAccount(cleanName, ownNewPin.length > 0 ? ownNewPin : null);
      ownDisplayName = updated.name;
      const pinChanged = ownNewPin.length > 0;
      ownNewPin = '';
      ownConfirmPin = '';
      await onUserUpdated?.(updated);
      await loadUsers();
      feedback = {
        kind: 'success',
        text: pinChanged
          ? `Nama (${updated.name}) dan PIN Owner berhasil diperbarui.`
          : `Nama tampilan Owner berhasil diubah menjadi ${updated.name}.`,
      };
    } catch (err) {
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    } finally {
      savingUserAction = false;
    }
  }

  async function handleCreateUser(event: SubmitEvent) {
    event.preventDefault();
    const cleanName = newUserName.trim();
    if (!cleanName) {
      feedback = { kind: 'error', text: 'Nama akun wajib diisi.' };
      return;
    }
    if (!/^\d{4,6}$/.test(newUserPin)) {
      feedback = { kind: 'error', text: 'PIN harus terdiri dari 4 sampai 6 angka.' };
      return;
    }

    savingUserAction = true;
    feedback = null;
    try {
      const created = await createUser(cleanName, newUserRole, newUserPin);
      newUserName = '';
      newUserRole = 'cashier';
      newUserPin = '';
      feedback = {
        kind: 'success',
        text: `Akun ${created.name} (${created.role === 'owner' ? 'Owner' : 'Kasir'}) berhasil dibuat.`,
      };
      await loadUsers();
    } catch (err) {
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    } finally {
      savingUserAction = false;
    }
  }

  async function startInlineResetPin(userId: number) {
    confirmToggleUserId = null;
    resettingPinUserId = userId;
    inlineResetPin = '';
    feedback = null;
    await tick();
    inlinePinInputEl?.focus();
  }

  async function handleSubmitResetPin(event: SubmitEvent, user: UserRecord) {
    event.preventDefault();
    if (!/^\d{4,6}$/.test(inlineResetPin)) {
      feedback = { kind: 'error', text: 'PIN baru harus terdiri dari 4 sampai 6 angka.' };
      await tick();
      inlinePinInputEl?.focus();
      return;
    }

    savingUserAction = true;
    feedback = null;
    try {
      await resetUserPin(user.id, inlineResetPin);
      resettingPinUserId = null;
      inlineResetPin = '';
      feedback = { kind: 'success', text: `PIN untuk ${user.name} berhasil direset.` };
    } catch (err) {
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    } finally {
      savingUserAction = false;
    }
  }

  async function handleToggleUserActive(user: UserRecord) {
    savingUserAction = true;
    feedback = null;
    try {
      const updated = await toggleUserActive(user.id, !user.is_active);
      confirmToggleUserId = null;
      feedback = {
        kind: 'success',
        text: `Akun ${updated.name} sekarang ${updated.is_active ? 'Aktif' : 'Nonaktif'}.`,
      };
      await loadUsers();
    } catch (err) {
      confirmToggleUserId = null;
      feedback = { kind: 'error', text: normalizeCommandError(err).message };
    } finally {
      savingUserAction = false;
    }
  }

  function handleUsersKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      resettingPinUserId = null;
      inlineResetPin = '';
      confirmToggleUserId = null;
    }
  }
</script>

<section aria-labelledby="master-heading" class="space-y-4">
  <div class="flex flex-wrap items-center justify-between gap-3 rounded-md border border-slate-300 bg-white p-4">
    <div>
      <h2 id="master-heading" class="text-lg font-semibold text-slate-900">
        Master Produk dan Supplier
      </h2>
      <p class="mt-0.5 text-xs text-slate-600">
        Header CSV impor: sku, barcode, name, category, unit, cost_price, sell_price, lead_time_days
      </p>
    </div>

    <div class="flex flex-wrap items-center gap-2">
      <input
        bind:this={csvFileInputEl}
        type="file"
        accept=".csv,text/csv"
        class="hidden"
        onchange={handleImportCsvFile}
      />
      <button
        type="button"
        onclick={() => csvFileInputEl?.click()}
        disabled={importingCsv}
        class="rounded border border-slate-300 bg-white px-3 py-1.5 text-sm font-medium text-slate-800 hover:bg-slate-100 disabled:opacity-50"
      >
        {importingCsv ? 'Mengimpor CSV...' : 'Impor Produk (CSV)'}
      </button>

      {#if confirmSeedDemo}
        <button
          type="button"
          onclick={handleSeedDemo}
          disabled={seedingDemo}
          class="rounded bg-amber-700 px-3 py-1.5 text-sm font-semibold text-white hover:bg-amber-800 disabled:opacity-50"
        >
          {seedingDemo ? 'Memuat Demo...' : 'Ya, Muat 25 SKU Demo'}
        </button>
        <button
          type="button"
          onclick={() => {
            confirmSeedDemo = false;
          }}
          disabled={seedingDemo}
          class="rounded border border-slate-300 bg-white px-3 py-1.5 text-sm text-slate-700 hover:bg-slate-100"
        >
          Batal
        </button>
      {:else}
        <button
          type="button"
          onclick={() => {
            confirmSeedDemo = true;
          }}
          disabled={seedingDemo}
          class="rounded border border-slate-300 bg-white px-3 py-1.5 text-sm font-medium text-slate-800 hover:bg-slate-100 disabled:opacity-50"
        >
          Muat Data Demo 1 Tahun
        </button>
      {/if}

      <div role="tablist" aria-label="Kategori master data" class="flex flex-wrap gap-2 border-l border-slate-200 pl-2">
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'products'}
          onclick={() => {
            activeTab = 'products';
            feedback = null;
          }}
          class="rounded px-3 py-1.5 text-sm font-semibold {activeTab === 'products'
            ? 'bg-[#0f766e] text-white'
            : 'border border-slate-300 bg-white text-slate-700 hover:bg-slate-100'}"
        >
          Produk (SKU)
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'suppliers'}
          onclick={() => {
            activeTab = 'suppliers';
            feedback = null;
          }}
          class="rounded px-3 py-1.5 text-sm font-semibold {activeTab === 'suppliers'
            ? 'bg-[#0f766e] text-white'
            : 'border border-slate-300 bg-white text-slate-700 hover:bg-slate-100'}"
        >
          Supplier
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'users'}
          onclick={() => {
            activeTab = 'users';
            feedback = null;
          }}
          class="rounded px-3 py-1.5 text-sm font-semibold {activeTab === 'users'
            ? 'bg-[#0f766e] text-white'
            : 'border border-slate-300 bg-white text-slate-700 hover:bg-slate-100'}"
        >
          Akun & PIN
        </button>
      </div>
    </div>
  </div>

  {#if feedback}
    <div
      role={feedback.kind === 'error' ? 'alert' : 'status'}
      class="rounded border px-4 py-2.5 text-sm font-medium {feedback.kind === 'error'
        ? 'border-red-300 bg-red-50 text-red-800'
        : 'border-emerald-300 bg-emerald-50 text-emerald-900'}"
    >
      <p>{feedback.text}</p>
      {#if importErrors.length > 0}
        <ul class="mt-2 list-disc rounded border border-red-200 bg-white py-2 pr-3 pl-6 text-xs text-red-800">
          {#each importErrors.slice(0, 10) as errRow (errRow.row)}
            <li>Baris {errRow.row} ({errRow.sku || 'tanpa SKU'}): {errRow.error}</li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}

  {#if activeTab === 'products'}
    <div class="grid gap-4 lg:grid-cols-12">
      <form
        onsubmit={handleSaveProduct}
        class="space-y-3 rounded-md border border-slate-300 bg-white p-4 lg:col-span-4"
      >
        <div class="flex items-center justify-between">
          <h3 class="text-base font-semibold text-slate-900">
            {editingProductId !== null ? 'Edit Produk' : 'Tambah Produk Baru'}
          </h3>
          {#if editingProductId !== null}
            <button
              type="button"
              onclick={resetProductForm}
              class="text-xs font-medium text-slate-700 underline hover:text-slate-900"
            >
              Batal Edit
            </button>
          {/if}
        </div>

        <div class="grid grid-cols-2 gap-2">
          <div>
            <label for="p-sku" class="block text-xs font-medium text-slate-700">SKU *</label>
            <input id="p-sku" bind:value={sku} required class="mt-1 w-full rounded border border-slate-300 px-2.5 py-1.5 font-mono text-sm" />
          </div>
          <div>
            <label for="p-barcode" class="block text-xs font-medium text-slate-700">Barcode</label>
            <input id="p-barcode" bind:value={barcode} class="mt-1 w-full rounded border border-slate-300 px-2.5 py-1.5 font-mono text-sm" />
          </div>
        </div>

        <div>
          <label for="p-name" class="block text-xs font-medium text-slate-700">Nama Produk *</label>
          <input id="p-name" bind:value={productName} required class="mt-1 w-full rounded border border-slate-300 px-2.5 py-1.5 text-sm" />
        </div>

        <div class="grid grid-cols-2 gap-2">
          <div>
            <label for="p-category" class="block text-xs font-medium text-slate-700">Kategori</label>
            <input id="p-category" bind:value={category} class="mt-1 w-full rounded border border-slate-300 px-2.5 py-1.5 text-sm" />
          </div>
          <div>
            <label for="p-unit" class="block text-xs font-medium text-slate-700">Satuan *</label>
            <input id="p-unit" bind:value={unit} required class="mt-1 w-full rounded border border-slate-300 px-2.5 py-1.5 text-sm" />
          </div>
        </div>

        <div class="grid grid-cols-3 gap-2">
          <div>
            <label for="p-cost" class="block text-xs font-medium text-slate-700">HPP (Rp)</label>
            <input id="p-cost" bind:value={costPrice} type="number" min="0" required class="mt-1 w-full rounded border border-slate-300 px-2.5 py-1.5 text-sm" />
          </div>
          <div>
            <label for="p-sell" class="block text-xs font-medium text-slate-700">Harga Jual</label>
            <input id="p-sell" bind:value={sellPrice} type="number" min="0" required class="mt-1 w-full rounded border border-slate-300 px-2.5 py-1.5 text-sm" />
          </div>
          <div>
            <label for="p-lead" class="block text-xs font-medium text-slate-700">Lead (hari)</label>
            <input id="p-lead" bind:value={leadTimeDays} type="number" min="0" required class="mt-1 w-full rounded border border-slate-300 px-2.5 py-1.5 text-sm" />
          </div>
        </div>

        <div>
          <label for="p-supplier" class="block text-xs font-medium text-slate-700">Supplier</label>
          <select id="p-supplier" bind:value={supplierId} class="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm">
            <option value="">Tanpa supplier</option>
            {#each supplierOptions as sup (sup.id)}
              <option value={String(sup.id)}>{sup.name}</option>
            {/each}
          </select>
        </div>

        <button
          type="submit"
          disabled={saving}
          class="w-full rounded bg-[#0f766e] px-4 py-2 text-sm font-semibold text-white hover:bg-[#115e59] disabled:opacity-60"
        >
          {saving ? 'Menyimpan...' : editingProductId !== null ? 'Simpan Perubahan' : 'Tambah Produk'}
        </button>
      </form>

      <div class="rounded-md border border-slate-300 bg-white p-4 lg:col-span-8">
        <div class="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200 pb-3">
          <div class="w-full sm:max-w-xs">
            <label for="search-products" class="sr-only">Cari SKU, barcode, atau nama produk</label>
            <input
              id="search-products"
              bind:value={productSearchInput}
              type="search"
              placeholder="Cari SKU, barcode, atau nama..."
              class="w-full rounded border border-slate-300 px-3 py-1.5 text-sm"
            />
          </div>
        </div>

        {#if loadingProducts}
          <p class="py-8 text-center text-sm text-slate-600">Memuat daftar produk...</p>
        {:else if products.length === 0}
          <p class="py-8 text-center text-sm text-slate-600">
            {productQuery.trim()
              ? `Tidak ada produk yang cocok dengan "${productQuery.trim()}".`
              : 'Belum ada produk terdaftar. Gunakan formulir di samping untuk menambahkan SKU pertama.'}
          </p>
        {:else}
          <div class="mt-3 overflow-x-auto">
            <table class="w-full border-collapse text-left text-sm">
              <thead>
                <tr class="border-b border-slate-300 text-xs font-semibold uppercase text-slate-700">
                  <th class="py-2 pr-3">SKU</th>
                  <th class="py-2 pr-3">Nama</th>
                  <th class="py-2 pr-3 text-right">Stok</th>
                  <th class="py-2 pr-3 text-right">Harga Jual</th>
                  <th class="py-2 pr-3 text-right">Lead</th>
                  <th class="py-2 text-right">Aksi</th>
                </tr>
              </thead>
              <tbody class="divide-y divide-slate-200">
                {#each products as p (p.id)}
                  <tr class="hover:bg-slate-50">
                    <td class="py-2 pr-3 font-mono text-xs text-slate-800">{p.sku}</td>
                    <td class="py-2 pr-3 font-medium text-slate-900">{p.name}</td>
                    <td class="py-2 pr-3 text-right font-semibold text-slate-900">
                      {p.current_stock} {p.unit}
                    </td>
                    <td class="py-2 pr-3 text-right text-slate-700">
                      Rp {p.sell_price.toLocaleString('id-ID')}
                    </td>
                    <td class="py-2 pr-3 text-right text-slate-700">{p.lead_time_days} hr</td>
                    <td class="py-2 text-right">
                      <div class="inline-flex items-center gap-2">
                        <button
                          type="button"
                          onclick={() => startEditProduct(p)}
                          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs font-medium text-slate-800 hover:bg-slate-100"
                        >
                          Edit
                        </button>
                        {#if confirmDeleteProductId === p.id}
                          <button
                            type="button"
                            onclick={() => handleDeleteProduct(p.id)}
                            class="rounded bg-red-700 px-2 py-1 text-xs font-semibold text-white hover:bg-red-800"
                          >
                            Ya, Hapus
                          </button>
                          <button
                            type="button"
                            onclick={() => {
                              confirmDeleteProductId = null;
                            }}
                            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700"
                          >
                            Batal
                          </button>
                        {:else}
                          <button
                            type="button"
                            onclick={() => {
                              confirmDeleteProductId = p.id;
                            }}
                            class="rounded border border-red-300 bg-white px-2 py-1 text-xs font-medium text-red-700 hover:bg-red-50"
                          >
                            Hapus
                          </button>
                        {/if}
                      </div>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
          <PaginationControls
            offset={productOffset}
            limit={PAGE_LIMIT}
            itemCount={products.length}
            loading={loadingProducts}
            onPrev={() => {
              productOffset = Math.max(0, productOffset - PAGE_LIMIT);
            }}
            onNext={() => {
              productOffset += PAGE_LIMIT;
            }}
          />
        {/if}
      </div>
    </div>
  {:else if activeTab === 'suppliers'}
    <div class="grid gap-4 lg:grid-cols-12">
      <form
        onsubmit={handleSaveSupplier}
        class="space-y-3 rounded-md border border-slate-300 bg-white p-4 lg:col-span-4"
      >
        <div class="flex items-center justify-between">
          <h3 class="text-base font-semibold text-slate-900">
            {editingSupplierId !== null ? 'Edit Supplier' : 'Tambah Supplier Baru'}
          </h3>
          {#if editingSupplierId !== null}
            <button
              type="button"
              onclick={resetSupplierForm}
              class="text-xs font-medium text-slate-700 underline hover:text-slate-900"
            >
              Batal Edit
            </button>
          {/if}
        </div>

        <div>
          <label for="s-name" class="block text-xs font-medium text-slate-700">Nama Supplier *</label>
          <input id="s-name" bind:value={supplierName} required class="mt-1 w-full rounded border border-slate-300 px-2.5 py-1.5 text-sm" />
        </div>
        <div>
          <label for="s-contact" class="block text-xs font-medium text-slate-700">Kontak (Telepon / Email)</label>
          <input id="s-contact" bind:value={supplierContact} class="mt-1 w-full rounded border border-slate-300 px-2.5 py-1.5 text-sm" />
        </div>
        <div>
          <label for="s-lead" class="block text-xs font-medium text-slate-700">Rata-rata Lead Time (hari)</label>
          <input id="s-lead" bind:value={supplierLeadTime} type="number" min="0" required class="mt-1 w-full rounded border border-slate-300 px-2.5 py-1.5 text-sm" />
        </div>

        <button
          type="submit"
          disabled={saving}
          class="w-full rounded bg-[#0f766e] px-4 py-2 text-sm font-semibold text-white hover:bg-[#115e59] disabled:opacity-60"
        >
          {saving ? 'Menyimpan...' : editingSupplierId !== null ? 'Simpan Perubahan' : 'Tambah Supplier'}
        </button>
      </form>

      <div class="rounded-md border border-slate-300 bg-white p-4 lg:col-span-8">
        <div class="border-b border-slate-200 pb-3">
          <label for="search-suppliers" class="sr-only">Cari nama atau kontak supplier</label>
          <input
            id="search-suppliers"
            bind:value={supplierSearchInput}
            type="search"
            placeholder="Cari nama atau kontak supplier..."
            class="w-full rounded border border-slate-300 px-3 py-1.5 text-sm sm:max-w-xs"
          />
        </div>

        {#if loadingSuppliers}
          <p class="py-8 text-center text-sm text-slate-600">Memuat daftar supplier...</p>
        {:else if suppliers.length === 0}
          <p class="py-8 text-center text-sm text-slate-600">
            {supplierQuery.trim()
              ? `Tidak ada supplier yang cocok dengan "${supplierQuery.trim()}".`
              : 'Belum ada supplier terdaftar. Gunakan formulir di samping untuk menambahkan supplier.'}
          </p>
        {:else}
          <div class="mt-3 overflow-x-auto">
            <table class="w-full border-collapse text-left text-sm">
              <thead>
                <tr class="border-b border-slate-300 text-xs font-semibold uppercase text-slate-700">
                  <th class="py-2 pr-3">Nama Supplier</th>
                  <th class="py-2 pr-3">Kontak</th>
                  <th class="py-2 pr-3 text-right">Avg Lead Time</th>
                  <th class="py-2 text-right">Aksi</th>
                </tr>
              </thead>
              <tbody class="divide-y divide-slate-200">
                {#each suppliers as s (s.id)}
                  <tr class="hover:bg-slate-50">
                    <td class="py-2 pr-3 font-medium text-slate-900">{s.name}</td>
                    <td class="py-2 pr-3 text-slate-700">{s.contact || '-'}</td>
                    <td class="py-2 pr-3 text-right text-slate-700">{s.avg_lead_time_days} hari</td>
                    <td class="py-2 text-right">
                      <div class="inline-flex items-center gap-2">
                        <button
                          type="button"
                          onclick={() => startEditSupplier(s)}
                          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs font-medium text-slate-800 hover:bg-slate-100"
                        >
                          Edit
                        </button>
                        {#if confirmDeleteSupplierId === s.id}
                          <button
                            type="button"
                            onclick={() => handleDeleteSupplier(s.id)}
                            class="rounded bg-red-700 px-2 py-1 text-xs font-semibold text-white hover:bg-red-800"
                          >
                            Ya, Hapus
                          </button>
                          <button
                            type="button"
                            onclick={() => {
                              confirmDeleteSupplierId = null;
                            }}
                            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700"
                          >
                            Batal
                          </button>
                        {:else}
                          <button
                            type="button"
                            onclick={() => {
                              confirmDeleteSupplierId = s.id;
                            }}
                            class="rounded border border-red-300 bg-white px-2 py-1 text-xs font-medium text-red-700 hover:bg-red-50"
                          >
                            Hapus
                          </button>
                        {/if}
                      </div>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
          <PaginationControls
            offset={supplierOffset}
            limit={PAGE_LIMIT}
            itemCount={suppliers.length}
            loading={loadingSuppliers}
            onPrev={() => {
              supplierOffset = Math.max(0, supplierOffset - PAGE_LIMIT);
            }}
            onNext={() => {
              supplierOffset += PAGE_LIMIT;
            }}
          />
        {/if}
      </div>
    </div>
  {:else}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div onkeydown={handleUsersKeydown} class="grid gap-4 lg:grid-cols-12">
      <div class="space-y-4 lg:col-span-4">
        <form
          onsubmit={handleUpdateOwnAccount}
          class="space-y-3 rounded-md border border-slate-300 bg-white p-4"
        >
          <div>
            <h3 class="text-base font-semibold text-slate-900">Profil & PIN Anda (Owner)</h3>
            <p class="mt-0.5 text-xs text-slate-600">
              Ubah nama tampilan atau ganti PIN bawaan akun Owner yang sedang login.
            </p>
          </div>

          <div>
            <label for="own-name" class="block text-xs font-medium text-slate-700">Nama Tampilan *</label>
            <input
              id="own-name"
              bind:value={ownDisplayName}
              type="text"
              required
              placeholder="Contoh: Budi Santoso"
              class="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-900"
            />
          </div>

          <div class="grid grid-cols-2 gap-2">
            <div>
              <label for="own-pin" class="block text-xs font-medium text-slate-700">PIN Baru (opsional)</label>
              <input
                id="own-pin"
                value={ownNewPin}
                oninput={(e) => {
                  ownNewPin = sanitizePinDigits((e.currentTarget as HTMLInputElement).value);
                }}
                type="password"
                inputmode="numeric"
                pattern={"[0-9]{4,6}"}
                maxlength={6}
                autocomplete="new-password"
                placeholder="4-6 digit"
                class="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 font-mono text-sm tracking-[0.2em] tabular-nums text-slate-900"
              />
            </div>
            <div>
              <label for="own-pin-confirm" class="block text-xs font-medium text-slate-700">Konfirmasi PIN</label>
              <input
                id="own-pin-confirm"
                value={ownConfirmPin}
                oninput={(e) => {
                  ownConfirmPin = sanitizePinDigits((e.currentTarget as HTMLInputElement).value);
                }}
                type="password"
                inputmode="numeric"
                pattern={"[0-9]{4,6}"}
                maxlength={6}
                autocomplete="new-password"
                placeholder="Ulangi PIN"
                class="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 font-mono text-sm tracking-[0.2em] tabular-nums text-slate-900"
              />
            </div>
          </div>

          <button
            type="submit"
            disabled={savingUserAction}
            class="min-h-10 w-full rounded border border-[#0f766e] bg-teal-50 px-4 py-2 text-sm font-semibold text-[#0f766e] hover:bg-teal-100 disabled:opacity-60"
          >
            {savingUserAction ? 'Menyimpan...' : 'Simpan Profil & PIN Owner'}
          </button>
        </form>

        <form
          onsubmit={handleCreateUser}
          class="space-y-3 rounded-md border border-slate-300 bg-white p-4"
        >
          <div>
            <h3 class="text-base font-semibold text-slate-900">Tambah Akun Baru</h3>
            <p class="mt-0.5 text-xs text-slate-600">
              Buat akun Kasir atau Owner baru dengan PIN 4-6 digit.
            </p>
          </div>

          <div>
            <label for="u-name" class="block text-xs font-medium text-slate-700">Nama Petugas *</label>
            <input
              id="u-name"
              bind:value={newUserName}
              type="text"
              required
              placeholder="Contoh: Siti Rahma"
              class="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-900"
            />
          </div>

          <div class="grid grid-cols-2 gap-2">
            <div>
              <label for="u-role" class="block text-xs font-medium text-slate-700">Role *</label>
              <select
                id="u-role"
                bind:value={newUserRole}
                class="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-900"
              >
                <option value="cashier">Kasir</option>
                <option value="owner">Owner</option>
              </select>
            </div>
            <div>
              <label for="u-pin" class="block text-xs font-medium text-slate-700">PIN (4-6 digit) *</label>
              <input
                id="u-pin"
                value={newUserPin}
                oninput={(e) => {
                  newUserPin = sanitizePinDigits((e.currentTarget as HTMLInputElement).value);
                }}
                type="password"
                inputmode="numeric"
                pattern={"[0-9]{4,6}"}
                maxlength={6}
                autocomplete="new-password"
                required
                placeholder="••••"
                class="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 font-mono text-sm tracking-[0.2em] tabular-nums text-slate-900"
              />
            </div>
          </div>

          <button
            type="submit"
            disabled={savingUserAction}
            class="min-h-10 w-full rounded bg-[#0f766e] px-4 py-2 text-sm font-semibold text-white hover:bg-[#115e59] disabled:opacity-60"
          >
            {savingUserAction ? 'Menyimpan...' : 'Buat Akun Pengguna'}
          </button>
        </form>
      </div>

      <div class="rounded-md border border-slate-300 bg-white p-4 lg:col-span-8">
        <div class="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200 pb-3">
          <div>
            <h3 class="text-base font-semibold text-slate-900">Daftar Akun Pengguna</h3>
            <p class="text-xs text-slate-600">
              Akun yang sedang login dan Owner aktif terakhir tidak dapat dinonaktifkan.
            </p>
          </div>
          <button
            type="button"
            onclick={() => {
              void loadUsers();
            }}
            disabled={loadingUsers}
            class="rounded border border-slate-300 bg-white px-3 py-1.5 text-xs font-medium text-slate-800 hover:bg-slate-100 disabled:opacity-50"
          >
            Muat Ulang
          </button>
        </div>

        {#if loadingUsers}
          <p class="py-8 text-center text-sm text-slate-600">Memuat daftar akun...</p>
        {:else if users.length === 0}
          <p class="py-8 text-center text-sm text-slate-600">
            Belum ada akun terdaftar. Gunakan formulir di samping untuk membuat akun baru.
          </p>
        {:else}
          <div class="mt-3 overflow-x-auto">
            <table class="w-full border-collapse text-left text-sm">
              <thead>
                <tr class="border-b border-slate-300 text-xs font-semibold uppercase text-slate-700">
                  <th class="py-2 pr-3">Nama</th>
                  <th class="py-2 pr-3">Role</th>
                  <th class="py-2 pr-3">Status</th>
                  <th class="py-2 pr-3">Dibuat</th>
                  <th class="py-2 text-right">Aksi</th>
                </tr>
              </thead>
              <tbody class="divide-y divide-slate-200">
                {#each users as u (u.id)}
                  {@const isSelf = u.id === currentUser.id}
                  {@const isLastActiveOwner = u.role === 'owner' && u.is_active && activeOwnerCount <= 1}
                  {@const cannotDeactivate = u.is_active && (isSelf || isLastActiveOwner)}
                  {@const lockReason = isSelf
                    ? 'Akun yang sedang login tidak dapat dinonaktifkan'
                    : isLastActiveOwner
                      ? 'Owner aktif terakhir tidak dapat dinonaktifkan'
                      : undefined}
                  <tr class="hover:bg-slate-50">
                    <td class="py-2.5 pr-3 font-medium text-slate-900">
                      <span>{u.name}</span>
                      {#if isSelf}
                        <span class="ml-1.5 rounded border border-slate-300 bg-slate-100 px-1.5 py-0.5 text-xs font-medium text-slate-700">
                          Aktif Saat Ini
                        </span>
                      {/if}
                    </td>
                    <td class="py-2.5 pr-3">
                      <span
                        class="rounded border px-2 py-0.5 text-xs font-semibold {u.role === 'owner'
                          ? 'border-teal-300 bg-teal-50 text-[#0f766e]'
                          : 'border-slate-300 bg-slate-100 text-slate-800'}"
                      >
                        {u.role === 'owner' ? 'Owner' : 'Kasir'}
                      </span>
                    </td>
                    <td class="py-2.5 pr-3">
                      <span
                        class="rounded border px-2 py-0.5 text-xs font-semibold {u.is_active
                          ? 'border-emerald-300 bg-emerald-50 text-[#065f46]'
                          : 'border-amber-300 bg-amber-50 text-[#92400e]'}"
                      >
                        {u.is_active ? 'Aktif' : 'Nonaktif'}
                      </span>
                    </td>
                    <td class="py-2.5 pr-3 font-mono text-xs tabular-nums text-slate-600">
                      {u.created_at}
                    </td>
                    <td class="py-2.5 text-right">
                      <div class="inline-flex flex-wrap items-center justify-end gap-2">
                        {#if resettingPinUserId === u.id}
                          <form
                            onsubmit={(event) => handleSubmitResetPin(event, u)}
                            class="inline-flex items-center gap-1.5"
                          >
                            <label for={`reset-pin-${u.id}`} class="sr-only">
                              PIN baru untuk {u.name}
                            </label>
                            <input
                              id={`reset-pin-${u.id}`}
                              bind:this={inlinePinInputEl}
                              value={inlineResetPin}
                              oninput={(e) => {
                                inlineResetPin = sanitizePinDigits((e.currentTarget as HTMLInputElement).value);
                              }}
                              type="password"
                              inputmode="numeric"
                              pattern={"[0-9]{4,6}"}
                              maxlength={6}
                              autocomplete="new-password"
                              placeholder="PIN 4-6"
                              class="w-24 rounded border border-slate-300 bg-white px-2 py-1 font-mono text-xs tabular-nums text-slate-900"
                            />
                            <button
                              type="submit"
                              disabled={savingUserAction}
                              class="rounded bg-[#0f766e] px-2.5 py-1 text-xs font-semibold text-white hover:bg-[#115e59] disabled:opacity-50"
                            >
                              Simpan
                            </button>
                            <button
                              type="button"
                              onclick={() => {
                                resettingPinUserId = null;
                                inlineResetPin = '';
                              }}
                              class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:bg-slate-100"
                            >
                              Batal
                            </button>
                          </form>
                        {:else}
                          <button
                            type="button"
                            onclick={() => {
                              void startInlineResetPin(u.id);
                            }}
                            disabled={savingUserAction}
                            class="rounded border border-slate-300 bg-white px-2.5 py-1 text-xs font-medium text-slate-800 hover:bg-slate-100 disabled:opacity-50"
                          >
                            Reset PIN
                          </button>
                        {/if}

                        {#if confirmToggleUserId === u.id}
                          <button
                            type="button"
                            onclick={() => {
                              void handleToggleUserActive(u);
                            }}
                            disabled={savingUserAction}
                            class="rounded px-2.5 py-1 text-xs font-semibold text-white disabled:opacity-50 {u.is_active
                              ? 'bg-[#b91c1c] hover:bg-red-800'
                              : 'bg-[#0f766e] hover:bg-[#115e59]'}"
                          >
                            {u.is_active ? 'Ya, Nonaktifkan' : 'Ya, Aktifkan'}
                          </button>
                          <button
                            type="button"
                            onclick={() => {
                              confirmToggleUserId = null;
                            }}
                            disabled={savingUserAction}
                            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:bg-slate-100"
                          >
                            Batal
                          </button>
                        {:else}
                          <button
                            type="button"
                            onclick={() => {
                              resettingPinUserId = null;
                              inlineResetPin = '';
                              confirmToggleUserId = u.id;
                            }}
                            disabled={cannotDeactivate || savingUserAction}
                            title={lockReason}
                            aria-label={lockReason
                              ? `${u.is_active ? 'Nonaktifkan' : 'Aktifkan'} ${u.name}: ${lockReason}`
                              : `${u.is_active ? 'Nonaktifkan' : 'Aktifkan'} ${u.name}`}
                            class="rounded border px-2.5 py-1 text-xs font-medium disabled:opacity-45 {u.is_active
                              ? 'border-red-300 bg-white text-[#b91c1c] hover:bg-red-50'
                              : 'border-teal-300 bg-white text-[#0f766e] hover:bg-teal-50'}"
                          >
                            {u.is_active ? 'Nonaktifkan' : 'Aktifkan'}
                          </button>
                        {/if}
                      </div>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      </div>
    </div>
  {/if}
</section>
