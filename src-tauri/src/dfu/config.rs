//! Configuration constants for the Nordic DFU protocol.

// Allow unused items - these are part of the protocol spec and may be used for
// future features like PRN support, retry logic, etc.
#![allow(dead_code)]

use std::time::Duration;

// ============================================================================
// USB Device Identifiers
// ============================================================================

/// Adafruit USB Vendor ID.
pub const ADAFRUIT_VID: u16 = 0x239A;

/// Product IDs for Feather nRF52840 in application mode.
pub const FEATHER_APP_PIDS: &[u16] = &[
    0x8029, // Feather nRF52840 Express (application mode)
    0x802A, // Feather nRF52840 Sense (application mode)
];

/// Product IDs for Feather nRF52840 in bootloader mode.
pub const FEATHER_BOOTLOADER_PIDS: &[u16] = &[
    0x0029, // Feather nRF52840 Express (bootloader mode)
    0x002A, // Feather nRF52840 Sense (bootloader mode)
];

/// Espressif USB Vendor ID.
pub const ESPRESSIF_VID: u16 = 0x303A;

/// ESP32-S3 built-in USB-JTAG/Serial PID (v3).
/// Same VID/PID in application and ROM download mode.
pub const ESP32S3_JTAG_SERIAL_PID: u16 = 0x1001;

// ============================================================================
// Serial Communication
// ============================================================================

/// Baud rate for DFU communication with bootloader.
pub const DFU_BAUD_RATE: u32 = 115_200;

/// Serial read timeout for individual read operations.
/// Matches nrfutil's 1.0 second timeout.
pub const SERIAL_READ_TIMEOUT: Duration = Duration::from_millis(1000);

/// Serial write timeout for individual write operations.
/// Matches nrfutil's 1.0 second timeout.
pub const SERIAL_WRITE_TIMEOUT: Duration = Duration::from_millis(1000);

// ============================================================================
// DFU Protocol Timeouts
// ============================================================================

/// Timeout waiting for ACK after sending a packet.
/// Note: Using 5000ms to allow for slow USB hubs and system load.
/// The bootloader may take time to process packets during flash operations.
pub const ACK_TIMEOUT_MS: u64 = 5000;

/// Overall timeout for the firmware data transfer phase (in seconds).
/// Prevents indefinite hangs if the bootloader stops responding mid-transfer.
pub const FIRMWARE_TRANSFER_TIMEOUT_SECS: u64 = 300;

/// Default timeout waiting for bootloader to appear after 1200 baud touch.
/// Use get_bootloader_timeout() for platform-specific values.
pub const BOOTLOADER_TIMEOUT_MS: u64 = 15_000;

/// Get platform-specific bootloader timeout.
///
/// Windows needs more time due to driver initialization after USB re-enumeration.
/// macOS is generally faster with USB device handling.
pub fn get_bootloader_timeout() -> u64 {
    #[cfg(target_os = "windows")]
    {
        20_000 // Windows: 20 seconds for driver initialization
    }

    #[cfg(target_os = "macos")]
    {
        12_000 // macOS: 12 seconds (USB handling is faster)
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        BOOTLOADER_TIMEOUT_MS // Default: 15 seconds
    }
}

/// Get platform-specific reboot timeout.
///
/// Similar considerations as bootloader timeout.
pub fn get_reboot_timeout() -> u64 {
    #[cfg(target_os = "windows")]
    {
        15_000 // Windows: 15 seconds
    }

    #[cfg(target_os = "macos")]
    {
        10_000 // macOS: 10 seconds
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        REBOOT_TIMEOUT_MS // Default
    }
}

/// Get platform-specific settle delay before polling for device after reboot.
///
/// After a device reboots, we wait before starting to poll for it.
/// Windows needs more time due to slower USB driver re-initialization.
pub fn get_reboot_settle_delay() -> u64 {
    #[cfg(target_os = "windows")]
    {
        3000 // Windows: 3 seconds
    }

    #[cfg(target_os = "macos")]
    {
        1500 // macOS: 1.5 seconds
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        REBOOT_SETTLE_DELAY_MS
    }
}

/// Interval between port scans when waiting for bootloader.
/// Reduced from 500ms to 250ms for faster device detection.
pub const PORT_SCAN_INTERVAL: Duration = Duration::from_millis(250);

/// Timeout waiting for device to reboot into application mode.
pub const REBOOT_TIMEOUT_MS: u64 = 10_000;

