#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

# Lints that still have hits in older ensembly code; remove one per cleanup PR.
PENDING=(
  missing_docs clippy::missing_errors_doc clippy::print_stdout clippy::unwrap_used
  clippy::as_conversions clippy::doc_markdown clippy::fn_params_excessive_bools
  unreachable_pub clippy::exhaustive_enums clippy::print_stderr clippy::map_unwrap_or
  clippy::redundant_closure_for_method_calls clippy::cast_possible_truncation
  clippy::needless_pass_by_value clippy::format_push_string clippy::assert_is_empty
  clippy::cast_precision_loss clippy::redundant_clone clippy::unnecessary_debug_formatting
  clippy::cast_lossless clippy::uninlined_format_args clippy::match_same_arms
  clippy::too_many_lines missing_debug_implementations clippy::unreadable_literal
  clippy::ref_option clippy::cast_possible_wrap clippy::missing_panics_doc
  clippy::unnecessary_wraps clippy::assigning_clones
  clippy::cast_sign_loss
  clippy::missing_assert_message clippy::string_add clippy::default_trait_access
  elided_lifetimes_in_paths clippy::single_match_else clippy::single_char_pattern
  clippy::unnested_or_patterns clippy::manual_let_else clippy::bool_to_int_with_if
  clippy::many_single_char_names clippy::similar_names
  clippy::case_sensitive_file_extension_comparisons clippy::items_after_statements
  clippy::undocumented_unsafe_blocks clippy::manual_assert_eq clippy::large_stack_arrays
  clippy::manual_is_variant_and clippy::stable_sort_primitive clippy::ignored_unit_patterns
  clippy::format_collect clippy::explicit_into_iter_loop clippy::if_not_else
  clippy::range_plus_one clippy::used_underscore_binding clippy::manual_string_new
  clippy::cloned_instead_of_copied clippy::struct_excessive_bools
  clippy::struct_field_names clippy::float_cmp clippy::option_option clippy::implicit_clone
  clippy::return_self_not_must_use clippy::nonminimal_bool clippy::needless_continue
  clippy::semicolon_if_nothing_returned clippy::manual_midpoint
  clippy::trivially_copy_pass_by_ref clippy::naive_bytecount
)
allow=()
for l in "${PENDING[@]}"; do allow+=(-A "$l"); done

# No args: whole workspace, then again with every feature (includes localmodel).
# Args are extra cargo clippy selectors, for a job that must use this same pending set.
if [ $# -eq 0 ]; then
  cargo clippy --locked --workspace --all-targets -- -D warnings "${allow[@]}"
  cargo clippy --locked --workspace --all-targets --all-features -- -D warnings "${allow[@]}"
else
  cargo clippy --locked "$@" -- -D warnings "${allow[@]}"
fi

dir_args=(crates)
if grep -rPzl '#!?\[(?:cfg_attr\([^\]]*?)?allow\(' "${dir_args[@]}"; then
  echo "error: no #[allow]: fix or delete the code" >&2
  exit 1
fi
if grep -rPzl '#!?\[(?:cfg_attr\([^\]]*?)?(?:expect|warn)\([^\]]*?\b(?:dead_code|unused)' "${dir_args[@]}"; then
  echo "error: dead_code and unused must be fixed, not expected or downgraded" >&2
  exit 1
fi

cargo machete --with-metadata
