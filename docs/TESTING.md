# KPS Counter — testing

How to run the tests and what each group covers. See also [ARCHITECTURE.md](ARCHITECTURE.md)
and [PERFORMANCE.md](PERFORMANCE.md).

## Running them

```powershell
# Unit and integration tests of the whole workspace (no desktop needed):
cargo test --workspace --release --target x86_64-pc-windows-msvc
```

```powershell
# Also the tests with real Raw Input (they inject F22–F24 with SendInput; need an interactive session):
cargo test --workspace --release --target x86_64-pc-windows-msvc -- --include-ignored
```

```powershell
# Only the engine and profiles (kps-core builds on any OS):
cargo test -p kps-core --release
```

- **Release mode** is recommended: the performance regression tests
  (`kps-core/tests/performance.rs`) only run with optimizations, and some randomized tests do
  thousands of steps.
- Tests never touch real profiles: every file test works in its own temporary folder.
- **CI** (`.github/workflows/build.yml`) runs formatting, clippy with `-D warnings` and the whole
  workspace's tests in release mode on Windows on every push, plus clippy and the `kps-core`
  tests on Linux. The `#[ignore]` tests (real Raw Input, real registry, measurements) need an
  interactive desktop or print numbers for a person to read, so they don't run in CI.

## What is covered

