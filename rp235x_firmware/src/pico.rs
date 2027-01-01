use core::ops::Range;

use bt_hci::controller::ExternalController;
use cortex_m::interrupt::Mutex;
use cyw43::bluetooth::BtDriver;
use embassy_rp::{
    flash::{Async, Flash},
    peripherals::{FLASH, PIO0},
};
use sequential_storage::{
    cache::{Cache, Uncached},
    map::MapStorage,
};
use trouble_host::{
    Host, HostResources, Stack,
    central::Central,
    peripheral::Peripheral,
    prelude::{DefaultPacketPool, Runner},
};

/**
 * Pico hardware level constants
 */
pub const FLASH_SIZE: usize = 4 * 1024 * 1024;

pub const CFG_FLASH_RANGE: Range<u32> = 0x200000..0x202000;

/**
 * Bluetooth configuration constants, used for the configuration wizard
 */
pub const BLE_CTRL_SLOTS: usize = 8;

// Only one device should be allowed to write configurations at a time
pub const BLE_CONNECTIONS_MAX: usize = 1;

// Minimal number of channels since we just need to write configs to device
// Using two channels for Signal + att
pub const BLE_L2CAP_CHANNELS_MAX: usize = 2;
