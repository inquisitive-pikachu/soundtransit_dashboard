#![no_std]

use core::ops::Range;

use embassy_rp::{
    bind_interrupts, dma,
    peripherals::{DMA_CH0, DMA_CH1, PIO0, USB},
    pio, usb,
};

pub mod drivers;
pub mod macros;
pub mod setup;

/* ----------------------------------------------------------------------------
 * Pico hardware level constants
 * ----------------------------------------------------------------------------
 */
pub const PICO_FLASH_SIZE: usize = 4 * 1024 * 1024;

pub const CFG_FLASH_RANGE: Range<u32> = 0x200000..0x202000;

/* ----------------------------------------------------------------------------
 * Bluetooth configuration constants
 * ----------------------------------------------------------------------------
 */
pub const BT_CTRL_SLOTS: usize = 8;

pub const BT_CONNECTIONS_MAX: usize = 1;

pub const BT_L2CAP_CHANNELS_MAX: usize = 2;

/* ----------------------------------------------------------------------------
 * Common Types
 * ----------------------------------------------------------------------------
 */
#[allow(non_camel_case_types)]
/// Cyw43 gets access to PIO0, this is a royal PITA to make generic so this is the best option
pub type CYW43_PIO = PIO0;

/* ----------------------------------------------------------------------------
 * Special Embassy setup
 * ----------------------------------------------------------------------------
 */
#[used]
#[unsafe(link_section = ".bi_entries")]
pub static PICOTOOL_ENTRIES: [embassy_rp::binary_info::EntryAddr; 4] = [
    embassy_rp::binary_info::rp_program_name!(c"SoundTransit Bus Dashboard"),
    embassy_rp::binary_info::rp_program_description!(c"Save Your Time"),
    embassy_rp::binary_info::rp_cargo_version!(),
    embassy_rp::binary_info::rp_program_build_attribute!(),
];

bind_interrupts!(pub struct Irqs {
    PIO0_IRQ_0 => pio::InterruptHandler<PIO0>;
    DMA_IRQ_0 => dma::InterruptHandler<DMA_CH0>, dma::InterruptHandler<DMA_CH1>;
    USBCTRL_IRQ => usb::InterruptHandler<USB>;
});