| Requirement | Tests |
|---|---|
| Accuracy of the 1 s window | `engine::window_is_exactly_one_second`, `next_change_points_to_oldest_expiry`, `matches_brute_force_on_random_sequences` |
| Individual and simultaneous counting | `engine::counts_per_key_and_simultaneous_presses`, `filter::simultaneous_keys_are_independent`, `raw_input_end_to_end` |
| Auto-repeat, press/release/press | `filter::autorepeat_counts_once`, `press_release_press_counts_twice`, `pipeline::realistic_stream_with_autorepeat_noise_and_unmonitored_keys` |
| Recovery after losing focus | `filter::reconcile_recovers_stuck_key_after_focus_loss`, `reconcile_never_releases_a_key_that_is_still_repeating` |
| Bursts and long sessions | `engine::intense_burst_is_exact_and_does_not_reallocate` (10⁶ events at 2000 KPS), `long_session_is_stable` (12 simulated hours), `raw_input_sustained_1000_kps_loses_nothing` |
| Per-tab statistics | `engine::groups_count_each_press_once_and_match_brute_force`, `group_timestamps_are_incremental_and_match_brute_force` (6000 random steps with regrouping, reordering and resets, checked against a full scan) |
| Mouse | `mouse::*` (buttons, several transitions, standard and high-resolution wheels), `raw_input_mouse_buttons_and_wheel` (real Raw Input) |
| JSON profiles | `preset::parser::json_roundtrip_preserves_configuration_and_memory`, `invalid_fields_fall_back_without_losing_memory`, `rejects_non_presets_damaged_and_newer_files`; `preset::storage::atomic_write_keeps_backup_and_recovers`; `preset::memory::session_merge_does_not_double_count`, `history_is_bounded` |
| Bounded input | `preset::storage::the_largest_profile_fits_well_within_the_size_limit`, `an_oversized_profile_is_not_read_and_the_backup_is_used`; `preset::parser::oversized_lists_are_capped_before_processing` |
| Old formats | `preset::migration::schema1_files_are_migrated_without_losses`, `legacy_ini_is_imported_without_touching_it`; `preset::parser::schema2_presets_get_one_default_tab_without_losing_anything` |
| Grid and drag | `layout::fit_keeps_gaps_and_never_compacts`, `example_num1_num2_num3_move_under_num4_num5_num6`, `moving_into_a_gap_or_swapping_moves_nothing_else`, `random_moves_and_stretches_never_lose_or_overlap_entries` (20,000 moves and stretches from the four sides), `stretching_works_from_the_four_sides`, `stretching_past_the_first_edge_grows_the_grid_on_that_side`, `shrinking_back_removes_the_space_that_stretching_created`, `an_entry_in_the_way_goes_to_the_next_row_or_column`, `dragging_reaches_every_side_and_fractions_of_a_row`, `marks_show_the_target_even_outside_the_area`, `targets_follow_the_cursor`, `targets_snap_to_the_chosen_spacing`, `same_point_always_gives_same_target`, `half_steps_shift_a_row_like_a_real_keyboard`, `stretched_entries_cover_their_quarters_and_keep_the_unit_size`, `tall_entries_never_cover_the_next_lines`; `tabs::stretched_entries_keep_their_size_and_never_overlap`; `preset::parser::older_positions_become_quarters_and_sizes_are_read`, `entries_below_the_start_of_their_line_survive_the_file`; `preset::parser::columns_with_gaps_load_as_saved_and_bad_ones_go_to_the_first_free_cell` |
| Tabs | `tabs::*` (including `new_tab_ids_never_overflow_or_repeat`, `a_new_tab_does_not_reuse_the_id_of_a_removed_one`), `stats::tabs_keep_their_own_stats_and_moved_entries_carry_their_counts`, `preset::memory::tab_memory_takes_its_share_of_each_session_once` |
| Reordering without mixing statistics | `engine::permute_keeps_window_totals_and_max`, `stats::snapshot_for_a_newer_order_never_mixes_entries` |
| Autosave after every press | `preset::autosave::per_press_writes_every_press_in_order`, `per_press_writes_each_press_when_the_disk_keeps_up`, `per_press_bursts_are_grouped_with_bounded_memory` (5000 presses against a slow disk: writes grouped, queue never above 3), `per_press_never_writes_another_profile`, `per_press_file_holds_counts_only`, `per_press_writes_tab_changes_without_new_presses`; `stats::every_reconfiguration_yields_a_newer_record` |
| Save thread failures | `preset::autosave::internal_error_in_the_saver_is_reported_and_the_thread_keeps_working`, `saver_thread_death_is_detected_and_recovered`, `per_press_context_is_written_directly_without_thread`, `per_press_reports_errors_and_respects_off` |
| Persistence failures | `preset::recovery_tests::*` (see below) |
| Interval autosave | `config::interval_conversion_and_limits`, `ui::interval::*` |
| Decimal KPS and timer | `engine::fractional_kps_*`, `ticker::one_millisecond_ticker_reaches_about_1000_hz` |
| Start with Windows | `startup::*`; `real_registry_roundtrip` (`--ignored`, real registry) |
| Several instances | `instances::*` (real child process, 8 simultaneous threads → a single winner, killed process → lock released, different paths → same identity) |
| Profile lock fails closed | `instances::lock_fails_closed_when_exclusion_cannot_be_guaranteed` (another kernel object with the lock's name → the profile can't be locked and isn't opened) |
| Performance regressions | `performance::*` (see [PERFORMANCE.md](PERFORMANCE.md)) |
| Languages | `i18n::every_message_is_translated_with_the_same_placeholders` |
| 2.0 options in the profile | `features::features_roundtrip_and_old_profiles_get_defaults`, `invalid_feature_fields_fall_back_one_by_one`, `heatmap_levels_are_sorted_deduplicated_and_bounded`, `themes_copy_colors_and_keep_heat_thresholds` |
| Tapping test | `tapping::countdown_then_first_press_starts_the_clock`, `tick_finishes_without_more_presses`, `max_kps_uses_an_exact_one_second_window`, `consistency_and_bpm_format`, `duration_limits` |
| Overlay extras | `features::heat_colors_interpolate_between_levels`, `easing_passes_through_intermediate_values`, `default_hands_split_each_line_in_halves`, `hand_balance_uses_marks_and_defaults`, `hold_time_uses_ms_then_seconds_with_two_decimals`, `executable_names_match_without_path_or_case` |
| History and CSV | `history::record_progression_never_goes_down`, `presses_are_grouped_by_local_day`, `csv_files_escape_fields_and_have_headers`; `ui::history::scale_is_round` |
| Images | `assets::names_follow_the_agreed_structure`, `forbidden_characters_become_underscores`, `import_find_replace_and_universal_fallback`, `renaming_a_preset_renames_its_folder_and_files`; `media::gdip::large_images_shrink_without_distortion`, `downscale_averages_areas` |
| Record alert sound | `media::audio::wav_header_is_standard_pcm`, `ogg_vorbis_is_decoded_without_windows_codecs`, `a_file_that_is_not_vorbis_is_rejected` |
| OBS output | `png::*` (CRC/Adler, exact layout, large images in several blocks); `obs::only_local_hosts_are_accepted`, `serves_the_page_and_the_latest_frame_on_localhost_only` (real server on a free port: page, 503 before the first frame, frame, 404, non-local `Host` → 403) |
| Updates | `update::sha256_matches_known_vectors`, `versions_compare_numerically`, `release_json_gives_url_and_hash_from_the_notes`, `log_names_have_no_extension` |

## Checks in the real app (2.0)

Some 2.0 features depend on Windows components (GDI+, Media Foundation, WinHTTP, the foreground
window) and were checked by hand in the real program, with a copy of the `.exe` and a temporary
profiles folder (`--presets-dir`), never real profiles:

- First-run update question; Settings pages *Features* and *Extras*; themes; *Colors and
  levels…*, *Hand of each key…* and *Choose the image of each key…* dialogs.
- Tapping test (validation of the length, countdown, GO, live time, result, click to close,
  saved in `memory.taps`); live graph, hold time, hand balance and heatmap while typing.
- Background PNG, per-key JPG and animated GIF, MP4 with its warning (≈ 4 % CPU of the whole
  machine with a 60 fps video and the heatmap on), universal image, and renaming a profile with
  images (folder and files renamed, images still shown).
- Record alert: flash when beating the record, `.ogg` sound decoded and played; reset shortcut
  assigned, working, not accepted as the hide/show shortcut, and not triggered while assigning a
  shortcut.
- OBS: `/` and `/frame.png` with `curl` (same image as the window), `Host` not local → 403,
  `POST` → 405, port change moves the server.
- History window (three charts) and CSV export.
- Automatic profile switch with a harmless program (Character Map): switches when it comes to the
  front and goes back when leaving it.
- Updates against a local server (`KPS_UPDATE_API=http://127.0.0.1:<port>/…`, only accepted for
  local addresses): wrong SHA-256 → nothing replaced and `update_log\log-upd-KPS-<version>`
  written; correct SHA-256 → `.exe` replaced, `.exe.bak` kept, restart with the same profile.
- Start with Windows on and off (only the `KPS-Counter` values are touched).

## Persistence failures

`kps-core/src/preset/fault.rs` lets a test make a specific step of the atomic write fail for one
file: creating the temporary file, writing it, forcing it to disk, copying the backup or the
final rename, either with a "disk full" error (Windows error 112) or with a delay. Outside the
tests these are plain file operations.

| Scenario | Test | What must hold |
|---|---|---|
| Disk full at each step of the write | `disk_full_at_any_step_keeps_the_saved_data` | For every step: the save fails, the file still holds the last saved state, the backup isn't damaged, no stray temporary files are left, and the next save works. |
| Disk full while saving in the background | `disk_full_while_saving_in_background_is_reported_and_recovers` | The error reaches the interface, the file keeps the previous state, and later saves succeed with the complete totals. |
| Damaged backup | `damaged_backup_never_replaces_good_data` | A truncated `.bak` (failed copy) is never left behind, and a damaged `.bak` never replaces a valid main file. |
| Process dies while writing the temporary file | `process_dies_while_writing_the_temp_file` | A half-written `.tmp` is ignored when loading; the last complete state is opened. |
| Process dies between a save and the hand-over of the session | `crash_between_save_and_commit_never_loses_or_double_counts` | Model-based: 1200 random steps (presses, saves, hand-overs, crashes at random points, more than 100 crashes); after each reopening the file holds exactly the presses of the last complete save: none lost, none counted twice. |

## Load generator

`examples/stress_input.rs` generates input to measure CPU and memory use:

```powershell
cargo run --release --example stress_input -- <events/s> <seconds> [mouse]
```

It injects F24 presses (a key no application uses) at the given rate with `SendInput`; open
KPS Counter with a profile that monitors F24 (`key:0x0076`) so they are counted. With `mouse` it
injects ±1 px mouse movements instead, to measure the cost of having the mouse registered. Don't
run it while a game is running.
