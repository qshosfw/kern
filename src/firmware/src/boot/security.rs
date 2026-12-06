//! Boot Security, Passcode Verification & Safe-Mode Lockout Routines.

use crate::config::MasterConfig;
use crate::security::PasscodeState;
use drivers::backlight::BacklightController;
use drivers::st7565::St7565;

fn wait_ms_wdt(mut ms: u16) {
    while ms > 0 {
        let step = ms.min(20);
        py32_hal::wdt::Watchdog::feed();
        py32_hal::delay::delay_ms(step as u32);
        ms -= step;
    }
}

pub fn draw_locked_screen(lcd: &mut St7565<bsp::LcdBus>, sub_msg: &str) {
    let canvas = crate::system_canvas();
    gfx::views::dialog::draw_dialog(canvas, "Locked", "Too many tries", sub_msg, false);
    lcd.blit(canvas);
}

pub fn handle_lockout_penalty(
    lcd: &mut St7565<bsp::LcdBus>,
    storage: &mut kernfs::KernFS<'_, drivers::py25q16::Py25q16FlashDriver<bsp::FlashBus>>,
) {
    let pcfg = crate::security::passcode::get_passcode_config(storage);
    if pcfg.failed_attempts < pcfg.max_tries {
        return;
    }
    lcd.turn_on();
    let wait_secs = ((pcfg.failed_attempts - pcfg.max_tries + 1) as u32) * 30;
    bsp::set_status_led(bsp::StatusLed::Red);
    for remaining in (1..=wait_secs).rev() {
        let mut sec_buf = [0u8; 32];
        let s = gfx::text::format_num_msg(&mut sec_buf, "Wait ", remaining, "s");
        draw_locked_screen(lcd, s);
        wait_ms_wdt(1000);
    }
    crate::security::passcode::reset_lockout_penalty(storage, pcfg.max_tries);
    bsp::set_status_led(bsp::StatusLed::Off);
}

pub fn flash_error_and_pause(
    radio: &mut kernel::service::radio::Radio<drivers::bk4829::Bk4829<'_, bsp::RadioBus>>,
) {
    crate::services::play_tones_blocking(
        radio,
        crate::services::melody::MelodyEngine::beep_notes(
            crate::services::melody::BeepType::Warning,
        ),
    );
    bsp::set_status_led(bsp::StatusLed::Red);
    wait_ms_wdt(900);
    bsp::set_status_led(bsp::StatusLed::Off);
}

pub fn render_verify_modal(lcd: &mut St7565<bsp::LcdBus>, pct: u8) {
    let canvas = crate::system_canvas();
    gfx::views::dialog::draw_dialog_progress(canvas, "", "Verifying...", pct);
    lcd.blit(canvas);
}

pub fn lcd_verify_progress_hook(lcd: &mut St7565<bsp::LcdBus>) -> crate::security::ProgressHook {
    fn on_verify_progress(ctx: *mut (), pct: u8) {
        let lcd = unsafe { &mut *(ctx as *mut St7565<bsp::LcdBus>) };
        py32_hal::wdt::Watchdog::feed();
        render_verify_modal(lcd, pct);
    }
    crate::security::ProgressHook::new(lcd as *mut _ as *mut (), on_verify_progress)
}

#[inline(always)]
pub fn handle_unlock_success(
    backlight: &mut BacklightController<bsp::BspBacklight>,
    radio: &mut kernel::service::radio::Radio<drivers::bk4829::Bk4829<'_, bsp::RadioBus>>,
    master_cfg: &MasterConfig,
    stealth: bool,
) {
    if !stealth {
        bsp::set_status_led(bsp::StatusLed::Green);
    }
    if stealth {
        master_cfg.display.apply_to_backlight(backlight);
        backlight.wake();
    }
    if !stealth && master_cfg.audio.key_beep != 0 {
        crate::services::play_tones_blocking(
            radio,
            crate::services::melody::MelodyEngine::dialog_notes(
                crate::services::melody::DialogSoundType::Unlock,
            ),
        );
    }
    bsp::set_status_led(bsp::StatusLed::Off);
}

