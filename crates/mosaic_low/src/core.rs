//! The functions and variables of the core that the low form names.
//!
//! The core is the C library in `mosaic_c/runtime`. What starts with `mosc_` is in `direct.c` and
//! `direct_json.c` of `mosaic_cranelift`: functions that are only
//! in headers, and those that take or give a struct, in a form that can be called.

use crate::form::{Num, Pass, Sign};

/// Hands the table to a macro. `own` is a pointer whose owner goes along, and `u8` and `u16` have no sign.
#[macro_export]
macro_rules! core_table {
    ($go:ident) => {
        $go! {
            functions {
                mos_free(ptr, i64);
                mos_free_deep(ptr, ptr, ptr);
                mosc_box_new(i64) -> own;
                mos_print(ptr);
                mos_cli_given() -> own;
                mos_cli_fact(u8) -> u8;
                mos_cli_put(ptr, u8);

                mos_list_new(i32, i32) -> own;
                mos_list_free(ptr, ptr);
                mos_list_own(own, i32, ptr) -> own;
                mos_list_concat(own, ptr, ptr) -> own;
                mos_list_slice(own, i32, i32, ptr) -> own;
                mos_list_repeat(ptr, i32, ptr) -> own;
                mos_list_open(ptr, i32, ptr, i32) -> ptr;
                mos_list_close(ptr, i32, i32);

                mos_map_new(i32, ptr) -> own;
                mos_map_free(ptr, ptr);
                mosc_map_get(ptr, ptr, ptr) -> ptr;
                mosc_map_open(ptr, ptr, ptr, ptr) -> ptr;
                mosc_map_put(own, ptr, ptr, ptr) -> own;
                mosc_map_remove(ptr, ptr, ptr, ptr) -> u8;
                mosc_map_list(ptr, u8, ptr) -> own;
                mosc_map_eq(ptr, ptr, ptr, ptr) -> u8;
                mosc_map_hash(ptr, ptr, ptr) -> i32;

                mos_fn_free(ptr);
                mosc_fn_new(ptr) -> own;

                mosc_str_free(ptr);
                mos_str_from(ptr, i32) -> own;
                mosc_str_extend(own, ptr, i32) -> own;
                mos_str_of_char(i32) -> own;
                mos_str_of_i64(i64) -> own;
                mosc_str_eq(ptr, ptr) -> u8;
                mosc_str_eq_some(ptr, ptr) -> u8;
                mosc_str_order(ptr, ptr) -> i32;
                mos_str_hash(ptr) -> i32;
                mosc_str_hash_some(ptr) -> i32;
                mos_str_slice(ptr, i32, i32) -> own;
                mosc_str_index_of(ptr, ptr, ptr, i32);
                mos_str_replace(ptr, ptr, ptr) -> own;
                mos_str_trim(ptr) -> own;
                mos_str_upper(ptr) -> own;
                mos_str_lower(ptr) -> own;
                mos_str_fixed(f64, i32, i32) -> own;
                mos_str_chars(ptr) -> own;
                mos_str_from_chars(ptr) -> own;
                mos_str_to_bytes(ptr) -> own;
                mos_str_from_bytes(ptr) -> own;
                mos_str_split(ptr, ptr) -> own;
                mos_str_graphemes(ptr) -> own;
                mos_strs_join(ptr, ptr) -> own;
                mosc_i32_parse(ptr, ptr);
                mosc_i64_parse(ptr, ptr);
                mosc_f64_parse(ptr, ptr);
                mos_str_cells(ptr) -> i32;
                mosc_char_next(ptr) -> i32;
                mos_char_is_space(i32) -> u8;
                mos_char_is_letter(i32) -> u8;
                mosc_char_from_code(ptr, i32);

                mosc_json_encode(ptr, ptr, u8, u8) -> own;
                mosc_json_decode(ptr, ptr, u8, ptr, ptr) -> u8;
                mosc_holds(ptr, ptr) -> u8;

                mosc_truncate(f64, i32) -> i32;
                mosc_round(f64, i32) -> i32;
                mosc_floor_i32(f64, i32) -> i32;
                mosc_ceil(f64, i32) -> i32;
                mosc_fmod(f64, f64) -> f64;
                mosc_i32_from(ptr, f64);
                mosc_i64_from(ptr, f64);
                mos_bytes_scale(i64, f64, u8, i32) -> i64;
                mosc_hash_u64(i64) -> i32;
                mosc_hash_f64(f64) -> i32;
                mosc_saturating_add_i64(i64, i64) -> i64;
                mosc_saturating_sub_i64(i64, i64) -> i64;
                mosc_saturating_add_u64(i64, i64) -> i64;
                mosc_saturating_sub_u64(i64, i64) -> i64;
                mosc_f64_bits(f64) -> i64;
                mosc_f64_of_bits(i64) -> f64;
                mosc_f32_bits(f32) -> i32;
                mosc_f32_of_bits(i32) -> f32;
                mosc_fma(f64, f64, f64) -> f64;
                mosc_fmaf(f32, f32, f32) -> f32;

                mos_instant_iso(f64) -> own;
                mosc_instant_parse(ptr, ptr);
                mos_date_iso(i32, i32, i32) -> own;
                mosc_date_parse(ptr, ptr);
                mos_time_iso(i32, i32, i32) -> own;
                mosc_time_parse(ptr, ptr);

                mos_color_hex(i32) -> own;
                mosc_color_parse(ptr, ptr);
                mosc_color_from_channels(i32, i32, i32, i32) -> i32;
                mos_color_lightness(i32) -> f64;
                mos_color_chroma(i32) -> f64;
                mos_color_hue(i32) -> f64;
                mos_color_covered(i32, i32) -> i32;
                mos_color_mix(i32, i32, f64) -> i32;
                mos_color_contrast(i32, i32) -> f64;
                mos_oklch(f64, f64, f64, f64) -> i32;

                mos_locale_tag(ptr, ptr) -> own;
                mos_locale_name(ptr, ptr) -> own;
                mos_locale_right_to_left(ptr, ptr) -> u8;
                mos_locale_has_24_hours(ptr, ptr) -> u8;
                mos_locale_first_weekday(ptr, ptr) -> i32;
                mos_locale_is_weekend(i32, ptr, ptr) -> u8;
                mos_number_text(ptr, ptr, ptr) -> own;
                mos_percent_text(ptr, ptr, ptr) -> own;
                mos_compact_text(ptr, ptr, ptr) -> own;
                mos_money_text(ptr, ptr, ptr, ptr) -> own;
                mos_unit_text(ptr, ptr, i32, ptr, ptr) -> own;
                mos_duration_text(f64, i32, i32, ptr, ptr) -> own;
                mos_date_text(i32, i32, i32, i32, ptr, ptr) -> own;
                mos_dates_text(i32, i32, i32, i32, i32, i32, i32, ptr, ptr) -> own;
                mos_time_text(i32, i32, i32, u8, ptr, ptr) -> own;
                mos_times_text(i32, i32, i32, i32, ptr, ptr) -> own;
                mos_moment_text(i32, i32, i32, i32, i32, i32, ptr, ptr) -> own;
                mos_weekday_text(i32, i32, ptr, ptr) -> own;
                mos_month_text(i32, i32, ptr, ptr) -> own;
                mos_ago_text(f64, i32, i32, i32, i32, i32, i32, i32, ptr, ptr) -> own;
                mos_days_ago_text(i32, i32, i32, i32, i32, i32, i32, ptr, ptr) -> own;
                mos_list_text(ptr, u8, ptr, ptr) -> own;
                mos_read_number(ptr, ptr, ptr) -> own;
                mos_decimal(f64, i32) -> own;
                mos_money_digits(ptr) -> i32;
            }
            stops {
                mos_stop(ptr, ptr, i64, i32);
                mos_stop_overflow(i32);
                mos_stop_zero(i32);
                mos_stop_shift(i32);
                mos_stop_deep(i32);
                mos_stop_index(i32, i32, i32);
            }
            variables {
                mos_stack_end
                mos_no_text
                mos_no_items
                mos_no_entries
            }
        }
    };
}

