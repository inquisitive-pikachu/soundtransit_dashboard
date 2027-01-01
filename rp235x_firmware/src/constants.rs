use core::ops::Range;

/**
 * Pico hardware level constants
 */
pub const PICO_FLASH_SIZE: usize = 4 * 1024 * 1024;

pub const CFG_FLASH_RANGE: Range<u32> = 0x200000..0x202000;

/**
 * Bluetooth configuration constants, used for the configuration wizard
 */
pub const BT_CTRL_SLOTS: usize = 8;

// Only one device should be allowed to write configurations at a time
pub const BT_CONNECTIONS_MAX: usize = 1;

// Minimal number of channels since we just need to write configs to device
// Using two channels for Signal + att
pub const BT_L2CAP_CHANNELS_MAX: usize = 2;
