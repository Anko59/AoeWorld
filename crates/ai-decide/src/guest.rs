//! The WASM guest ABI: no imports, no pointers the guest trusts. The host asks
//! for an input buffer, writes the observation into it, calls `decide` and
//! reads the orders from the returned address. `misbehave_*` exist only so the
//! isolation tests can prove the host's caps.
use std::cell::RefCell;

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static HOARD: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
}

/// Size the input buffer to `len` bytes and return its address.
#[unsafe(no_mangle)]
pub extern "C" fn input(len: u32) -> u32 {
    INPUT.with(|input| {
        let mut input = input.borrow_mut();
        input.clear();
        input.resize(len as usize, 0);
        input.as_ptr() as u32
    })
}

/// Decide over the observation the host wrote into the input buffer; returns
/// the orders' address, their length is `output_len`. They live until the next call.
#[unsafe(no_mangle)]
pub extern "C" fn decide() -> u32 {
    let orders = INPUT.with(|input| crate::decide(&input.borrow()));
    OUTPUT.with(|out| {
        *out.borrow_mut() = orders;
        out.borrow().as_ptr() as u32
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn output_len() -> u32 {
    OUTPUT.with(|out| out.borrow().len() as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn misbehave_spin(_unused: u32) -> u32 {
    let mut x = 1u32;
    loop {
        x = std::hint::black_box(x.wrapping_mul(3).wrapping_add(1));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn misbehave_hoard(megabytes: u32) -> u32 {
    HOARD.with(|h| {
        for _ in 0..megabytes {
            h.borrow_mut().push(vec![1u8; 1 << 20]);
        }
        h.borrow().len() as u32
    })
}
