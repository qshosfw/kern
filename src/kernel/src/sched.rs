//! Microkernel Priority Classes.

/// Scheduling Priority Band.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    /// Background telemetry, housekeeping, diagnostics
    Idle = 0,
    /// User interface and rendering tasks
    Ui = 1,
    /// Radio state machine, squelch, tone detection
    Radio = 2,
    /// Packet capture, high-speed audio, DSP buffers
    Capture = 3,
    /// Emergency power cutoff, thermal/battery safety
    Safety = 4,
}

impl Priority {
    /// Convert a raw byte priority value back into a `Priority` variant.
    #[inline(always)]
    pub const fn from_u8(val: u8) -> Option<Self> {
        if val <= 4 {
            Some(unsafe { core::mem::transmute::<u8, Self>(val) })
        } else {
            None
        }
    }
}

/// Zero-allocation cooperative event-loop WCET & WFI residency telemetry
/// (Blueprint Rev 2 §F/§G.3 & Overhaul Plan §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(C, align(4))]
pub struct LoopTelemetry {
    /// Worst-case observed execution slice (µs) per `Priority` class (`Idle..=Safety`).
    pub max_slice_us: [u16; 5],
    /// Worst-case observed IRQ-masked critical section (µs).
    pub irq_off_max_us: u16,
    /// Number of cooperative slices that exceeded their configured WCET budget.
    pub deadline_misses: u16,
    /// Cumulative time spent in active thread execution (µs).
    pub active_us: u32,
    /// Cumulative time spent sleeping in `WFI` (µs).
    pub wfi_sleep_us: u32,
}

impl LoopTelemetry {
    pub const fn new() -> Self {
        Self {
            max_slice_us: [0; 5],
            irq_off_max_us: 0,
            deadline_misses: 0,
            active_us: 0,
            wfi_sleep_us: 0,
        }
    }

    /// Record a completed cooperative slice for `prio` against `budget_us` (`0` = unbounded).
    #[inline]
    pub fn record_slice(&mut self, prio: Priority, elapsed_us: u16, budget_us: u16) {
        let idx = prio as usize;
        if elapsed_us > self.max_slice_us[idx] {
            self.max_slice_us[idx] = elapsed_us;
        }
        if budget_us > 0 && elapsed_us > budget_us {
            self.deadline_misses = self.deadline_misses.saturating_add(1);
        }
        self.active_us = self.active_us.saturating_add(elapsed_us as u32);
    }

    /// Record an IRQ-disabled critical section duration (µs).
    #[inline(always)]
    pub fn record_irq_off(&mut self, elapsed_us: u16) {
        if elapsed_us > self.irq_off_max_us {
            self.irq_off_max_us = elapsed_us;
        }
    }

    /// Record time spent asleep in `WFI` (µs).
    #[inline(always)]
    pub fn record_wfi(&mut self, sleep_us: u32) {
        self.wfi_sleep_us = self.wfi_sleep_us.saturating_add(sleep_us);
    }