/// Default settle delay before polling for device after reboot (milliseconds).
pub const REBOOT_SETTLE_DELAY_MS: u64 = 2000;

/// Timeout for role configuration command.
pub const ROLE_CONFIG_TIMEOUT_MS: u64 = 5000;

/// Boot output silence that ends the boot drain when no `[READY]` arrives.
/// Longer than the firmware's silent 5 s red double-blink after a failed boot
/// motor check and its 2 s `DIAG_GO_TIMEOUT_MS` motor probe gaps. Firmware
/// without `[READY]` (every release so far) waits this long once its output stops.
pub const BOOT_DRAIN_SILENCE_MS: u64 = 6500;

/// Upper bound on the boot drain.
pub const BOOT_DRAIN_MAX_MS: u64 = 20_000;

/// Line the firmware prints once boot is done and it accepts commands.
pub const BOOT_READY_MARKER: &str = "[READY]";

/// Max wait for the device to take queued serial output before `flush` gives up.
pub const SERIAL_FLUSH_TIMEOUT_MS: u64 = 1000;

/// How long to keep sending `GET_ROLE` after the boot drain before giving up and
/// sending the command anyway. The firmware answers it with a `[CONFIG]` line
/// once it reads serial commands, in either role and when unconfigured.
pub const SERIAL_READY_TIMEOUT_MS: u64 = 20_000;

/// How long the role step waits for any byte back from a device whose boot
/// drain read nothing at all. A running device answers `GET_ROLE` well inside
/// a second; one that stays silent has stopped responding over USB, and the
/// full `SERIAL_READY_TIMEOUT_MS` wait and the retries can't change that.
pub const SILENT_PORT_PROBE_MS: u64 = 3000;

/// Overall bound on the post-flash role step, retries included. Each attempt can
/// spend the worst-case port open (retries and backoff), the boot drain cap, the
/// readiness wait, the flush and the ack wait, and the last also waits for the
/// reboot; `role_deadline_covers_worst_case_retries` checks the sum. Stop ends it sooner.
pub const ROLE_CONFIG_DEADLINE_MS: u64 = 360_000;

// ============================================================================
// Retry Configuration
// ============================================================================

/// Maximum number of retries for packet transmission.
/// Each retry uses exponential backoff starting from RETRY_BASE_DELAY_MS.
pub const MAX_PACKET_RETRIES: u32 = 3;

/// Base delay for exponential backoff (ms).
/// Retry delays: 100ms, 200ms, 400ms (doubles each time).
pub const RETRY_BASE_DELAY_MS: u64 = 100;

// ============================================================================
// Operation-Level Retry Configuration
// ============================================================================

/// Maximum retries for 1200 baud touch to enter bootloader mode.
/// Touch can fail due to USB timing issues, especially on Windows.
pub const MAX_TOUCH_RETRIES: u32 = 2;

/// Delay between touch retries (ms).
pub const TOUCH_RETRY_DELAY_MS: u64 = 500;

/// Maximum retries for bootloader reset (clearing stale state).
pub const MAX_BOOTLOADER_RESET_RETRIES: u32 = 2;

/// Delay between bootloader reset retries (ms).
pub const BOOTLOADER_RESET_RETRY_DELAY_MS: u64 = 300;

/// Maximum retries for role/profile configuration.
/// Configuration can fail due to serial timing after device reboot.
pub const MAX_CONFIG_RETRIES: u32 = 2;

/// Delay between config retries (ms).
pub const CONFIG_RETRY_DELAY_MS: u64 = 1000;

// ============================================================================
// Port Open Configuration
// ============================================================================

/// Maximum retries when opening a serial port to handle transient USB driver issues.
/// Higher count for first-time device connections on Windows where the USB CDC ACM
/// driver takes longer to initialize.
pub const MAX_PORT_OPEN_RETRIES: u32 = 15;

/// Retries for the 1200 baud touch open (fewer since touch is time-sensitive).
pub const MAX_TOUCH_OPEN_RETRIES: u32 = 8;

/// Maximum time to wait for a single serial port open attempt (milliseconds).
///
/// On Windows, `CreateFile` for COM ports can block for 10-30+ seconds when the
/// USB CDC ACM driver is initializing for a first-time device connection.
/// This timeout caps each individual open attempt so retries can proceed quickly.
///
/// Only used on Windows; other platforms open ports nearly instantly.
pub const PORT_OPEN_TIMEOUT_MS: u64 = 3000;

