//! ESP32-S3 (v3) flashing via `espflash`.
//!
//! Mirrors the stage/progress/cancellation idioms of `crate::dfu::protocol::upload_firmware`
//! so the existing frontend progress pipeline (built around `DfuStage`) works unchanged.
//! Writes the prebuilt v3 image parts at their manifest-specified offsets as raw bytes —
//! it does not patch flash mode/frequency/size headers baked into the images.

use std::time::{Duration, Instant};

use espflash::connection::{Connection, ResetAfterOperation, ResetBeforeOperation};
use espflash::flasher::Flasher;
use espflash::image_format::Segment;
use espflash::target::{Chip, ProgressCallbacks};

use super::read_v3_zip;
use crate::dfu::{
    configure_role_with_deadline, find_supported_devices, finish_after_write,
    get_reboot_settle_delay, get_reboot_timeout, wait_for_application_flexible, DeviceIdentifier,
    DfuError, DfuStage,
};

/// `ProgressCallbacks` adapter that folds per-segment progress into an overall
/// `DfuStage::Uploading { sent, total }` stream across the whole package.
///
/// One instance spans all segments of a `write_bins_to_flash()` call, so
/// completed-segment bytes are accumulated in `finish()`.
struct StageProgress<'a> {
    emit: &'a dyn Fn(DfuStage),
    total: usize,
    done_before_part: usize,
    part_len: usize,
}

impl ProgressCallbacks for StageProgress<'_> {
    fn init(&mut self, _addr: u32, total: usize) {
        self.part_len = total;
        (self.emit)(DfuStage::Uploading {
            sent: self.done_before_part,
            total: self.total,
        });
    }

    fn update(&mut self, current: usize) {
        let sent = self.done_before_part + current.min(self.part_len);
        (self.emit)(DfuStage::Uploading {
            sent,
            total: self.total,
        });
    }

    fn verifying(&mut self) {
        // No dedicated stage for per-part verification; progress percentage
        // stays where it is until the next init()/update() call.
    }

    fn finish(&mut self, _skipped: bool) {
        self.done_before_part += self.part_len;
        self.part_len = 0;
        (self.emit)(DfuStage::Uploading {
            sent: self.done_before_part.min(self.total),
            total: self.total,
        });
    }
}