pub fn handle_unlock_failure(
    lcd: &mut St7565<bsp::LcdBus>,
    radio: &mut kernel::service::radio::Radio<drivers::bk4829::Bk4829<'_, bsp::RadioBus>>,
    storage: &mut kernfs::KernFS<'_, drivers::py25q16::Py25q16FlashDriver<bsp::FlashBus>>,
    stealth: bool,
) {
    let pcfg = crate::security::passcode::get_passcode_config(storage);
    let canvas = crate::system_canvas();
    if pcfg.failed_attempts >= pcfg.max_tries {
        draw_locked_screen(lcd, "Restarting...");
        flash_error_and_pause(radio);
        kernel::power::PowerControl::reboot();
    }

    let mut msg_buf = [0u8; 32];
    let msg = if stealth {
        "Wrong PIN"
    } else {
        crate::security::passcode::format_wrong_passcode_msg(
            pcfg.failed_attempts,
            pcfg.max_tries,
            &mut msg_buf,
        )
    };
    gfx::elements::draw_modal_popup(canvas, None, msg);
    lcd.blit(canvas);

    flash_error_and_pause(radio);
}

struct PinPrompt {
    buf: [u8; 16],
    len: u8,
    max_len: u8,
    expose_len: bool,
    done: bool,
    ticks: u32,
}

impl PinPrompt {
    fn new(max_len: usize, expose_len: bool) -> Self {
        Self {
            buf: [0; 16],
            len: 0,
            max_len: max_len.clamp(1, 16) as u8,
            expose_len,
            done: false,
            ticks: 0,
        }
    }

    fn on_key(&mut self, code: kernel::event::KeyCode) {
        use kernel::event::KeyCode;
        match code {
            KeyCode::Key0
            | KeyCode::Key1
            | KeyCode::Key2
            | KeyCode::Key3
            | KeyCode::Key4
            | KeyCode::Key5
            | KeyCode::Key6
            | KeyCode::Key7
            | KeyCode::Key8
            | KeyCode::Key9 => {
                if self.len < self.max_len {
                    let digit = match code {
                        KeyCode::Key0 => b'0',
                        KeyCode::Key1 => b'1',
                        KeyCode::Key2 => b'2',
                        KeyCode::Key3 => b'3',
                        KeyCode::Key4 => b'4',
                        KeyCode::Key5 => b'5',
                        KeyCode::Key6 => b'6',
                        KeyCode::Key7 => b'7',
                        KeyCode::Key8 => b'8',
                        _ => b'9',
                    };
                    self.buf[self.len as usize] = digit;
                    self.len += 1;
                    if self.expose_len && self.len == self.max_len {
                        self.done = true;
                    }
                }
            }
            KeyCode::Exit => {
                if self.len > 0 {
                    self.len -= 1;
                }
            }
            KeyCode::Menu => {
                if self.len > 0 {
                    self.done = true;
                }
            }
            _ => {}
        }
    }

    fn render(&self, canvas: &mut gfx::Canvas) {
        canvas.clear();
        gfx::elements::draw_negated_header(canvas, 0, "Enter Passcode");
        let slots = if self.expose_len {
            self.max_len
        } else {
            self.len.max(4)
        };
        let w = (slots as i16) * 10;
        let x0 = (128 - w) / 2;
        for i in 0..slots {
            let x = x0 + (i as i16) * 10;
            if i < self.len {
                canvas.fill_rect((x + 2) as u8, 28, 6, 6, gfx::Color::Fill);
            } else {
                canvas.draw_rect_i(x + 2, 28, 6, 6, gfx::Color::Fill);
            }
        }
        gfx::elements::draw_key_badge(canvas, 2, 56, "EXIT", "Del");
        gfx::elements::draw_key_badge_right(canvas, 126, 56, "M", "Unlock");
    }
}

