//! Pure-Rust electronics circuit calculation engine covering all 5 MVP calculators:
//! 1. Voltage Divider & LED Current-Limiting Resistor
//! 2. RC / LC Filter & Resonance
//! 3. PCB Trace Width (IPC-2221)
//! 4. Op-Amp Gain & Resistor Calculator (with rail saturation check)
//! 5. E-Series Finder (see `e_series.rs`)

use std::f64::consts::PI;

use crate::calc::e_series::{ESeries, nearest_single};

/// Standard through-hole & SMD resistor power ratings (W).
pub const STANDARD_WATTAGES: &[(f64, &str)] = &[
    (0.0625, "1/16 W (0402)"),
    (0.1, "1/10 W (0603)"),
    (0.125, "1/8 W (0805)"),
    (0.25, "1/4 W (1206 / Axial)"),
    (0.5, "1/2 W"),
    (1.0, "1 W"),
    (2.0, "2 W"),
    (5.0, "5 W"),
    (10.0, "10 W"),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PowerRatingAdvice {
    pub dissipated_w: f64,
    pub recommended_w: f64,
    pub label: &'static str,
    /// Load utilization relative to recommended rating (<= 50% when standard rating fits).
    pub utilization_pct: f64,
}

/// Recommends the smallest standard resistor wattage with >= 2x safety margin (50% derating).
pub fn advise_resistor_power(dissipated_w: f64) -> PowerRatingAdvice {
    let p = dissipated_w.max(0.0);
    for &(rating, label) in STANDARD_WATTAGES {
        if rating >= p * 2.0 {
            return PowerRatingAdvice {
                dissipated_w: p,
                recommended_w: rating,
                label,
                utilization_pct: if rating > 0.0 { p / rating * 100.0 } else { 0.0 },
            };
        }
    }
    PowerRatingAdvice {
        dissipated_w: p,
        recommended_w: 10.0,
        label: "> 10 W (Power / Heatsink)",
        utilization_pct: p / 10.0 * 100.0,
    }
}

// ---------------------------------------------------------------------------
// 1A. Voltage Divider
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DividerSolveTarget {
    Vout,
    R2,
    R1,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DividerResult {
    pub vin: f64,
    pub vout: f64,
    pub r1: f64,
    pub r2: f64,
    pub ratio: f64,
    pub current_a: f64,
    pub p_r1_w: f64,
    pub p_r2_w: f64,
    pub p_total_w: f64,
    pub r_thevenin: f64,
    pub r1_advice: PowerRatingAdvice,
    pub r2_advice: PowerRatingAdvice,
}

pub fn calc_voltage_divider(
    solve: DividerSolveTarget,
    vin: f64,
    vout_in: f64,
    r1_in: f64,
    r2_in: f64,
) -> Result<DividerResult, String> {
    if !vin.is_finite() || vin == 0.0 {
        return Err("Vin must be a non-zero finite voltage".into());
    }

    let (r1, r2, vout) = match solve {
        DividerSolveTarget::Vout => {
            if !r1_in.is_finite() || !r2_in.is_finite() || r1_in < 0.0 || r2_in < 0.0 || r1_in + r2_in <= 0.0 {
                return Err("R1 and R2 must be non-negative with R1 + R2 > 0".into());
            }
            let vo = vin * r2_in / (r1_in + r2_in);
            (r1_in, r2_in, vo)
        }
        DividerSolveTarget::R2 => {
            if !r1_in.is_finite() || r1_in <= 0.0 {
                return Err("R1 must be positive".into());
            }
            if !vout_in.is_finite() || vout_in / vin <= 0.0 || vout_in / vin >= 1.0 {
                return Err("Vout must be strictly between 0 and Vin".into());
            }
            let r2 = r1_in * vout_in / (vin - vout_in);
            (r1_in, r2, vout_in)
        }
        DividerSolveTarget::R1 => {
            if !r2_in.is_finite() || r2_in <= 0.0 {
                return Err("R2 must be positive".into());
            }
            if !vout_in.is_finite() || vout_in / vin <= 0.0 || vout_in / vin >= 1.0 {
                return Err("Vout must be strictly between 0 and Vin".into());
            }
            let r1 = r2_in * (vin - vout_in) / vout_in;
            (r1, r2_in, vout_in)
        }
    };

    let current_a = vin / (r1 + r2);
    let p_r1_w = current_a * current_a * r1;
    let p_r2_w = current_a * current_a * r2;
    let p_total_w = p_r1_w + p_r2_w;
    let r_thevenin = if r1 + r2 > 0.0 { (r1 * r2) / (r1 + r2) } else { 0.0 };

    Ok(DividerResult {
        vin,
        vout,
        r1,
        r2,
        ratio: vout / vin,
        current_a,
        p_r1_w,
        p_r2_w,
        p_total_w,
        r_thevenin,
        r1_advice: advise_resistor_power(p_r1_w),
        r2_advice: advise_resistor_power(p_r2_w),
    })
}

// ---------------------------------------------------------------------------
// 1B. LED Current-Limiting Resistor
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedSolveTarget {
    Resistor,
    Current,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LedResult {
    pub vs: f64,
    pub vf_each: f64,
    pub led_count: u32,
    pub vf_total: f64,
    pub v_resistor: f64,
    pub current_a: f64,
    pub resistance_ohm: f64,
    pub p_resistor_w: f64,
    pub p_led_w: f64,
    pub p_total_w: f64,
    pub advice: PowerRatingAdvice,
    pub e24_resistor_ohm: f64,
    pub e24_actual_current_a: f64,
}

pub fn calc_led_resistor(
    solve: LedSolveTarget,
    vs: f64,
    vf_each: f64,
    led_count: u32,
    if_in: f64,
    r_in: f64,
) -> Result<LedResult, String> {
    if !vs.is_finite() || vs <= 0.0 {
        return Err("Supply voltage Vs must be positive".into());
    }
    if !vf_each.is_finite() || vf_each < 0.0 {
        return Err("LED Vf must be non-negative".into());
    }
    let count = led_count.max(1);
    let vf_total = vf_each * (count as f64);
    let v_resistor = vs - vf_total;
    if v_resistor <= 0.0 {
        return Err(format!(
            "Vs ({vs:.2}V) must exceed total Vf ({vf_total:.2}V = {count} × {vf_each:.2}V)"
        ));
    }

    let (resistance_ohm, current_a) = match solve {
        LedSolveTarget::Resistor => {
            if !if_in.is_finite() || if_in <= 0.0 {
                return Err("Forward current If must be positive".into());
            }
            (v_resistor / if_in, if_in)
        }
        LedSolveTarget::Current => {
            if !r_in.is_finite() || r_in <= 0.0 {
                return Err("Limiting resistor R must be positive".into());
            }
            (r_in, v_resistor / r_in)
        }
    };

    let p_resistor_w = v_resistor * current_a;
    let p_led_w = vf_total * current_a;
    let p_total_w = vs * current_a;
    let e24_resistor_ohm = nearest_single(resistance_ohm, ESeries::E24)
        .map(|(r, _)| r)
        .unwrap_or(resistance_ohm);
    let e24_actual_current_a = v_resistor / e24_resistor_ohm;

    Ok(LedResult {
        vs,
        vf_each,
        led_count: count,
        vf_total,
        v_resistor,
        current_a,
        resistance_ohm,
        p_resistor_w,
        p_led_w,
        p_total_w,
        advice: advise_resistor_power(p_resistor_w),
        e24_resistor_ohm,
        e24_actual_current_a,
    })
}

// ---------------------------------------------------------------------------
// 2. RC / LC Filter & Resonance
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterTopology {
    RcLowPass,
    RcHighPass,
    LcResonance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterSolveTarget {
    Frequency,
    ComponentA, // R for RC, L for LC
    ComponentB, // C for RC/LC
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FilterResult {
    pub topology: FilterTopology,
    pub freq_hz: f64,
    /// R (Ω) for RC modes, or L (H) for LC mode.
    pub comp_a: f64,
    /// C (F).
    pub comp_b: f64,
    /// Time constant τ = RC (seconds) for RC; None for LC.
    pub tau_s: Option<f64>,
    /// Characteristic impedance Z0 = sqrt(L/C) for LC; None for RC.
    pub z0_ohm: Option<f64>,
    /// Inductive reactance XL at eval_freq (LC only).
    pub xl_ohm: Option<f64>,
    /// Capacitive reactance XC at eval_freq.
    pub xc_ohm: f64,
    /// Frequency at which XL/XC are evaluated.
    pub eval_freq_hz: f64,
}

pub fn calc_filter(
    topology: FilterTopology,
    solve: FilterSolveTarget,
    comp_a_in: f64,
    comp_b_in: f64,
    freq_in: f64,
    eval_freq_opt: Option<f64>,
) -> Result<FilterResult, String> {
    match topology {
        FilterTopology::RcLowPass | FilterTopology::RcHighPass => {
            let (r, c, fc) = match solve {
                FilterSolveTarget::Frequency => {
                    if !comp_a_in.is_finite() || comp_a_in <= 0.0 || !comp_b_in.is_finite() || comp_b_in <= 0.0 {
                        return Err("R and C must be positive".into());
                    }
                    (comp_a_in, comp_b_in, 1.0 / (2.0 * PI * comp_a_in * comp_b_in))
                }
                FilterSolveTarget::ComponentA => {
                    if !freq_in.is_finite() || freq_in <= 0.0 || !comp_b_in.is_finite() || comp_b_in <= 0.0 {
                        return Err("Target fc and C must be positive".into());
                    }
                    let r = 1.0 / (2.0 * PI * freq_in * comp_b_in);
                    (r, comp_b_in, freq_in)
                }
                FilterSolveTarget::ComponentB => {
                    if !freq_in.is_finite() || freq_in <= 0.0 || !comp_a_in.is_finite() || comp_a_in <= 0.0 {
                        return Err("Target fc and R must be positive".into());
                    }
                    let c = 1.0 / (2.0 * PI * freq_in * comp_a_in);
                    (comp_a_in, c, freq_in)
                }
            };
            let eval_f = eval_freq_opt.filter(|f| f.is_finite() && *f > 0.0).unwrap_or(fc);
            let xc = 1.0 / (2.0 * PI * eval_f * c);
            Ok(FilterResult {
                topology,
                freq_hz: fc,
                comp_a: r,
                comp_b: c,
                tau_s: Some(r * c),
                z0_ohm: None,
                xl_ohm: None,
                xc_ohm: xc,
                eval_freq_hz: eval_f,
            })
        }
        FilterTopology::LcResonance => {
            let (l, c, f0) = match solve {
                FilterSolveTarget::Frequency => {
                    if !comp_a_in.is_finite() || comp_a_in <= 0.0 || !comp_b_in.is_finite() || comp_b_in <= 0.0 {
                        return Err("L and C must be positive".into());
                    }
                    let f0 = 1.0 / (2.0 * PI * (comp_a_in * comp_b_in).sqrt());
                    (comp_a_in, comp_b_in, f0)
                }
                FilterSolveTarget::ComponentA => {
                    if !freq_in.is_finite() || freq_in <= 0.0 || !comp_b_in.is_finite() || comp_b_in <= 0.0 {
                        return Err("Target f0 and C must be positive".into());
                    }
                    let w = 2.0 * PI * freq_in;
                    let l = 1.0 / (w * w * comp_b_in);
                    (l, comp_b_in, freq_in)
                }
                FilterSolveTarget::ComponentB => {
                    if !freq_in.is_finite() || freq_in <= 0.0 || !comp_a_in.is_finite() || comp_a_in <= 0.0 {
                        return Err("Target f0 and L must be positive".into());
                    }
                    let w = 2.0 * PI * freq_in;
                    let c = 1.0 / (w * w * comp_a_in);
                    (comp_a_in, c, freq_in)
                }
            };
            let eval_f = eval_freq_opt.filter(|f| f.is_finite() && *f > 0.0).unwrap_or(f0);
            let xl = 2.0 * PI * eval_f * l;
            let xc = 1.0 / (2.0 * PI * eval_f * c);
            Ok(FilterResult {
                topology,
                freq_hz: f0,
                comp_a: l,
                comp_b: c,
                tau_s: None,
                z0_ohm: Some((l / c).sqrt()),
                xl_ohm: Some(xl),
                xc_ohm: xc,
                eval_freq_hz: eval_f,
            })
        }
    }
}

// ---------------------------------------------------------------------------
// 3. PCB Trace Width (IPC-2221)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PcbLayer {
    External,
    Internal,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TraceWidthResult {
    pub layer: PcbLayer,
    pub current_a: f64,
    pub temp_rise_c: f64,
    pub ambient_c: f64,
    pub copper_oz: f64,
    pub thickness_um: f64,
    pub length_mm: f64,
    pub area_mil2: f64,
    pub width_mil: f64,
    pub width_mm: f64,
    pub resistance_ohm: f64,
    pub voltage_drop_v: f64,
    pub power_loss_w: f64,
}

pub fn calc_pcb_trace_width(
    layer: PcbLayer,
    current_a: f64,
    temp_rise_c: f64,
    copper_oz: f64,
    length_mm: f64,
    ambient_c: f64,
) -> Result<TraceWidthResult, String> {
    if !current_a.is_finite() || current_a <= 0.0 {
        return Err("Current I must be positive".into());
    }
    if !temp_rise_c.is_finite() || temp_rise_c <= 0.0 {
        return Err("Temperature rise ΔT must be positive".into());
    }
    if !copper_oz.is_finite() || copper_oz <= 0.0 {
        return Err("Copper weight (oz) must be positive".into());
    }
    if !length_mm.is_finite() || length_mm <= 0.0 {
        return Err("Trace length must be positive".into());
    }
    if !ambient_c.is_finite() {
        return Err("Ambient temperature must be finite".into());
    }

    // IPC-2221 constants
    let (k, b, c) = match layer {
        PcbLayer::External => (0.048_f64, 0.44_f64, 0.725_f64),
        PcbLayer::Internal => (0.024_f64, 0.44_f64, 0.725_f64),
    };

    let area_mil2 = (current_a / (k * temp_rise_c.powf(b))).powf(1.0 / c);
    let thickness_mil = copper_oz * 1.378; // 1 oz/ft^2 ≈ 35 µm ≈ 1.378 mil
    let thickness_um = copper_oz * 35.0;
    let width_mil = area_mil2 / thickness_mil;
    let width_mm = width_mil * 0.0254;

    // Copper resistivity with temperature coefficient α = 0.00393 /°C at 20°C
    let t_op = ambient_c + temp_rise_c;
    let rho = 1.68e-8 * (1.0 + 0.00393 * (t_op - 20.0));
    let area_m2 = area_mil2 * (0.0254e-3 * 0.0254e-3);
    let resistance_ohm = rho * (length_mm * 1e-3) / area_m2;
    let voltage_drop_v = current_a * resistance_ohm;
    let power_loss_w = current_a * current_a * resistance_ohm;

    Ok(TraceWidthResult {
        layer,
        current_a,
        temp_rise_c,
        ambient_c,
        copper_oz,
        thickness_um,
        length_mm,
        area_mil2,
        width_mil,
        width_mm,
        resistance_ohm,
        voltage_drop_v,
        power_loss_w,
    })
}

// ---------------------------------------------------------------------------
// 4. Op-Amp Gain & Resistor Calculator
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpAmpTopology {
    NonInverting,
    Inverting,
    Differential,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpAmpSolveTarget {
    Gain,
    Rf,
    Rin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaturationState {
    Normal,
    ClippedHigh,
    ClippedLow,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpAmpResult {
    pub topology: OpAmpTopology,
    pub rin: f64,
    pub rf: f64,
    pub gain: f64,
    pub gain_db: f64,
    pub rf_over_rin: f64,
    pub vin: f64,
    pub vcc: f64,
    pub vee: f64,
    pub vout_ideal: f64,
    pub vout_clamped: f64,
    pub saturation: SaturationState,
    pub rail_headroom_v: f64,
}

#[allow(clippy::too_many_arguments)]
pub fn calc_opamp(
    topology: OpAmpTopology,
    solve: OpAmpSolveTarget,
    rin_in: f64,
    rf_in: f64,
    gain_in: f64,
    vin: f64,
    vcc: f64,
    vee: f64,
) -> Result<OpAmpResult, String> {
    if !vin.is_finite() || !vcc.is_finite() || !vee.is_finite() {
        return Err("Voltages must be finite".into());
    }
    if vcc <= vee {
        return Err("Positive supply V+ must be greater than negative supply V-".into());
    }

    let (rin, rf, gain) = match (topology, solve) {
        (OpAmpTopology::NonInverting, OpAmpSolveTarget::Gain) => {
            if !rin_in.is_finite() || rin_in <= 0.0 || !rf_in.is_finite() || rf_in < 0.0 {
                return Err("Rin must be positive and Rf non-negative".into());
            }
            (rin_in, rf_in, 1.0 + rf_in / rin_in)
        }
        (OpAmpTopology::NonInverting, OpAmpSolveTarget::Rf) => {
            if !rin_in.is_finite() || rin_in <= 0.0 {
                return Err("Rin must be positive".into());
            }
            if !gain_in.is_finite() || gain_in < 1.0 {
                return Err("Non-inverting gain must be >= 1".into());
            }
            (rin_in, rin_in * (gain_in - 1.0), gain_in)
        }
        (OpAmpTopology::NonInverting, OpAmpSolveTarget::Rin) => {
            if !rf_in.is_finite() || rf_in <= 0.0 {
                return Err("Rf must be positive".into());
            }
            if !gain_in.is_finite() || gain_in <= 1.0 {
                return Err("Non-inverting gain must be > 1 to solve Rin".into());
            }
            (rf_in / (gain_in - 1.0), rf_in, gain_in)
        }
        (OpAmpTopology::Inverting, OpAmpSolveTarget::Gain) => {
            if !rin_in.is_finite() || rin_in <= 0.0 || !rf_in.is_finite() || rf_in <= 0.0 {
                return Err("Rin and Rf must be positive".into());
            }
            (rin_in, rf_in, -(rf_in / rin_in))
        }
        (OpAmpTopology::Inverting, OpAmpSolveTarget::Rf) => {
            if !rin_in.is_finite() || rin_in <= 0.0 {
                return Err("Rin must be positive".into());
            }
            let mag = gain_in.abs();
            if !mag.is_finite() || mag <= 0.0 {
                return Err("Inverting gain magnitude must be non-zero".into());
            }
            (rin_in, rin_in * mag, -mag)
        }
        (OpAmpTopology::Inverting, OpAmpSolveTarget::Rin) => {
            if !rf_in.is_finite() || rf_in <= 0.0 {
                return Err("Rf must be positive".into());
            }
            let mag = gain_in.abs();
            if !mag.is_finite() || mag <= 0.0 {
                return Err("Inverting gain magnitude must be non-zero".into());
            }
            (rf_in / mag, rf_in, -mag)
        }
        (OpAmpTopology::Differential, OpAmpSolveTarget::Gain) => {
            if !rin_in.is_finite() || rin_in <= 0.0 || !rf_in.is_finite() || rf_in <= 0.0 {
                return Err("Rin and Rf must be positive".into());
            }
            (rin_in, rf_in, rf_in / rin_in)
        }
        (OpAmpTopology::Differential, OpAmpSolveTarget::Rf) => {
            if !rin_in.is_finite() || rin_in <= 0.0 {
                return Err("Rin must be positive".into());
            }
            if !gain_in.is_finite() || gain_in <= 0.0 {
                return Err("Differential gain must be positive".into());
            }
            (rin_in, rin_in * gain_in, gain_in)
        }
        (OpAmpTopology::Differential, OpAmpSolveTarget::Rin) => {
            if !rf_in.is_finite() || rf_in <= 0.0 {
                return Err("Rf must be positive".into());
            }
            if !gain_in.is_finite() || gain_in <= 0.0 {
                return Err("Differential gain must be positive".into());
            }
            (rf_in / gain_in, rf_in, gain_in)
        }
    };

    let gain_db = 20.0 * gain.abs().max(1e-12).log10();
    let vout_ideal = gain * vin;
    let (vout_clamped, saturation) = if vout_ideal > vcc {
        (vcc, SaturationState::ClippedHigh)
    } else if vout_ideal < vee {
        (vee, SaturationState::ClippedLow)
    } else {
        (vout_ideal, SaturationState::Normal)
    };
    let rail_headroom_v = (vcc - vout_ideal).min(vout_ideal - vee);

    Ok(OpAmpResult {
        topology,
        rin,
        rf,
        gain,
        gain_db,
        rf_over_rin: rf / rin,
        vin,
        vcc,
        vee,
        vout_ideal,
        vout_clamped,
        saturation,
        rail_headroom_v,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voltage_divider_forward_and_reverse() {
        let fwd = calc_voltage_divider(DividerSolveTarget::Vout, 5.0, 0.0, 10_000.0, 20_000.0).unwrap();
        assert!((fwd.vout - 3.333_333).abs() < 1e-4);
        assert!((fwd.current_a - 5.0 / 30_000.0).abs() < 1e-9);
        assert!(fwd.r1_advice.recommended_w >= fwd.p_r1_w * 2.0);

        let rev_r2 = calc_voltage_divider(DividerSolveTarget::R2, 5.0, 3.3, 10_000.0, 0.0).unwrap();
        assert!((rev_r2.r2 - 19_411.764).abs() < 0.05);

        let rev_r1 = calc_voltage_divider(DividerSolveTarget::R1, 12.0, 3.3, 0.0, 10_000.0).unwrap();
        assert!((rev_r1.r1 - 26_363.636).abs() < 0.05);
    }

    #[test]
    fn led_resistor_forward_and_reverse() {
        let res = calc_led_resistor(LedSolveTarget::Resistor, 5.0, 2.0, 1, 0.015, 0.0).unwrap();
        assert!((res.resistance_ohm - 200.0).abs() < 1e-6);
        assert!((res.p_resistor_w - 0.045).abs() < 1e-6);
        assert!((res.e24_resistor_ohm - 200.0).abs() < 1e-6);

        let rev = calc_led_resistor(LedSolveTarget::Current, 5.0, 2.0, 1, 0.0, 300.0).unwrap();
        assert!((rev.current_a - 0.01).abs() < 1e-9);

        // Vs <= Vf_total should error
        assert!(calc_led_resistor(LedSolveTarget::Resistor, 3.3, 2.0, 2, 0.01, 0.0).is_err());
    }

    #[test]
    fn rc_and_lc_filters_forward_and_reverse() {
        // 1kΩ + 100nF => fc ≈ 1591.55 Hz, tau = 100µs
        let rc = calc_filter(
            FilterTopology::RcLowPass,
            FilterSolveTarget::Frequency,
            1_000.0,
            100e-9,
            0.0,
            None,
        )
        .unwrap();
        assert!((rc.freq_hz - 1591.5494).abs() < 0.01);
        assert!((rc.tau_s.unwrap() - 100e-6).abs() < 1e-12);

        // Reverse R for 1kHz with 100nF => 1591.55 Ω
        let rc_r = calc_filter(
            FilterTopology::RcHighPass,
            FilterSolveTarget::ComponentA,
            0.0,
            100e-9,
            1000.0,
            None,
        )
        .unwrap();
        assert!((rc_r.comp_a - 1591.5494).abs() < 0.05);

        // LC: 10µH + 100nF => f0 ≈ 159.155 kHz, Z0 = 10Ω, XL == XC at f0
        let lc = calc_filter(
            FilterTopology::LcResonance,
            FilterSolveTarget::Frequency,
            10e-6,
            100e-9,
            0.0,
            None,
        )
        .unwrap();
        assert!((lc.freq_hz - 159_154.94).abs() < 1.0);
        assert!((lc.z0_ohm.unwrap() - 10.0).abs() < 1e-6);
        assert!((lc.xl_ohm.unwrap() - lc.xc_ohm).abs() < 1e-6);
    }

    #[test]
    fn ipc2221_trace_width_matches_standard() {
        // 1A, dT=10°C, 1oz external => ~0.30 mm (~11.8 mil)
        let ext = calc_pcb_trace_width(PcbLayer::External, 1.0, 10.0, 1.0, 50.0, 25.0).unwrap();
        assert!((ext.width_mm - 0.300).abs() < 0.01, "got {}", ext.width_mm);
        assert!(ext.resistance_ohm > 0.0 && ext.voltage_drop_v > 0.0 && ext.power_loss_w > 0.0);

        // Internal layer requires wider trace than external for same current
        let int = calc_pcb_trace_width(PcbLayer::Internal, 1.0, 10.0, 1.0, 50.0, 25.0).unwrap();
        assert!(int.width_mm > ext.width_mm * 2.0);
    }

    #[test]
    fn opamp_gain_and_saturation_check() {
        // Non-inverting: Rin=10k, Rf=90k => Gain = 10, Vin=0.3V => Vout=3.0V (Normal for 0..5V)
        let ok = calc_opamp(
            OpAmpTopology::NonInverting,
            OpAmpSolveTarget::Gain,
            10_000.0,
            90_000.0,
            0.0,
            0.3,
            5.0,
            0.0,
        )
        .unwrap();
        assert!((ok.gain - 10.0).abs() < 1e-9);
        assert_eq!(ok.saturation, SaturationState::Normal);

        // Saturated high: Vin=0.8V => Vout_ideal=8V > 5V
        let clip_hi = calc_opamp(
            OpAmpTopology::NonInverting,
            OpAmpSolveTarget::Gain,
            10_000.0,
            90_000.0,
            0.0,
            0.8,
            5.0,
            0.0,
        )
        .unwrap();
        assert_eq!(clip_hi.saturation, SaturationState::ClippedHigh);
        assert!((clip_hi.vout_clamped - 5.0).abs() < 1e-9);

        // Inverting on single supply (0..5V) with positive Vin clips low
        let clip_lo = calc_opamp(
            OpAmpTopology::Inverting,
            OpAmpSolveTarget::Rf,
            10_000.0,
            0.0,
            -5.0,
            0.5,
            5.0,
            0.0,
        )
        .unwrap();
        assert!((clip_lo.rf - 50_000.0).abs() < 1e-6);
        assert_eq!(clip_lo.saturation, SaturationState::ClippedLow);
        assert!((clip_lo.vout_clamped - 0.0).abs() < 1e-9);
    }
}