/// Flash a v3 (ESP32-S3) firmware package to a device.
///
/// # Arguments
/// * `port_name` - Serial port of the device (must currently enumerate as `esp32s3`)
/// * `zip_path` - Path to the v3 firmware zip (see `crate::esp::read_v3_zip`)
/// * `device_role` - Role to configure after flashing ("PRIMARY" or "SECONDARY")
/// * `on_progress` - Progress callback, fed `DfuStage` values
/// * `is_cancelled` - Polled between parts and before long waits; returns `true` to abort
pub fn flash_v3<F: Fn(DfuStage), C: Fn() -> bool>(
    port_name: &str,
    zip_path: &str,
    device_role: &str,
    on_progress: F,
    is_cancelled: C,
) -> Result<(), String> {
    on_progress(DfuStage::ReadingPackage);
    let package = read_v3_zip(zip_path)?;

    let log_retry = |e: &str| {
        on_progress(DfuStage::Log {
            message: format!("{}; trying again", e),
        })
    };
    let fail_connect = |e: String| {
        if is_cancelled() {
            on_progress(DfuStage::Cancelled);
        }
        e
    };

    let device = retry_until(CONNECT_RETRY_WINDOW, &is_cancelled, log_retry, || {
        find_supported_devices()
            .into_iter()
            .find(|d| d.port == port_name)
            .ok_or_else(|| format!("Device not found on port {}", port_name))
    })
    .map_err(fail_connect)?;

    if device.board != "esp32s3" {
        return Err(format!(
            "Device on {} is not an ESP32-S3 (v3) device (board={})",
            port_name, device.board
        ));
    }

    on_progress(DfuStage::DetectedDevice {
        pid: device.pid,
        in_bootloader: device.in_bootloader,
    });

    let identifier = DeviceIdentifier::from_device(&device);

    if is_cancelled() {
        on_progress(DfuStage::Cancelled);
        return Err("Cancelled".to_string());
    }

    on_progress(DfuStage::Log {
        message: format!(
            "Flashing v3 application {} — manifest flash params: mode={} freq={} size={} (informational only; images are prebuilt)",
            package.manifest.application_version,
            package.manifest.flash.mode,
            package.manifest.flash.freq,
            package.manifest.flash.size
        ),
    });

    on_progress(DfuStage::Connecting);
    // use_stub=true (faster transfer), verify=false (images are pre-validated via
    // SHA256 in read_v3_zip), skip=false (always write — offsets are absolute).
    let mut flasher = retry_until(CONNECT_RETRY_WINDOW, &is_cancelled, log_retry, || {
        let connection = open_connection(port_name)?;
        Flasher::connect(connection, true, false, false, Some(Chip::Esp32s3), None)
            .map_err(|e| format!("Failed to connect to ESP32-S3 bootloader: {}", e))
    })
    .map_err(fail_connect)?;

    on_progress(DfuStage::Starting);

    if is_cancelled() {
        // Connect already put the device in download mode; reset it back
        // into whatever application is on flash before bailing.
        let _ = flasher.connection().reset();
        on_progress(DfuStage::Cancelled);
        return Err("Cancelled".to_string());
    }

    // Pad each part to a 4-byte boundary (flash write granularity; 0xFF is
    // erased-flash state). write_bins_to_flash() does not pad segments.
    let padded: Vec<Vec<u8>> = package
        .parts
        .iter()
        .map(|part| {
            let mut data = part.data.clone();
            let rem = data.len() % 4;
            if rem != 0 {
                data.extend(std::iter::repeat(0xFF).take(4 - rem));
            }
            data
        })
        .collect();
    let segments: Vec<Segment> = package
        .parts
        .iter()
        .zip(&padded)
        .map(|(part, data)| Segment::new(part.offset, data))
        .collect();
    let total: usize = padded.iter().map(|d| d.len()).sum();

    for part in &package.parts {
        on_progress(DfuStage::Log {
            message: format!(
                "Writing \"{}\" at offset 0x{:X} ({} bytes)",
                part.name,
                part.offset,
                part.data.len()
            ),
        });
    }

    // All parts go through ONE write_bins_to_flash() call. Per-part
    // write_bin_to_flash() calls each finish(reboot: true), soft-resetting
    // the chip back to the ROM bootloader between parts while the connection
    // still assumes the RAM stub is running (ROM and stub response framing
    // differ), which can desync the protocol on real hardware. A single call
    // keeps one begin/finish cycle for the whole package. Mid-flash
    // cancellation is intentionally unsupported; cancel is honored up to the
    // check above.
    let mut progress = StageProgress {
        emit: &on_progress,
        total,
        done_before_part: 0,
        part_len: 0,
    };
    if let Err(e) = flasher
        .write_bins_to_flash(&segments, &mut progress)
        .map_err(|e| format!("Failed to write firmware to flash: {}", e))
    {
        // Best effort: don't leave the device parked in the bootloader with a
        // half-written image and no way out but a manual power cycle.
        let _ = flasher.connection().reset();
        return Err(e);
    }

    on_progress(DfuStage::Finalizing);

    // The connection was opened with ResetAfterOperation::NoReset so the
    // write above leaves the device in the bootloader instead of rebooting on
    // its own. Trigger the real hard reset into the application, then drop
    // the flasher so its exclusive serial handle is released before the
    // role-configuration step reopens the port.
    let reset_result = flasher
        .connection()
        .reset()
        .map_err(|e| format!("Failed to reset device after flashing: {}", e));
    drop(flasher);
    reset_result?;

    // The firmware is written: from here on only a stop fails the update.
    on_progress(DfuStage::WaitingForReboot);
    std::thread::sleep(Duration::from_millis(get_reboot_settle_delay()));

    let post_write = (|| {
        if is_cancelled() {
            return Err(DfuError::Cancelled);
        }

        let device =
            wait_for_application_flexible(&identifier, get_reboot_timeout()).map_err(|e| {
                on_progress(DfuStage::Log {
                    message: format!("Device did not come back up after flashing: {}", e),
                });
                e
            })?;

        on_progress(DfuStage::ConfiguringRole);
        configure_role_with_deadline(
            &device.port,
            device_role,
            &identifier,
            |m| {
                on_progress(DfuStage::Log {
                    message: m.to_string(),
                })
            },
            |w| {
                on_progress(DfuStage::Warning {
                    message: w.to_string(),
                })
            },
            &is_cancelled,
        )
    })();

    // The helper's only error is a stop.
    finish_after_write(post_write, &on_progress).map_err(|_| "Cancelled".to_string())
}

/// How long `flash_v3` keeps trying to find, open and connect to the device.
///
/// A board with empty flash restarts in its ROM every few seconds, and its USB
/// port goes away and comes back each time, so one attempt often lands in the
/// gap. Nothing has been written yet, so trying again is safe.
const CONNECT_RETRY_WINDOW: Duration = Duration::from_secs(30);

/// Pause between attempts: short next to the restart period, so they don't
/// keep landing in the same part of it.
const CONNECT_RETRY_DELAY: Duration = Duration::from_millis(300);

/// Run `attempt` until it succeeds, `window` has passed or the run is stopped.
/// An error that will be retried goes to `on_retry` unless it repeats the one
/// before it; the last one is returned.
fn retry_until<T>(
    window: Duration,
    is_cancelled: &dyn Fn() -> bool,
    on_retry: impl Fn(&str),
    mut attempt: impl FnMut() -> Result<T, String>,
) -> Result<T, String> {
    let start = Instant::now();
    let mut last_reported = String::new();
    loop {
        if is_cancelled() {
            return Err("Cancelled".to_string());
        }
        match attempt() {
            Ok(value) => return Ok(value),
            Err(e) if start.elapsed() >= window => return Err(e),
            Err(e) if e != last_reported => {
                on_retry(&e);
                last_reported = e;
            }
            Err(_) => {}
        }
        std::thread::sleep(CONNECT_RETRY_DELAY);
    }
}