    /// Compute `WFI` sleep residency in permille (`0..=1000`, where `950` = `95.0%`).
    pub fn wfi_residency_permille(&self) -> u16 {
        let total = self.active_us.saturating_add(self.wfi_sleep_us);
        if total == 0 {
            return 0;
        }
        (((self.wfi_sleep_us as u64) * 1000) / (total as u64)).min(1000) as u16
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

/// Wrap-safe tickless deadline tracker for cooperative periodic timers (Overhaul Plan §3 C1).
#[derive(Debug, Clone, Copy)]
pub struct TicklessDeadlines<const N: usize = 6> {
    due_ms: [u32; N],
    armed_mask: u32,
}

impl<const N: usize> Default for TicklessDeadlines<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> TicklessDeadlines<N> {
    pub const fn new() -> Self {
        Self {
            due_ms: [0; N],
            armed_mask: 0,
        }
    }

    /// Arm timer `slot` to fire at `now_ms.wrapping_add(delay_ms)`.
    #[inline]
    pub fn arm(&mut self, slot: usize, now_ms: u32, delay_ms: u32) {
        if slot < N && slot < 32 {
            self.due_ms[slot] = now_ms.wrapping_add(delay_ms);
            self.armed_mask |= 1u32 << slot;
        }
    }

    /// Disarm timer `slot` (e.g. keypad scanner suspended while EXTI wake is armed).
    #[inline]
    pub fn disarm(&mut self, slot: usize) {
        if slot < N && slot < 32 {
            self.armed_mask &= !(1u32 << slot);
        }
    }

    /// Returns `true` if `slot` is armed and due at `now_ms` (wrap-safe).
    #[inline]
    pub const fn is_due(&self, slot: usize, now_ms: u32) -> bool {
        if slot >= N || slot >= 32 || (self.armed_mask & (1u32 << slot)) == 0 {
            return false;
        }
        (now_ms.wrapping_sub(self.due_ms[slot]) as i32) >= 0
    }

    /// Compute milliseconds until the earliest armed deadline (`0` if any timer is already due,
    /// `max_sleep_ms` if no timers are armed).
    pub const fn next_wakeup_ms(&self, now_ms: u32, max_sleep_ms: u32) -> u32 {
        let mut best = max_sleep_ms;
        let mut i = 0usize;
        while i < N && i < 32 {
            if (self.armed_mask & (1u32 << i)) != 0 {
                let rem = self.due_ms[i].wrapping_sub(now_ms) as i32;
                if rem <= 0 {
                    return 0;
                }
                if (rem as u32) < best {
                    best = rem as u32;
                }
            }
            i += 1;
        }
        best
    }
}

/// Target MCU power state selected by [`PowerGovernor`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerTarget {
    /// Full-speed PLL clock (e.g. 48 MHz) for UI rendering, USB, audio, or active TX.
    ActiveHigh,
    /// Scaled-down core clock (e.g. 16–24 MHz HSI) for light RX monitoring / housekeeping.
    ActiveLow,
    /// Core halted via `WFI` with SysTick/peripherals active (sub-ms wake).
    SleepWfi,
    /// Deep `STOP` mode with low-power regulator (`LPR=1`), waking on EXTI/LPTIM after `wake_ms`.
    DeepStop { wake_ms: u32 },
}

/// Bitmask of active hardware/software wake locks preventing lower power states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WakeLocks(pub u16);

impl WakeLocks {
    pub const NONE: Self = Self(0);
    pub const TX_ACTIVE: u16 = 1 << 0;
    pub const RX_AUDIO: u16 = 1 << 1;
    pub const UI_ANIM: u16 = 1 << 2;
    pub const DMA_BUSY: u16 = 1 << 3;
    pub const USB_CDC: u16 = 1 << 4;
    pub const KEYPAD_ACTIVE: u16 = 1 << 5;
    pub const BACKLIGHT_SW_PWM: u16 = 1 << 6;
    pub const SERIAL_WIRE: u16 = 1 << 7;

    /// Any lock that requires full-speed PLL clock (`ActiveHigh`).
    pub const HIGH_CLOCK_MASK: u16 =
        Self::TX_ACTIVE | Self::UI_ANIM | Self::DMA_BUSY | Self::USB_CDC | Self::SERIAL_WIRE;

    /// Any lock that forbids entering `DeepStop` (may still use `SleepWfi` or `ActiveLow`).
    pub const NO_STOP_MASK: u16 =
        Self::HIGH_CLOCK_MASK | Self::RX_AUDIO | Self::KEYPAD_ACTIVE | Self::BACKLIGHT_SW_PWM;

    #[inline]
    pub const fn acquire(&mut self, bits: u16) {
        self.0 |= bits;
    }

    #[inline]
    pub const fn release(&mut self, bits: u16) {
        self.0 &= !bits;
    }

    #[inline]
    pub const fn any(&self, bits: u16) -> bool {
        (self.0 & bits) != 0
    }
}

/// Dynamic MCU clock & sleep governor with anti-thrashing hold-off hysteresis and
/// live power-state residency accounting.
///
/// Sits above hardware-specific `PWR`/`RCC` drivers (`py32_hal::pwr`) and fuses
/// [`TicklessDeadlines`] + [`WakeLocks`] into a deterministic [`PowerTarget`].
#[derive(Debug, Clone, Copy)]
pub struct PowerGovernor {
    /// Minimum idle duration (ms) before dropping from `ActiveHigh` to `ActiveLow`.
    pub low_clock_holdoff_ms: u16,
    /// Minimum idle duration (ms) before permitting `DeepStop`.
    pub stop_holdoff_ms: u16,
    /// Minimum next-wakeup horizon (ms) required to make `DeepStop` worthwhile.
    pub min_stop_window_ms: u16,
    last_busy_ms: u32,
    /// Cumulative residency time (ms) in each power tier: `[ActiveHigh, ActiveLow, SleepWfi, DeepStop]`.
    pub residency_ms: [u32; 4],
}

impl Default for PowerGovernor {
    fn default() -> Self {
        Self::new()
    }
}

impl PowerGovernor {
    pub const fn new() -> Self {
        Self {
            low_clock_holdoff_ms: 150,
            stop_holdoff_ms: 1_500,
            min_stop_window_ms: 25,
            last_busy_ms: 0,
            residency_ms: [0; 4],
        }
    }

