//! Finds many functions by their names, for tables of them.

use std::ffi::{CStr, c_void};

/// Finds the functions with these names, each of which ends with a zero byte. The first `needed` have to exist, others may
/// be null.
///
/// # Errors
/// If one is missing, with its name.
pub(crate) fn find_all(
    names: &str,
    needed: usize,
    out: &mut [*const c_void],
    find: &mut dyn FnMut(&CStr) -> *const c_void,
) -> Result<(), String> {
    let mut rest = names.as_bytes();
    for (i, to) in out.iter_mut().enumerate() {
        let Ok(name) = CStr::from_bytes_until_nul(rest) else {
            break;
        };
        rest = &rest[name.count_bytes() + 1..];
        *to = find(name);
        if to.is_null() && i < needed {
            return Err(name.to_string_lossy().into_owned() + " is missing");
        }
    }
    Ok(())
}

/// Fills a table, which is `repr(C)` and has nothing but functions: those with the first names, and after `optional`
/// options of those with the others. For use where `unsafe` is explained.
macro_rules! fill {
    ($table:ty, $find:expr, $($name:ident)*, optional $($more:ident)*) => {{
        const N: usize = size_of::<$table>() / size_of::<*const std::ffi::c_void>();
        const NEEDED: usize = [$(stringify!($name)),*].len();
        let names = concat!($(stringify!($name), "\0",)* $(stringify!($more), "\0",)*);
        let mut found = [std::ptr::null(); N];
        $crate::names::find_all(names, NEEDED, &mut found, $find)
            .map(|()| std::mem::transmute::<[*const std::ffi::c_void; N], $table>(found))
    }};
}
pub(crate) use fill;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_found_in_order() {
        let mut asked = Vec::new();
        let mut out = [std::ptr::null(); 3];
        let mut find = |name: &CStr| {
            asked.push(name.to_str().unwrap().to_owned());
            let n = if name == c"c" { 0 } else { asked.len() };
            std::ptr::without_provenance(n)
        };
        assert_eq!(find_all("a\0bb\0c\0", 2, &mut out, &mut find), Ok(()));
        assert_eq!(out.map(|p| p.addr()), [1, 2, 0]);
        let error = find_all("a\0bb\0c\0", 3, &mut out, &mut find);
        assert_eq!(error, Err("c is missing".into()));
        assert_eq!(asked.join(" "), "a bb c a bb c");
    }
}
