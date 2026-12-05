import { invoke } from '@tauri-apps/api/core';

export interface AppCommandError {
  code: string;
  message: string;
}

export class TauriCommandError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = 'TauriCommandError';
    this.code = code;
  }
}

export interface Supplier {
  id: number;
  name: string;
  contact: string;
  avg_lead_time_days: number;
  created_at: string;
}

export interface SupplierInput {
  name: string;
  contact: string;
  avg_lead_time_days: number;
}

export interface Product {
  id: number;
  sku: string;
  barcode: string | null;
  name: string;
  category: string;
  unit: string;
  cost_price: number;
  sell_price: number;
  lead_time_days: number;
  supplier_id: number | null;
  created_at: string;
}

export interface ProductWithStock extends Product {
  current_stock: number;
}

export interface ProductInput {
  sku: string;
  barcode: string | null;
  name: string;
  category: string;
  unit: string;
  cost_price: number;
  sell_price: number;
  lead_time_days: number;
  supplier_id: number | null;
}

export type UserRole = 'owner' | 'cashier';

export interface SessionUser {
  id: number;
  name: string;
  role: UserRole;
}

export interface PublicUser {
  id: number;
  name: string;
  role: UserRole;
}

export interface UserRecord {
  id: number;
  name: string;
  role: UserRole;
  is_active: boolean;
  created_at: string;
}

export interface AuthStatus {
  has_owner: boolean;
  current_user: SessionUser | null;
  active_users: PublicUser[];
}

export type MovementType = 'IN' | 'OUT' | 'ADJUST' | 'RETURN';

export interface StockMovement {
  id: number;
  product_id: number;
  movement_type: MovementType;
  quantity_change: number;
  reference_note: string;
  actor_name: string | null;
  timestamp: string;
}

export interface StockMovementItem {
  id: number;
  product_id: number;
  sku: string;
  product_name: string;
  movement_type: MovementType;
  quantity_change: number;
  reference_note: string;
  actor_name: string | null;
  timestamp: string;
}

export interface NewStockMovement {
  product_id: number;
  movement_type: MovementType;
  quantity_change: number;
  reference_note: string;
}

export interface ForecastSnapshot {
  id: number;
  product_id: number;
  predicted_daily_demand: number;
  safety_stock: number;
  reorder_point: number;
  calculated_at: string;
}

export interface RestockRecommendation {
  product_id: number;
  sku: string;
  name: string;
  current_stock: number;
  predicted_daily_demand: number;
  safety_stock: number;
  reorder_point: number;
  suggested_order_qty: number;
  calculated_at: string;
}

export interface DeadStockItem {
  product_id: number;
  sku: string;
  name: string;
  current_stock: number;
  last_out_at: string | null;
  days_inactive: number;
}

export interface CsvRowError {
  row: number;
  sku: string;
  error: string;
}

export interface CsvImportSummary {
  total_rows: number;
  imported_count: number;
  failed_count: number;
  errors: CsvRowError[];
}

export interface DemoSeedSummary {
  already_seeded: boolean;
  suppliers_added: number;
  products_added: number;
  movements_added: number;
  forecasts_updated: number;
}

export interface CriticalStockChartItem {
  sku: string;
  name: string;
  current_stock: number;
  safety_stock: number;
  reorder_point: number;
  suggested_order_qty: number;
}

export interface WarehouseHealthSummary {
  total_active_skus: number;
  critical_restock_count: number;
  dead_stock_count: number;
  healthy_count: number;
  total_valuation_idr: number;
  total_units: number;
}

export interface CategoryValuationItem {
  category: string;
  total_units: number;
  total_value: number;
}

export interface DailyOutTrendItem {
  date: string;
  total_out: number;
}

export interface DashboardCharts {
  health_summary: WarehouseHealthSummary;
  critical_stock: CriticalStockChartItem[];
  category_valuations: CategoryValuationItem[];
  daily_out_trend: DailyOutTrendItem[];
}

export function normalizeCommandError(err: unknown): TauriCommandError {
  if (err instanceof TauriCommandError) {
    return err;
  }
  if (typeof err === 'object' && err !== null && 'code' in err && 'message' in err) {
    const payload = err as AppCommandError;
    return new TauriCommandError(String(payload.code), String(payload.message));
  }
  if (typeof err === 'string') {
    try {
      const parsed = JSON.parse(err) as Partial<AppCommandError>;
      if (parsed.code && parsed.message) {
        return new TauriCommandError(parsed.code, parsed.message);
      }
    } catch {
      return new TauriCommandError('IPC_ERROR', err);
    }
    return new TauriCommandError('IPC_ERROR', err);
  }
  if (err instanceof Error) {
    return new TauriCommandError('IPC_ERROR', err.message);
  }
  return new TauriCommandError('UNKNOWN_ERROR', 'Terjadi kesalahan komunikasi backend.');
}

async function invokeCommand<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (err) {
    throw normalizeCommandError(err);
  }
}

export function healthCheck(): Promise<string> {
  return invokeCommand<string>('health_check');
}

export function getAuthStatus(): Promise<AuthStatus> {
  return invokeCommand<AuthStatus>('get_auth_status');
}

