// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! `skip_serializing_if` helpers: a field is written to a project file only when it differs
//! from its default, so files of older formats stay byte-identical (golden tests).

/// True for `false`.
pub fn is_false(b: &bool) -> bool {
    !*b
}

/// True when the value equals its type's default (zero for the numbers).
pub fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_defaults_are_skipped() {
        assert!(is_false(&false) && !is_false(&true));
        assert!(is_default(&0u8) && is_default(&0i32) && is_default(&0u64));
        assert!(!is_default(&1u8) && !is_default(&-1i32));
    }
}