fn process_unlock_submission(
    hw: &mut crate::hardware::SystemHardware,
    pin: &mut PinPrompt,
    passcode_state: &mut PasscodeState,
    master_cfg: &MasterConfig,
    stealth: bool,
) -> bool {
    let hook = lcd_verify_progress_hook(&mut hw.lcd);
    let res = crate::security::passcode::verify_passcode(
        hw.filesystem,
        &pin.buf[..pin.len as usize],
        passcode_state,
        Some(hook),
    );

    let mut unlocked = false;
    match res {
        Ok(true) => {
            handle_unlock_success(&mut hw.backlight, &mut hw.radio, master_cfg, stealth);
            unlocked = true;
        }
        Ok(false) => {
            handle_unlock_failure(&mut hw.lcd, &mut hw.radio, hw.filesystem, stealth);
        }
        _ => {}
    }
    pin.len = 0;
    pin.done = false;
    unlocked
}

pub fn run_boot_unlock_prompt(
    hw: &mut crate::hardware::SystemHardware,
    passcode_state: &mut PasscodeState,
    master_cfg: &MasterConfig,
    adc: &py32_hal::adc::Adc,
) {
    let cfg = crate::security::passcode::get_passcode_config(hw.filesystem);
    if !cfg.is_set {
        return;
    }
    passcode_state.lock();
    hw.filesystem.lock_session();
    // Headless nodes have no operator at the panel: stay locked (secure default) and leave
    // unlocking to the authenticated wire session instead of spinning on a dead keypad.
    if !crate::system::admits_physical_input() {
        return;
    }

    crate::hardware::apply_lcd_hardware(&master_cfg.display, &mut hw.lcd);

    let stealth = cfg.stealth;

    // 1. Initial Lockout check if device rebooted while locked out
    handle_lockout_penalty(&mut hw.lcd, hw.filesystem);

    hw.lcd.turn_on();

    if stealth {
        hw.backlight.turn_off();
    } else {
        master_cfg.display.apply_to_backlight(&mut hw.backlight);
        hw.backlight.wake();
    }

    let input_len = if cfg.expose_len && cfg.passcode_len > 0 {
        cfg.passcode_len as usize
    } else {
        16
    };
    let mut pin = PinPrompt::new(input_len, cfg.expose_len);

    loop {
        py32_hal::wdt::Watchdog::feed();

        #[cfg(feature = "usb")]
        let _ = hw.usb.poll();

        // 1. Scan keyboard (10ms polling)
        if let Some((code, state)) = hw.key_scanner.scan() {
            if state == kernel::event::KeyState::Pressed {
                pin.on_key(code);
                if !stealth {
                    hw.backlight.wake();
                    if master_cfg.audio.key_beep != 0 {
                        crate::services::play_tones_blocking(
                            &mut hw.radio,
                            &[drivers::audio::ToneNote::new(1200, 12)],
                        );
                    }
                }
            }
        }
        pin.ticks = pin.ticks.wrapping_add(1);
        if !stealth {
            hw.backlight.tick(10);
        }

        if (pin.ticks & 63) == 0 {
            crate::services::telemetry::sample_battery_and_system(adc, false);
        }

        // 2. Render input screen with inverted right status bar items on header
        let canvas = crate::system_canvas();
        pin.render(canvas);
        #[cfg(feature = "usb")]
        let is_usb = hw.usb.is_connected();
        #[cfg(not(feature = "usb"))]
        let is_usb = false;
        crate::services::draw_boot_status_right(canvas, master_cfg.battery.battery_format, is_usb);
        hw.lcd.blit(canvas);

        // 3. Process submission
        if pin.done && pin.len > 0 {
            if process_unlock_submission(hw, &mut pin, passcode_state, master_cfg, stealth) {
                break;
            }
        }

        py32_hal::delay::delay_ms(10);
    }
}