export function loginWithPin(userId: number, pin: string): Promise<SessionUser> {
  return invokeCommand<SessionUser>('login_with_pin', { userId, pin });
}

export function logout(): Promise<void> {
  return invokeCommand<void>('logout');
}

export function listUsers(): Promise<UserRecord[]> {
  return invokeCommand<UserRecord[]>('list_users');
}

export function createUser(
  name: string,
  role: UserRole,
  pin: string,
): Promise<UserRecord> {
  return invokeCommand<UserRecord>('create_user', { name, role, pin });
}

export function resetUserPin(userId: number, newPin: string): Promise<void> {
  return invokeCommand<void>('reset_user_pin', { userId, newPin });
}

export function updateOwnAccount(
  name: string,
  newPin: string | null,
): Promise<SessionUser> {
  return invokeCommand<SessionUser>('update_own_account', { name, newPin });
}

export function toggleUserActive(
  userId: number,
  isActive: boolean,
): Promise<UserRecord> {
  return invokeCommand<UserRecord>('toggle_user_active', { userId, isActive });
}

export function createSupplier(input: SupplierInput): Promise<Supplier> {
  return invokeCommand<Supplier>('create_supplier', { input });
}

export function getSupplier(id: number): Promise<Supplier> {
  return invokeCommand<Supplier>('get_supplier', { id });
}

export function listSuppliers(
  search: string | null,
  limit: number,
  offset: number,
): Promise<Supplier[]> {
  return invokeCommand<Supplier[]>('list_suppliers', { search, limit, offset });
}

export function updateSupplier(id: number, input: SupplierInput): Promise<Supplier> {
  return invokeCommand<Supplier>('update_supplier', { id, input });
}

export function deleteSupplier(id: number): Promise<void> {
  return invokeCommand<void>('delete_supplier', { id });
}

export function createProduct(input: ProductInput): Promise<Product> {
  return invokeCommand<Product>('create_product', { input });
}

export function getProduct(id: number): Promise<Product> {
  return invokeCommand<Product>('get_product', { id });
}

export function findProductByCode(code: string): Promise<ProductWithStock> {
  return invokeCommand<ProductWithStock>('find_product_by_code', { code });
}

export function searchProducts(
  query: string | null,
  limit: number,
  offset: number,
): Promise<ProductWithStock[]> {
  return invokeCommand<ProductWithStock[]>('search_products', { query, limit, offset });
}

export function updateProduct(id: number, input: ProductInput): Promise<Product> {
  return invokeCommand<Product>('update_product', { id, input });
}

export function deleteProduct(id: number): Promise<void> {
  return invokeCommand<void>('delete_product', { id });
}

export function recordStockMovement(input: NewStockMovement): Promise<StockMovement> {
  return invokeCommand<StockMovement>('record_stock_movement', { input });
}

export function getCurrentStock(productId: number): Promise<number> {
  return invokeCommand<number>('get_current_stock', { productId });
}

export function listStockMovements(
  productId: number,
  limit: number,
  offset: number,
): Promise<StockMovement[]> {
  return invokeCommand<StockMovement[]>('list_stock_movements', {
    productId,
    limit,
    offset,
  });
}

export function listRecentStockMovements(
  limit: number,
  offset: number,
): Promise<StockMovementItem[]> {
  return invokeCommand<StockMovementItem[]>('list_recent_stock_movements', { limit, offset });
}

export function recalculateProductForecast(
  productId: number,
  windowDays: number,
): Promise<ForecastSnapshot> {
  return invokeCommand<ForecastSnapshot>('recalculate_product_forecast', {
    productId,
    windowDays,
  });
}

export function recalculateAllForecasts(windowDays: number): Promise<number> {
  return invokeCommand<number>('recalculate_all_forecasts', { windowDays });
}

export function listRestockRecommendations(
  limit: number,
  offset: number,
): Promise<RestockRecommendation[]> {
  return invokeCommand<RestockRecommendation[]>('list_restock_recommendations', {
    limit,
    offset,
  });
}

export function listDeadStock(
  inactiveDays: number | null,
  limit: number,
  offset: number,
): Promise<DeadStockItem[]> {
  return invokeCommand<DeadStockItem[]>('list_dead_stock', {
    inactiveDays,
    limit,
    offset,
  });
}

export function importProductsCsv(
  fileName: string,
  csvContent: string,
): Promise<CsvImportSummary> {
  return invokeCommand<CsvImportSummary>('import_products_csv', {
    fileName,
    csvContent,
  });
}

export function exportInventoryValuationCsv(): Promise<string> {
  return invokeCommand<string>('export_inventory_valuation_csv');
}

export function exportStockMovementsCsv(): Promise<string> {
  return invokeCommand<string>('export_stock_movements_csv');
}

export function exportPurchaseOrderPdf(): Promise<string> {
  return invokeCommand<string>('export_purchase_order_pdf');
}

export function exportValuationPdf(): Promise<string> {
  return invokeCommand<string>('export_valuation_pdf');
}

export function seedDemoData(): Promise<DemoSeedSummary> {
  return invokeCommand<DemoSeedSummary>('seed_demo_data');
}

export function getDashboardCharts(trendDays: 14 | 30): Promise<DashboardCharts> {
  return invokeCommand<DashboardCharts>('get_dashboard_charts', { trendDays });
}