/// What the words in the table mean.
#[allow(non_upper_case_globals)]
mod pass {
    use super::{Num, Pass};

    const fn plain(num: Num, signed: bool) -> Pass {
        Pass {
            num,
            signed,
            owner: false,
        }
    }
    pub const ptr: Pass = plain(Num::Ptr, false);
    pub const u8: Pass = plain(Num::I8, false);
    pub const i32: Pass = plain(Num::I32, true);
    pub const i64: Pass = plain(Num::I64, true);
    pub const f32: Pass = plain(Num::F32, false);
    pub const f64: Pass = plain(Num::F64, false);
    pub const own: Pass = Pass { owner: true, ..ptr };
}

macro_rules! define {
    (
        functions { $($f:ident($($p:ident),*) $(-> $r:ident)?;)* }
        stops { $($s:ident($($q:ident),*);)* }
        variables { $($v:ident)* }
    ) => {
        /// A function or variable of the core. Each has the name that it has in C.
        #[allow(non_camel_case_types, missing_docs)]
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum Core { $($f,)* $($s,)* $($v,)* }

        impl Core {
            /// Its name in C.
            pub const fn name(self) -> &'static str {
                match self { $(Self::$f => stringify!($f),)* $(Self::$s => stringify!($s),)* $(Self::$v => stringify!($v),)* }
            }
            /// What it takes and gives, if it is a function.
            pub fn sign(self) -> Option<Sign> {
                #[allow(unused_mut, unused_assignments)]
                match self {
                    $(Self::$f => {
                        let mut result = None;
                        $(result = Some(pass::$r);)?
                        Some(Sign { params: vec![$(pass::$p),*], result })
                    })*
                    $(Self::$s => Some(Sign { params: vec![$(pass::$q),*], result: None }),)*
                    $(Self::$v => None,)*
                }
            }
            /// Whether it is a function that never returns.
            pub const fn stops(self) -> bool {
                matches!(self, $(Self::$s)|*)
            }
        }
    };
}
core_table!(define);
