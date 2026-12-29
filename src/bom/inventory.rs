//! Local parts inventory & unit price database persisted as UTF-8 JSON under `%APPDATA%\CircuitBench\`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::app_meta::APP_DATA_DIR_NAME;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InventoryPart {
    pub id: u64,
    pub name: String,
    pub value: String,
    pub footprint: String,
    pub stock_qty: u32,
    pub unit_price_jpy: Option<f64>,
    pub unit_price_usd: Option<f64>,
    pub akizuki_code: String,
    pub lcsc_part: String,
    pub mpn: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InventoryDb {
    pub next_id: u64,
    pub parts: Vec<InventoryPart>,
}

impl Default for InventoryDb {
    fn default() -> Self {
        starter_inventory()
    }
}

impl InventoryDb {
    pub fn add_part(&mut self, mut part: InventoryPart) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        part.id = id;
        self.parts.push(part);
        id
    }

    pub fn update_part(&mut self, updated: InventoryPart) -> bool {
        if let Some(slot) = self.parts.iter_mut().find(|p| p.id == updated.id) {
            *slot = updated;
            true
        } else {
            false
        }
    }

    pub fn delete_part(&mut self, id: u64) -> bool {
        let before = self.parts.len();
        self.parts.retain(|p| p.id != id);
        self.parts.len() != before
    }

    pub fn adjust_stock(&mut self, id: u64, delta: i32) -> Option<u32> {
        let part = self.parts.iter_mut().find(|p| p.id == id)?;
        let next = (part.stock_qty as i64 + delta as i64).clamp(0, u32::MAX as i64) as u32;
        part.stock_qty = next;
        Some(next)
    }

    pub fn filter_indices(&self, query: &str) -> Vec<usize> {
        let tokens: Vec<String> = query
            .split_whitespace()
            .map(str::to_lowercase)
            .filter(|s| !s.is_empty())
            .collect();
        if tokens.is_empty() {
            return (0..self.parts.len()).collect();
        }
        self.parts
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                let hay = format!(
                    "{} {} {} {} {} {} {}",
                    p.name, p.value, p.footprint, p.akizuki_code, p.lcsc_part, p.mpn, p.notes
                )
                .to_lowercase();
                tokens.iter().all(|tok| hay.contains(tok.as_str()))
            })
            .map(|(i, _)| i)
            .collect()
    }
}

/// Returns `%APPDATA%\CircuitBench\inventory.json` (honors `APPDATA` override for isolated QA).
pub fn inventory_file_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)?;
    Some(base.join(APP_DATA_DIR_NAME).join("inventory.json"))
}

pub fn load_inventory_from(path: &Path) -> InventoryDb {
    let Ok(raw) = fs::read_to_string(path) else {
        return starter_inventory();
    };
    let clean = raw.trim_start_matches('\u{feff}');
    match serde_json::from_str::<InventoryDb>(clean) {
        Ok(mut db) => {
            let max_id = db.parts.iter().map(|p| p.id).max().unwrap_or(0);
            if db.next_id <= max_id {
                db.next_id = max_id + 1;
            }
            db
        }
        Err(_) => starter_inventory(),
    }
}