/// Base delay between port open retries (ms).
/// Uses exponential backoff: 200ms, 400ms, 800ms, 1000ms (capped).
pub const PORT_OPEN_BASE_DELAY_MS: u64 = 200;

/// Maximum delay between port open retries (ms).
pub const PORT_OPEN_MAX_DELAY_MS: u64 = 1000;

/// Get platform-specific wait multiplier for touch retries.
///
/// On retry attempts, we use progressively longer waits to allow
/// USB drivers more time to stabilize.
pub fn get_touch_wait_multiplier(attempt: u32) -> u64 {
    match attempt {
        0 => 1, // First attempt: normal wait
        1 => 2, // Second attempt: 2x wait
        _ => 3, // Third+ attempt: 3x wait
    }
}

// ============================================================================
// DFU Packet Configuration
// ============================================================================

/// Maximum payload size for DFU data packets (per Nordic DFU spec).
pub const MAX_PACKET_SIZE: usize = 512;

/// Maximum sequence number (0-7, wraps around).
pub const SEQUENCE_NUMBER_MAX: u8 = 7;

/// Delay between packets to avoid buffer overflow.
pub const INTER_PACKET_DELAY: Duration = Duration::from_millis(5);

// ============================================================================
// SLIP Protocol Constants
// ============================================================================

/// SLIP frame delimiter (END byte).
pub const SLIP_END: u8 = 0xC0;

/// SLIP escape byte.
pub const SLIP_ESC: u8 = 0xDB;

/// SLIP escaped END (0xC0 encoded as 0xDB 0xDC).
pub const SLIP_ESC_END: u8 = 0xDC;

/// SLIP escaped ESC (0xDB encoded as 0xDB 0xDD).
pub const SLIP_ESC_ESC: u8 = 0xDD;

// ============================================================================
// HCI Packet Constants (Adafruit nrfutil protocol)
// ============================================================================

/// Bit position for data integrity check flag in header byte 0.
pub const HCI_DATA_INTEGRITY_CHECK_BIT: u8 = 6;

/// Bit position for reliable packet flag in header byte 0.
pub const HCI_RELIABLE_PACKET_BIT: u8 = 7;

/// HCI packet type for DFU data packets (goes in byte 1, bits 0-3).
pub const HCI_PACKET_TYPE_DFU: u8 = 14;

// ============================================================================
// DFU Opcodes (Legacy DFU Protocol v0.5 - used by Adafruit bootloader)
// ============================================================================

/// Legacy DFU operation opcodes.
///
/// These are single-byte opcodes sent directly (no 4-byte framing).
/// The Adafruit nRF52 bootloader uses the legacy serial DFU protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DfuOpcode {
    /// Start DFU with image type and sizes
    StartDfu = 0x01,
    /// Initialize DFU parameters (send init packet data)
    InitDfuParams = 0x02,
    /// Receive firmware image (data chunks)
    ReceiveFirmwareImage = 0x03,
    /// Validate the received firmware
    ValidateFirmware = 0x04,
    /// Activate firmware and reset device
    ActivateAndReset = 0x05,
    /// System reset
    SystemReset = 0x06,
    /// Report received image size (diagnostic)
    ReportReceivedImageSize = 0x07,
    /// Request packet receipt notification interval
    PacketReceiptNotificationRequest = 0x08,
    /// Response from bootloader
    Response = 0x10,
    /// Packet receipt notification from bootloader
    PacketReceiptNotification = 0x11,
}

/// DFU image type (what firmware component is being updated).
///
/// Sent as a single byte in the StartDfu command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DfuImageType {
    None = 0x00,
    SoftDevice = 0x01,
    Bootloader = 0x02,
    SoftDeviceBootloader = 0x03,
    Application = 0x04,
}

/// DFU response status codes from the bootloader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DfuResponseStatus {
    Success = 0x01,
    InvalidState = 0x02,
    NotSupported = 0x03,
    DataSizeExceedsLimit = 0x04,
    CrcError = 0x05,
    OperationFailed = 0x06,
}