    /// Record a burst of foreground activity (resets idle hold-off timers).
    #[inline]
    pub const fn note_activity(&mut self, now_ms: u32) {
        self.last_busy_ms = now_ms;
    }

    /// Select the lowest safe [`PowerTarget`] given current locks and next scheduled wakeup.
    pub const fn evaluate(
        &mut self,
        now_ms: u32,
        locks: WakeLocks,
        next_wakeup_ms: u32,
    ) -> PowerTarget {
        if locks.any(WakeLocks::HIGH_CLOCK_MASK) {
            self.last_busy_ms = now_ms;
            return PowerTarget::ActiveHigh;
        }
        let idle_ms = now_ms.wrapping_sub(self.last_busy_ms);
        if next_wakeup_ms == 0 {
            return if idle_ms >= self.low_clock_holdoff_ms as u32 {
                PowerTarget::ActiveLow
            } else {
                PowerTarget::ActiveHigh
            };
        }
        if !locks.any(WakeLocks::NO_STOP_MASK)
            && idle_ms >= self.stop_holdoff_ms as u32
            && next_wakeup_ms >= self.min_stop_window_ms as u32
        {
            return PowerTarget::DeepStop {
                wake_ms: next_wakeup_ms,
            };
        }
        PowerTarget::SleepWfi
    }

    /// Account `elapsed_ms` spent in `state` for live battery/efficiency telemetry.
    #[inline]
    pub const fn record_residency(&mut self, state: PowerTarget, elapsed_ms: u32) {
        let idx = match state {
            PowerTarget::ActiveHigh => 0,
            PowerTarget::ActiveLow => 1,
            PowerTarget::SleepWfi => 2,
            PowerTarget::DeepStop { .. } => 3,
        };
        self.residency_ms[idx] = self.residency_ms[idx].saturating_add(elapsed_ms);
    }

    /// Estimated average MCU current in microamps (`uA`) using PY32F071 typical tier draws
    /// (`ActiveHigh`: 6500 uA, `ActiveLow`: 2400 uA, `SleepWfi`: 1200 uA, `DeepStop`: 15 uA).
    pub const fn estimated_mcu_ua(&self) -> u32 {
        let total = self.residency_ms[0] as u64
            + self.residency_ms[1] as u64
            + self.residency_ms[2] as u64
            + self.residency_ms[3] as u64;
        if total == 0 {
            return 0;
        }
        let weighted = (self.residency_ms[0] as u64) * 6_500
            + (self.residency_ms[1] as u64) * 2_400
            + (self.residency_ms[2] as u64) * 1_200
            + (self.residency_ms[3] as u64) * 15;
        (weighted / total) as u32
    }