pub fn save_inventory_to(path: &Path, db: &InventoryDb) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory '{}': {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(db)
        .map_err(|e| format!("Failed to serialize inventory DB: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json.as_bytes())
        .map_err(|e| format!("Failed to write temp inventory DB '{}': {e}", tmp.display()))?;
    if let Err(rename_err) = fs::rename(&tmp, path) {
        // On Windows rename can fail if target is temporarily locked; fallback to direct write.
        let _ = fs::remove_file(&tmp);
        fs::write(path, json.as_bytes()).map_err(|e| {
            format!(
                "Failed to save inventory DB '{}' (rename: {rename_err}, fallback: {e})",
                path.display()
            )
        })?;
    }
    Ok(())
}

pub fn load_inventory() -> InventoryDb {
    inventory_file_path()
        .map(|p| load_inventory_from(&p))
        .unwrap_or_else(starter_inventory)
}

pub fn save_inventory(db: &InventoryDb) -> Result<(), String> {
    let path = inventory_file_path()
        .ok_or_else(|| "APPDATA environment variable is not set".to_string())?;
    save_inventory_to(&path, db)
}

/// Realistic starter electronics bench inventory for immediate out-of-the-box BOM matching.
pub fn starter_inventory() -> InventoryDb {
    let parts = vec![
        InventoryPart {
            id: 1,
            name: "Chip Resistor 10kΩ 1%".into(),
            value: "10k".into(),
            footprint: "0603".into(),
            stock_qty: 120,
            unit_price_jpy: Some(2.0),
            unit_price_usd: Some(0.004),
            akizuki_code: "116398".into(),
            lcsc_part: "C25804".into(),
            mpn: "0603WAF1002T5E".into(),
            notes: "Basic JLCPCB".into(),
        },
        InventoryPart {
            id: 2,
            name: "Chip Resistor 4.7kΩ 1%".into(),
            value: "4.7k".into(),
            footprint: "0603".into(),
            stock_qty: 80,
            unit_price_jpy: Some(2.0),
            unit_price_usd: Some(0.004),
            akizuki_code: "116390".into(),
            lcsc_part: "C23162".into(),
            mpn: "0603WAF4701T5E".into(),
            notes: "I2C pull-up".into(),
        },
        InventoryPart {
            id: 3,
            name: "Chip Resistor 330Ω 1%".into(),
            value: "330".into(),
            footprint: "0603".into(),
            stock_qty: 50,
            unit_price_jpy: Some(2.0),
            unit_price_usd: Some(0.004),
            akizuki_code: "116368".into(),
            lcsc_part: "C23138".into(),
            mpn: "0603WAF3300T5E".into(),
            notes: "LED limiter".into(),
        },
        InventoryPart {
            id: 4,
            name: "MLCC Capacitor 100nF 50V X7R".into(),
            value: "100nF".into(),
            footprint: "0603".into(),
            stock_qty: 200,
            unit_price_jpy: Some(5.0),
            unit_price_usd: Some(0.008),
            akizuki_code: "114998".into(),
            lcsc_part: "C14663".into(),
            mpn: "CC0603KRX7R9BB104".into(),
            notes: "Decoupling Basic".into(),
        },
        InventoryPart {
            id: 5,
            name: "MLCC Capacitor 10uF 16V X5R".into(),
            value: "10uF".into(),
            footprint: "0805".into(),
            stock_qty: 3,
            unit_price_jpy: Some(15.0),
            unit_price_usd: Some(0.025),
            akizuki_code: "114987".into(),
            lcsc_part: "C15850".into(),
            mpn: "CL21A106KOQNNNE".into(),
            notes: "Low stock sample".into(),
        },
        InventoryPart {
            id: 6,
            name: "LDO Regulator AMS1117-3.3".into(),
            value: "AMS1117-3.3".into(),
            footprint: "SOT-223".into(),
            stock_qty: 2,
            unit_price_jpy: Some(40.0),
            unit_price_usd: Some(0.09),
            akizuki_code: "115679".into(),
            lcsc_part: "C6186".into(),
            mpn: "AMS1117-3.3".into(),
            notes: "3.3V 1A LDO".into(),
        },
        InventoryPart {
            id: 7,
            name: "Green SMD LED 0603".into(),
            value: "LED_Green".into(),
            footprint: "0603".into(),
            stock_qty: 40,
            unit_price_jpy: Some(10.0),
            unit_price_usd: Some(0.018),
            akizuki_code: "112583".into(),
            lcsc_part: "C72043".into(),
            mpn: "19-217/GHC-YR1S2/3T".into(),
            notes: "Power indicator".into(),
        },
        InventoryPart {
            id: 8,
            name: "USB-C 16-Pin Receptacle".into(),
            value: "USB_C_Receptacle_USB2.0".into(),
            footprint: "USB_C_Receptacle_HRO_TYPE-C-31-M-12".into(),
            stock_qty: 1,
            unit_price_jpy: Some(120.0),
            unit_price_usd: Some(0.32),
            akizuki_code: "115426".into(),
            lcsc_part: "C165948".into(),
            mpn: "TYPE-C-31-M-12".into(),
            notes: "Power + USB2.0".into(),
        },
    ];
    InventoryDb {
        next_id: 9,
        parts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_inventory_json_with_bom() {
        let dir = std::env::temp_dir().join(format!(
            "circuitbench_inv_test_{}",
            std::process::id()
        ));
        let path = dir.join("inventory.json");
        let _ = fs::remove_dir_all(&dir);

        let mut db = starter_inventory();
        let added_id = db.add_part(InventoryPart {
            id: 0,
            name: "Test Inductor".into(),
            value: "10uH".into(),
            footprint: "0805".into(),
            stock_qty: 15,
            unit_price_jpy: Some(30.0),
            unit_price_usd: Some(0.12),
            akizuki_code: "110001".into(),
            lcsc_part: "C1046".into(),
            mpn: "LQH32CN100K23".into(),
            notes: "Test".into(),
        });
        assert!(added_id >= 9);
        save_inventory_to(&path, &db).unwrap();

        // Prepend UTF-8 BOM and ensure loader handles it gracefully.
        let content = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("\u{feff}{content}")).unwrap();

        let loaded = load_inventory_from(&path);
        assert_eq!(loaded.parts.len(), db.parts.len());
        assert_eq!(loaded.parts.last().unwrap().lcsc_part, "C1046");

        let _ = fs::remove_dir_all(&dir);
    }
}
