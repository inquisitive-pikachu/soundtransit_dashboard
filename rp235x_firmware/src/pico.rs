use core::ops::Range;

use embassy_rp::peripherals::PIO0;

pub const FLASH_SIZE: usize = 4 * 1024 * 1024;

pub const CFG_FLASH_RANGE: Range<u32> = 0x200000..0x202000;

pub type Cyw43Pio = PIO0;