impl DfuResponseStatus {
    /// Parse a status code from a byte value.
    pub fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            0x01 => Some(DfuResponseStatus::Success),
            0x02 => Some(DfuResponseStatus::InvalidState),
            0x03 => Some(DfuResponseStatus::NotSupported),
            0x04 => Some(DfuResponseStatus::DataSizeExceedsLimit),
            0x05 => Some(DfuResponseStatus::CrcError),
            0x06 => Some(DfuResponseStatus::OperationFailed),
            _ => None,
        }
    }

    /// Get a human-readable description.
    pub fn description(&self) -> &'static str {
        match self {
            DfuResponseStatus::Success => "Operation successful",
            DfuResponseStatus::InvalidState => "Invalid state for this operation",
            DfuResponseStatus::NotSupported => "Operation not supported",
            DfuResponseStatus::DataSizeExceedsLimit => "Data size exceeds limit",
            DfuResponseStatus::CrcError => "CRC validation failed",
            DfuResponseStatus::OperationFailed => "Operation failed",
        }
    }
}

// ============================================================================
// Flash Timing Constants (for erase/write wait times)
// ============================================================================

/// Flash page size in bytes.
pub const FLASH_PAGE_SIZE: usize = 4096;

/// Time to erase one flash page (worst case for nRF52840: ~85ms).
pub const FLASH_PAGE_ERASE_TIME_MS: u64 = 90;

/// Time to write one flash page (~45ms per nrfutil).
pub const FLASH_PAGE_WRITE_TIME_MS: u64 = 45;

/// Number of data frames before flash write delay (8 frames = 4096 bytes = 1 page).
pub const FRAMES_PER_FLASH_PAGE: usize = 8;

/// Calculate wait time after START packet for flash erase.
///
/// Returns duration in milliseconds.
pub fn calculate_erase_wait_time(firmware_size: usize) -> u64 {
    let pages = (firmware_size / FLASH_PAGE_SIZE) + 1;
    let wait_ms = (pages as u64) * FLASH_PAGE_ERASE_TIME_MS;
    // Minimum 500ms wait
    std::cmp::max(500, wait_ms)
}

// ============================================================================
// Role Configuration
// ============================================================================

/// Role configuration command for PRIMARY devices.
pub const ROLE_PRIMARY_COMMAND: &str = "SET_ROLE:PRIMARY\n";

/// Role configuration command for SECONDARY devices.
pub const ROLE_SECONDARY_COMMAND: &str = "SET_ROLE:SECONDARY\n";

// ============================================================================
// Therapy Profile Configuration
// ============================================================================

/// Profile configuration command for REGULAR therapy profile.
/// Maps to: regular_vcr - Default vCR, non-mirrored, no jitter.
pub const PROFILE_REGULAR_COMMAND: &str = "SET_PROFILE:REGULAR\n";

/// Profile configuration command for NOISY therapy profile.
/// Maps to: noisy_vcr - Mirrored with 23.5% jitter.
pub const PROFILE_NOISY_COMMAND: &str = "SET_PROFILE:NOISY\n";

/// Profile configuration command for HYBRID therapy profile.
/// Maps to: hybrid_vcr - Non-mirrored with 23.5% jitter.
pub const PROFILE_HYBRID_COMMAND: &str = "SET_PROFILE:HYBRID\n";

/// Profile configuration command for GENTLE therapy profile.
/// Maps to: gentle - Lower amplitude, sequential pattern.
pub const PROFILE_GENTLE_COMMAND: &str = "SET_PROFILE:GENTLE\n";

/// Timeout for profile configuration command.
pub const PROFILE_CONFIG_TIMEOUT_MS: u64 = 5000;

// ============================================================================
// Helper Functions
// ============================================================================

/// Check if a PID corresponds to a device in bootloader mode.
///
/// Adafruit uses a consistent PID pattern:
/// - Application mode: 0x80XX (high byte = 0x80)
/// - Bootloader mode: 0x00XX (high byte = 0x00)
///
/// This is more robust than maintaining a list of bootloader PIDs.
pub fn is_bootloader_pid(pid: u16) -> bool {
    // Bootloader PIDs have high byte 0x00 (not 0x80)
    // Also check against known list for safety
    (pid & 0xFF00) == 0x0000 || FEATHER_BOOTLOADER_PIDS.contains(&pid)
}

/// Check if a PID corresponds to a device in application mode.
///
/// Adafruit uses a consistent PID pattern:
/// - Application mode: 0x80XX (high byte = 0x80)
/// - Bootloader mode: 0x00XX (high byte = 0x00)
pub fn is_application_pid(pid: u16) -> bool {
    // Application PIDs have high byte 0x80
    // Also check against known list for safety
    (pid & 0xFF00) == 0x8000 || FEATHER_APP_PIDS.contains(&pid)
}

