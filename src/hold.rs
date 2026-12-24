//! Locks that keep working after a panic elsewhere. One failed thread would otherwise make
//! every later use of the data it held panic too, and take the whole app down.
use std::sync::{Mutex, MutexGuard};

pub trait Hold<T> { fn hold(&self) -> MutexGuard<'_, T>; }
impl<T> Hold<T> for Mutex<T> {
    fn hold(&self) -> MutexGuard<'_, T> { self.lock().unwrap_or_else(|e| e.into_inner()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_panic_while_holding_doesnt_spread() {
        let shared = std::sync::Arc::new(Mutex::new(1));
        let other = shared.clone();
        assert!(std::thread::spawn(move || { let _held = other.hold(); panic!("expected in this test"); }).join().is_err());
        *shared.hold() += 1;
        assert_eq!(*shared.hold(), 2);
    }
}
