//! Built-in sample KiCad 10 BOM CSV for zero-learning 3-second onboarding.

use std::fs;
use std::path::PathBuf;

use crate::app_meta::APP_NAME;

pub const SAMPLE_KICAD_BOM_CSV: &str = "\
\"Reference\",\"Value\",\"Footprint\",\"Qty\",\"LCSC Part #\",\"MPN\"
\"R1, R2, R3, R4\",\"10k\",\"Resistor_SMD:R_0603_1608Metric\",\"4\",\"C25804\",\"0603WAF1002T5E\"
\"R5, R6\",\"4.7k\",\"Resistor_SMD:R_0603_1608Metric\",\"2\",\"\",\"\"
\"R7\",\"330\",\"Resistor_SMD:R_0603_1608Metric\",\"1\",\"C23138\",\"\"
\"C1, C2, C3, C4, C5\",\"100nF\",\"Capacitor_SMD:C_0603_1608Metric\",\"5\",\"C14663\",\"\"
\"C6, C7, C8, C9\",\"10uF\",\"Capacitor_SMD:C_0805_2012Metric\",\"4\",\"C15850\",\"\"
\"U1\",\"AMS1117-3.3\",\"Package_TO_SOT_SMD:SOT-223-3_TabPin2\",\"1\",\"C6186\",\"AMS1117-3.3\"
\"D1\",\"LED_Green\",\"LED_SMD:LED_0603_1608Metric\",\"1\",\"C72043\",\"\"
\"J1\",\"USB_C_Receptacle_USB2.0\",\"Connector_USB:USB_C_Receptacle_HRO_TYPE-C-31-M-12\",\"2\",\"C165948\",\"TYPE-C-31-M-12\"
\"U2\",\"ESP32-C3-MINI-1\",\"RF_Module:ESP32-C3-MINI-1\",\"1\",\"\",\"ESP32-C3-MINI-1-N4\"
\"SW1, SW2\",\"SW_Push_4.5x4.5\",\"Button_Switch_SMD:SW_SPST_CK_RS282G05A3\",\"2\",\"\",\"\"
";

/// Writes `%TEMP%\CircuitBench\sample-kicad-bom.csv` and returns its path.
pub fn write_sample_bom_file() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(APP_NAME);
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create sample dir '{}': {e}", dir.display()))?;
    let path = dir.join("sample-kicad-bom.csv");
    fs::write(&path, SAMPLE_KICAD_BOM_CSV.as_bytes())
        .map_err(|e| format!("Failed to write sample BOM '{}': {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_sample_bom_file() {
        let path = write_sample_bom_file().unwrap();
        assert!(path.is_file());
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("ESP32-C3-MINI-1"));
        assert!(text.contains("C25804"));
    }
}
