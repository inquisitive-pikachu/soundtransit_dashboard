/**
 * Initialize a static cell inline without the need to do this silly define -> init steps everywhere
 */
#[macro_export]
macro_rules! make_static {
    ($t:ty, $val:expr) => {{
        static STATIC_CELL: static_cell::StaticCell<$t> = static_cell::StaticCell::new();
        let static_ref: &'static mut $t = STATIC_CELL.init($val);
        static_ref
    }};
}