/// Check if a VID/PID combination is a compatible nRF52 device.
pub fn is_compatible_device(vid: u16, pid: u16) -> bool {
    vid == ADAFRUIT_VID && (is_bootloader_pid(pid) || is_application_pid(pid))
}

/// Check if a VID/PID is a v3 (ESP32-S3) device.
pub fn is_esp32s3_device(vid: u16, pid: u16) -> bool {
    vid == ESPRESSIF_VID && pid == ESP32S3_JTAG_SERIAL_PID
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_deadline_covers_worst_case_retries() {
        // Every role attempt can spend the Windows worst-case port open, the boot
        // drain cap, the readiness wait, the flush and the ack wait; the last
        // also waits for reboot.
        let open = MAX_PORT_OPEN_RETRIES as u64 * (PORT_OPEN_TIMEOUT_MS + PORT_OPEN_MAX_DELAY_MS);
        let attempt = open
            + BOOT_DRAIN_MAX_MS
            + SERIAL_READY_TIMEOUT_MS
            + SERIAL_FLUSH_TIMEOUT_MS
            + ROLE_CONFIG_TIMEOUT_MS;
        let attempts = MAX_CONFIG_RETRIES as u64 + 1;
        let between = MAX_CONFIG_RETRIES as u64 * (CONFIG_RETRY_DELAY_MS + 5000);
        let worst =
            attempts * attempt + between + get_reboot_settle_delay() + get_reboot_timeout();
        assert!(
            ROLE_CONFIG_DEADLINE_MS >= worst,
            "deadline {ROLE_CONFIG_DEADLINE_MS} < worst case {worst}"
        );
    }

    #[test]
    fn boot_drain_silence_outlasts_motor_check_blink() {
        // A failed v3 boot motor check blinks red for 5 s and prints nothing;
        // a shorter silence ends the drain mid-blink, before boot is done.
        assert!(
            BOOT_DRAIN_SILENCE_MS > 5000,
            "silence {BOOT_DRAIN_SILENCE_MS} ms ends the drain inside the 5 s motor check blink"
        );
    }

    #[test]
    fn test_is_bootloader_pid() {
        // Known bootloader PIDs
        assert!(is_bootloader_pid(0x0029)); // Feather Express
        assert!(is_bootloader_pid(0x002A)); // Feather Sense
        // Any 0x00XX PID should be detected as bootloader (pattern-based)
        assert!(is_bootloader_pid(0x0052)); // ItsyBitsy
        assert!(is_bootloader_pid(0x0045)); // Circuit Playground
        assert!(is_bootloader_pid(0x0071)); // Clue
        // Application PIDs should NOT match
        assert!(!is_bootloader_pid(0x8029));
        assert!(!is_bootloader_pid(0x802A));
        // Random PIDs should NOT match
        assert!(!is_bootloader_pid(0x1234));
    }

    #[test]
    fn test_is_application_pid() {
        // Known application PIDs
        assert!(is_application_pid(0x8029)); // Feather Express
        assert!(is_application_pid(0x802A)); // Feather Sense
        // Any 0x80XX PID should be detected as application (pattern-based)
        assert!(is_application_pid(0x805A)); // ItsyBitsy
        assert!(is_application_pid(0x8045)); // Circuit Playground
        assert!(is_application_pid(0x8071)); // Clue
        // Bootloader PIDs should NOT match
        assert!(!is_application_pid(0x0029));
        assert!(!is_application_pid(0x002A));
    }

    #[test]
    fn test_is_compatible_device() {
        assert!(is_compatible_device(ADAFRUIT_VID, 0x8029));
        assert!(is_compatible_device(ADAFRUIT_VID, 0x0029));
        assert!(!is_compatible_device(0x1234, 0x8029));
        assert!(!is_compatible_device(ADAFRUIT_VID, 0x1234));
    }

    #[test]
    fn test_is_esp32s3_device() {
        assert!(is_esp32s3_device(0x303A, 0x1001));
        assert!(!is_esp32s3_device(0x303A, 0x0002));
        assert!(!is_esp32s3_device(ADAFRUIT_VID, 0x1001));
    }

    #[test]
    fn test_get_reboot_settle_delay() {
        let delay = get_reboot_settle_delay();
        assert!(delay >= 1000 && delay <= 5000);
    }
}
