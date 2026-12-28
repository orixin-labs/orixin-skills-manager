use crate::models::inventory::InventorySnapshot;
use crate::services::scanner;

#[tauri::command]
pub fn scan_inventory() -> Result<InventorySnapshot, String> {
    scanner::scan_inventory()
}