    /// Fraction of time spent in low-power sleep (`SleepWfi` + `DeepStop`) in permille (`0..=1000`).
    pub const fn sleep_residency_permille(&self) -> u16 {
        let total = self.residency_ms[0] as u64
            + self.residency_ms[1] as u64
            + self.residency_ms[2] as u64
            + self.residency_ms[3] as u64;
        if total == 0 {
            return 0;
        }
        let sleep = self.residency_ms[2] as u64 + self.residency_ms[3] as u64;
        ((sleep * 1000) / total) as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loop_telemetry_tracks_wcet_misses_and_wfi_residency() {
        let mut t = LoopTelemetry::new();
        t.record_slice(Priority::Radio, 120, 500);
        t.record_slice(Priority::Radio, 640, 500); // miss
        t.record_slice(Priority::Ui, 240, 500);
        t.record_irq_off(14);
        t.record_wfi(19_000);

        assert_eq!(t.max_slice_us[Priority::Radio as usize], 640);
        assert_eq!(t.max_slice_us[Priority::Ui as usize], 240);
        assert_eq!(t.irq_off_max_us, 14);
        assert_eq!(t.deadline_misses, 1);
        // 19000 / (1000 + 19000) = 950 permille (95.0% WFI)
        assert_eq!(t.wfi_residency_permille(), 950);
    }

    #[test]
    fn tickless_deadlines_compute_exact_wakeup_across_u32_wrap() {
        let mut d = TicklessDeadlines::<4>::new();
        let now = u32::MAX - 10;
        d.arm(0, now, 50); // wraps past 0 -> due at 39
        d.arm(1, now, 5); // due at u32::MAX - 5
        assert_eq!(d.next_wakeup_ms(now, 1000), 5);
        assert!(!d.is_due(1, now));
        assert!(d.is_due(1, now.wrapping_add(5)));
        d.disarm(1);
        assert_eq!(d.next_wakeup_ms(now.wrapping_add(5), 1000), 45);
        assert!(d.is_due(0, now.wrapping_add(50)));
    }

    #[test]
    fn power_governor_enforces_locks_holdoff_and_deep_stop_budget() {
        let mut gov = PowerGovernor::new();
        let mut locks = WakeLocks::NONE;

        // Active TX forces ActiveHigh even with long wakeup horizon
        locks.acquire(WakeLocks::TX_ACTIVE);
        assert_eq!(gov.evaluate(100, locks, 500), PowerTarget::ActiveHigh);
        locks.release(WakeLocks::TX_ACTIVE);

        // Immediately after TX, holdoff keeps immediate work at ActiveHigh, idle at SleepWfi
        assert_eq!(gov.evaluate(150, locks, 0), PowerTarget::ActiveHigh);
        assert_eq!(gov.evaluate(150, locks, 500), PowerTarget::SleepWfi);

        // Past low_clock_holdoff (150ms), immediate work drops to ActiveLow
        assert_eq!(gov.evaluate(300, locks, 0), PowerTarget::ActiveLow);

        // Past stop_holdoff (1500ms), RX_AUDIO lock still blocks DeepStop
        locks.acquire(WakeLocks::RX_AUDIO);
        assert_eq!(gov.evaluate(2_000, locks, 500), PowerTarget::SleepWfi);
        locks.release(WakeLocks::RX_AUDIO);

        // Short window (< min_stop_window_ms=25ms) stays in SleepWfi
        assert_eq!(gov.evaluate(2_000, locks, 10), PowerTarget::SleepWfi);

        // Idle + no locks + sufficient window enters DeepStop
        assert_eq!(
            gov.evaluate(2_000, locks, 500),
            PowerTarget::DeepStop { wake_ms: 500 }
        );

        // Verify residency & current estimation
        gov.record_residency(PowerTarget::ActiveHigh, 100);
        gov.record_residency(PowerTarget::DeepStop { wake_ms: 900 }, 900);
        assert_eq!(gov.sleep_residency_permille(), 900);
        assert_eq!(gov.estimated_mcu_ua(), 663); // (100*6500 + 900*15) / 1000
    }

    #[test]
    fn power_governor_protects_usb_and_rigwire_serial_from_clock_downshift() {
        let mut gov = PowerGovernor::new();

        // USB_CDC must hold ActiveHigh so 48 MHz PLL stays locked for enumeration & CDC.
        let mut usb_locks = WakeLocks::NONE;
        usb_locks.acquire(WakeLocks::USB_CDC);
        assert_eq!(
            gov.evaluate(10_000, usb_locks, 1_000),
            PowerTarget::ActiveHigh
        );

        // SERIAL_WIRE must hold ActiveHigh so UART RigWire frames never suffer BRR glitches.
        let mut wire_locks = WakeLocks::NONE;
        wire_locks.acquire(WakeLocks::SERIAL_WIRE);
        assert_eq!(
            gov.evaluate(20_000, wire_locks, 1_000),
            PowerTarget::ActiveHigh
        );

        // Once both locks are released and holdoff expires, low-power modes resume normally.
        assert_eq!(
            gov.evaluate(22_000, WakeLocks::NONE, 1_000),
            PowerTarget::DeepStop { wake_ms: 1_000 }
        );
    }
}