/// Open a serial connection to an ESP32-S3 device ready for `Flasher::connect`.
///
/// `ResetAfterOperation::NoReset` keeps the device in the bootloader after each
/// `write_bin_to_flash()` call so parts can be flashed one at a time; the caller
/// triggers the real post-flash reset explicitly via `Connection::reset()`.
///
/// `ResetBeforeOperation::default()` (`DefaultReset`) is used for entering the
/// bootloader, but v3's USB-Serial/JTAG peripheral (PID 0x1001) is
/// auto-detected by `espflash` and always uses its dedicated JTAG-serial reset
/// sequence regardless of this setting (see `construct_reset_strategy_sequence`
/// in `espflash::connection::reset`).
fn open_connection(port_name: &str) -> Result<Connection, String> {
    let serial = serialport::new(port_name, 115_200)
        .timeout(Duration::from_millis(3000))
        .open_native()
        .map_err(|e| format!("Failed to open {}: {}", port_name, e))?;
    let port_info = find_usb_port_info(port_name)?;
    Ok(Connection::new(
        serial,
        port_info,
        ResetAfterOperation::NoReset,
        ResetBeforeOperation::default(),
        115_200,
    ))
}

fn find_usb_port_info(port_name: &str) -> Result<serialport::UsbPortInfo, String> {
    let ports = serialport::available_ports()
        .map_err(|e| format!("Failed to enumerate serial ports: {}", e))?;
    ports
        .into_iter()
        .find(|p| p.port_name == port_name)
        .and_then(|p| match p.port_type {
            serialport::SerialPortType::UsbPort(info) => Some(info),
            _ => None,
        })
        .ok_or_else(|| format!("USB info not found for {}", port_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_progress_accumulates_across_segments_of_one_write() {
        let events: std::cell::RefCell<Vec<DfuStage>> = std::cell::RefCell::new(Vec::new());
        let emit = |stage: DfuStage| events.borrow_mut().push(stage);

        // One instance spans every segment of a write_bins_to_flash() call:
        // init/update/finish fire per segment, finish() banks the bytes.
        let mut progress = StageProgress {
            emit: &emit,
            total: 100,
            done_before_part: 0,
            part_len: 0,
        };
        progress.init(0x0, 40);
        progress.update(40);
        progress.finish(false);
        progress.init(0x10000, 60);
        progress.update(60);
        progress.finish(false);

        let sent_values: Vec<usize> = events
            .borrow()
            .iter()
            .filter_map(|s| match s {
                DfuStage::Uploading { sent, .. } => Some(*sent),
                _ => None,
            })
            .collect();

        assert_eq!(sent_values, vec![0, 40, 40, 40, 100, 100]);
    }

    #[test]
    fn retry_until_succeeds_after_failed_attempts() {
        let mut calls = 0;
        let retried = std::cell::Cell::new(0);
        let result = retry_until(
            Duration::from_secs(5),
            &|| false,
            |_| retried.set(retried.get() + 1),
            || {
                calls += 1;
                if calls < 4 {
                    // The second and third fail alike and are reported once.
                    Err(format!("busy {}", calls.min(2)))
                } else {
                    Ok(calls)
                }
            },
        );
        assert_eq!(result, Ok(4));
        assert_eq!(retried.get(), 2);
    }

    #[test]
    fn retry_until_returns_last_error_when_window_ends() {
        let result: Result<(), String> = retry_until(
            Duration::ZERO,
            &|| false,
            |_| {},
            || Err("busy".to_string()),
        );
        assert_eq!(result, Err("busy".to_string()));
    }

    #[test]
    fn retry_until_stops_when_cancelled() {
        let result: Result<(), String> = retry_until(
            Duration::from_secs(5),
            &|| true,
            |_| {},
            || panic!("no attempt once stopped"),
        );
        assert_eq!(result, Err("Cancelled".to_string()));
    }

    #[test]
    fn find_usb_port_info_errors_for_unknown_port() {
        let err = find_usb_port_info("/dev/definitely-not-a-real-port").unwrap_err();
        assert!(err.contains("USB info not found"), "{err}");
    }

    #[test]
    fn flash_v3_rejects_missing_zip_before_touching_hardware() {
        let result = flash_v3(
            "/dev/definitely-not-a-real-port",
            "/definitely/not/a/real/path.zip",
            "PRIMARY",
            |_| {},
            || false,
        );
        let err = result.unwrap_err();
        assert!(err.contains("failed to open"), "{err}");
    }
}
