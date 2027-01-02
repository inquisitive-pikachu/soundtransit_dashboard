/**
 * Initialize a static cell inline without the need to do this silly define -> init steps everywhere.
 * 
 * ### Note
 * 
 * This is technically already in static_cell but needs rust nightly for type inference, just do it 
 * here since its small and I want to use stable rust.
 */
#[macro_export]
macro_rules! make_static {
    ($t:ty, $val:expr) => {{
        static STATIC_CELL: static_cell::StaticCell<$t> = static_cell::StaticCell::new();
        let static_ref: &'static mut $t = STATIC_CELL.init($val);
        static_ref
    }};
}
