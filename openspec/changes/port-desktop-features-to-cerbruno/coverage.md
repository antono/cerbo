# Coverage of the spec

Which test proves which scenario of `specs/native-desktop-ui/spec.md`. Of 71 scenarios, 68 have a test that proves them and 3 have no test; the reasons are below the table. One of these three was checked by hand.

A test counts only if its text was read beside the scenario. Results are those of the last full run of 2026-12-31: all 1282 tests passed. File names are relative to `cerbruno/`.

Many requirements also name older specs. Their single behaviours are the entries of `parity/`, and the `parity` program counts those (section 6.3 of the design). This table is about the scenarios written here.

| Requirement | Scenario | Test |
|---|---|---|
| Object tree | Stored order | `crates/tree/tests/features/rows.rs` folders_come_before_objects_in_the_order_of_names_and_the_stored_order_first |
|  | Database | `crates/tree/tests/features/rows.rs` every_object_but_a_view_has_a_row_that_names_its_type_and_opens_it<br>`crates/shell/tests/open.rs` an_object_opens_in_the_viewer_of_its_kind<br>`tests/app_git.rs` quitting_with_everything_unsaved_loses_nothing |
|  | Attachment without a viewer | `crates/shell/tests/open.rs` a_file_without_a_viewer_opens_in_its_own_program |
| Live preview | Syntax hidden | `crates/write/tests/preview.rs` syntax_is_hidden_away_from_the_caret |
|  | Caret enters the line | `crates/write/src/preview/tests.rs` only_the_touched_element_shows_its_syntax |
|  | Caret touches the element | `crates/write/src/preview/tests.rs` only_the_touched_element_shows_its_syntax<br>`crates/write/tests/preview.rs` syntax_is_hidden_away_from_the_caret |
|  | Syntax inside code | `crates/write/src/preview/tests.rs` code_blocks_keep_their_text |
|  | Caret in a table | `crates/write/tests/drawn.rs` a_table_is_a_grid_until_the_caret_is_in_it |
| Specs shared with the desktop app | A deliberate difference | **none** |
| Window, navigation and dialogs | Toolbar without the page path | `crates/find/tests/windows.rs` the_bar_has_its_controls_in_order<br>`crates/shell/tests/frame.rs` the_title_names_the_page_and_the_vault |
|  | Tab in a confirmation | `crates/shell/tests/frame.rs` the_keyboard_answers_a_question |
| Window border | Resize without a system frame | **none** |
| Shortcuts and commands | Letter key while typing | `tests/app_pages.rs` letters_typed_in_a_page_are_no_commands |
|  | Letter key while reading | `crates/tree/tests/features/changing.rs` a_page_is_renamed_from_the_menus_and_with_r |
| Look and themes | Switch the theme | `crates/find/tests/windows.rs` the_theme_flips_from_the_keys_and_the_menu<br>`crates/shell/tests/frame.rs` the_theme_follows_the_system_until_the_person_chooses |
| Sidebar and views | Drag into a folder | `crates/tree/tests/features/moving.rs` a_dragged_page_lands_before_after_or_inside |
| Escape leaves the tree | Escape after Tab | `crates/tree/tests/features/rows.rs` escape_leaves_a_tree_with_rows_and_tab_one_without |
|  | Tree without rows | `crates/tree/tests/features/rows.rs` escape_leaves_a_tree_with_rows_and_tab_one_without |
| Creating, deleting and restoring objects | Delete a page | `crates/tree/tests/features/changing.rs` deleting_asks_truthfully_and_goes_on_with_the_first_page |
|  | Empty the trash | `crates/tree/tests/features/trash.rs` the_trash_is_emptied_only_after_a_yes |
| Typing ahead goes into the new page | Typing right after Ctrl+N | `tests/app_pages.rs` what_is_typed_after_ctrl_n_waits_for_a_slow_disk<br>`tests/app_pages.rs` what_is_typed_right_after_ctrl_n_goes_into_the_new_page |
|  | The page cannot be made | `crates/shell/tests/ahead.rs` what_was_typed_for_a_page_that_is_not_made_is_shown |
| Missing headings are not added | Save without a heading | `tests/app_pages.rs` a_page_without_a_heading_is_saved_as_it_is |
| Temporary objects | Another app still shows one | `crates/backend/tests/start.rs` temporary_objects_stay_while_another_app_shows_them |
| Write mode | Pick a page after a bracket | `crates/write/tests/pickers.rs` an_object_is_chosen_with_the_keys |
|  | Address picker opens at once | `crates/write/tests/pickers.rs` an_address_is_completed_and_the_words_stay |
| Reading and writing | First page after the start | `tests/app_pages.rs` typing_in_a_page_that_is_read_changes_nothing |
|  | Switch and open another page | `tests/app_offline.rs` pages_are_written_without_the_daemon |
| Reading mode | Tick a task while reading | `crates/read/tests/reading.rs` a_box_is_ticked_and_saved_at_once |
| Raw HTML is shown as text | HTML in a page | `crates/read/tests/markdown.rs` markdown_is_drawn_and_not_its_marks |
| Following links | Link to a page | `crates/read/tests/links.rs` a_link_by_id_opens_the_object |
|  | Link to nothing | `crates/read/tests/markdown.rs` links_to_nothing_look_broken<br>`crates/read/tests/links.rs` a_link_by_id_opens_the_object |
| Only cerbo links are internal links | Double brackets in a page | `crates/read/tests/markdown.rs` double_brackets_are_plain_text<br>`crates/write/tests/preview.rs` a_link_shows_whether_it_leads_somewhere |
|  | Double brackets while typing | `crates/write/tests/pickers.rs` a_bracket_is_not_always_a_link |
| Outside changes to the open page | Escape changes nothing | `crates/read/tests/changes.rs` escape_and_a_click_beside_change_nothing<br>`crates/read/tests/changes.rs` the_notice_still_lets_choose |
|  | No unsaved edits | `crates/read/tests/changes.rs` without_a_draft_the_editor_takes_it_silently<br>`crates/read/tests/reading.rs` a_page_changed_by_another_program_is_shown_anew |
| The question does not take typing | Typing goes on | `crates/read/tests/changes.rs` typing_goes_on_under_the_question |
|  | Enter in the comparison | `crates/read/tests/changes.rs` enter_in_the_diff_changes_nothing |
|  | Undo a loaded version | `crates/read/tests/changes.rs` a_loaded_version_can_be_undone |
| The open object disappears | Removed while one types | `crates/shell/tests/frame.rs` it_is_said_when_the_open_page_disappears |
| Undo in steps | Two pauses | `crates/write/tests/editor.rs` a_pause_ends_the_step_that_undo_takes_back |
| A page that cannot be saved | The folder cannot be written | `crates/write/tests/editor.rs` the_ways_out_stay_on_the_screen_under_a_long_error |
|  | Deleted elsewhere | `crates/write/tests/editor.rs` a_page_deleted_elsewhere_comes_back_with_what_was_typed |
|  | Give the text up | `crates/write/tests/editor.rs` a_text_that_cannot_be_saved_can_be_given_up<br>`crates/shell/tests/leaving.rs` a_page_that_is_gone_can_be_left |
| Leaving waits for saves | A save fails | `tests/app_pages.rs` a_page_changed_elsewhere_stays_open_until_the_person_decides<br>`crates/shell/tests/contract.rs` a_feature_that_cannot_save_stops_leaving |
|  | Closing with a text that cannot be saved | `crates/shell/tests/leaving.rs` closing_with_a_text_that_cannot_be_saved_asks |
|  | Quit with an unsaved canvas | `crates/data/tests/data/canvas.rs` closing_the_window_saves_the_canvas<br>`tests/app_git.rs` quitting_with_everything_unsaved_loses_nothing |
| Messages leave the work alone | Press on a message over a question | `crates/shell/tests/messages.rs` a_press_on_a_message_is_not_one_beside_the_dialog |
|  | Narrow window | `crates/shell/tests/messages.rs` messages_leave_the_buttons_of_a_question_free |
| Search, links and queries | Index in use | `crates/find/tests/links.rs` the_index_is_asked_once_and_only_when_the_tab_shows |
| Links given at start | Link to another vault | `tests/smoke.rs` a_link_opens_its_object_in_its_vault<br>`crates/find/tests/windows.rs` a_link_given_at_the_start_opens_in_its_vault |
|  | Links of other programs | **none** |
| Managing vaults | A folder that is no vault | `crates/vaults/tests/adding.rs` a_folder_that_is_no_vault_stays_out_of_the_list |
|  | A vault that takes long to read | `crates/vaults/tests/selector.rs` the_window_says_that_another_vault_is_opening |
| A damaged vault does not look empty | Damaged cerbo.toml | `tests/app_pages.rs` a_vault_with_a_damaged_file_does_not_look_empty<br>`crates/backend/tests/open.rs` a_vault_with_a_damaged_file_is_refused_with_the_reason |
|  | Damaged order of the tree | `crates/tree/tests/features/rows.rs` a_tree_that_cannot_be_read_says_so_and_is_read_again |
| Databases and canvases | Edit a cell | `crates/data/tests/data/cells.rs` keys_and_mouse_edit_like_in_a_spreadsheet<br>`crates/data/tests/data/cells.rs` what_does_not_fit_stays_in_the_field |
|  | A value that does not fit | `crates/data/tests/data/cells.rs` what_does_not_fit_stays_in_the_field |
| No cell is cut off | Row that is too long | `crates/data/tests/data/rows.rs` a_row_with_too_many_cells_is_not_cut_off |
| A failed canvas save keeps the changes | The folder cannot be written | `crates/data/tests/data/canvas.rs` a_save_that_fails_keeps_the_change |
|  | Changed elsewhere | `crates/data/tests/data/canvas.rs` a_canvas_changed_elsewhere_gets_our_change_too |
|  | Both changed one text | `crates/data/tests/data/canvas.rs` a_text_replaced_by_ours_is_told |
| Delete acts on what is selected | Delete on a cell | `crates/data/tests/data/cells.rs` delete_empties_the_selected_cell_and_not_the_vault |
|  | Delete on a card | `crates/data/tests/data/canvas.rs` the_keys_are_about_the_selected_card_and_not_the_canvas<br>`crates/data/tests/data/canvas.rs` cards_are_deleted_with_their_edges |
| PDF files open outside | Open a PDF | `crates/shell/tests/open.rs` a_file_without_a_viewer_opens_in_its_own_program<br>`crates/read/tests/pictures.rs` the_tab_lists_the_files_of_the_page |
| Ontologies without a drawn schema | Open an ontology | `crates/git/tests/ontology.rs` classes_stand_below_their_parents<br>`crates/git/tests/ontology.rs` a_card_shows_what_is_around_a_term |
| Agent sessions | Approve a change | `crates/agent/tests/tab/approvals.rs` an_approved_change_is_applied_and_shown |
| Agent settings | A stored key stays hidden | `crates/vaults/tests/agilo.rs` a_stored_key_is_masked_and_can_go |
| An API key stays with its server | Another server without a key | `crates/vaults/tests/agilo.rs` a_stored_key_goes_to_no_other_server |
| Git | Typing during a sync | `tests/app_git.rs` what_is_typed_during_a_sync_is_saved_after_it<br>`tests/app_git.rs` a_sync_that_changes_the_open_page_asks_which_text_to_keep |
| One daemon for all clients | Daemon cannot start | `tests/app_offline.rs` pages_are_written_without_the_daemon |

## Requirements of the base spec that this change does not modify

`openspec/specs/native-desktop-ui/spec.md` has five more requirements. They still bind `cerbruno`. Of their 8 scenarios, 7 have a test that proves them and 1 has no test.

| Requirement | Scenario | Test |
|---|---|---|
| Lives beside the current desktop app | Both apps on one vault | none; checked by hand, see below |
| Open a vault | Vault given | `tests/app_pages.rs` clicking_a_page_opens_it<br>`src/args.rs` a_vault_a_page_and_a_link_are_understood |
|  | Not a vault | `tests/app_pages.rs` a_folder_that_is_not_a_vault_says_so |
| The text is never rewritten | Unusual formatting survives | `crates/write/tests/preview.rs` the_text_is_never_changed_by_what_is_shown<br>`crates/backend/tests/session.rs` a_save_changes_only_what_was_typed |
| Safe saving | Typing pauses | `tests/app_pages.rs` typing_is_saved_after_a_pause |
|  | Changed elsewhere | `tests/app_pages.rs` a_page_changed_elsewhere_stays_open_until_the_person_decides |
|  | Leaving a page | `tests/app_pages.rs` leaving_a_page_saves_it |
| Rendering without a display | Snapshot | `tests/smoke.rs` a_picture_of_the_window_is_not_empty_in_either_theme |

## Scenarios without a test

- **A deliberate difference** (Specs shared with the desktop app): a rule for reading the specs, not a behaviour of its own. Each deliberate difference is a requirement here and has its own row.
- **Resize without a system frame** (Window border): needs a real compositor, which the virtual display of the tests does not have. To be done by hand (task 10.6, shell-37).
- **Links of other programs** (Links given at start): `cerbruno` has no code that registers it, and which program opens a link is a setting of the desktop, which no test touches.
- **Both apps on one vault** (Lives beside the current desktop app): no test starts `cerbo-desktop`. The nearest is `tests/smoke.rs` two_windows_on_one_vault_see_each_other, with two windows of `cerbruno`. Checked by hand on 2026-12-31 with both release builds side by side: both showed the objects of the vault, a text typed in either was saved and appeared in the other, and the same daemon process served both, also after `cerbruno` was closed. `cerbo-desktop` was started first; the other order was not tried.

## Parts of requirements without a scenario of their own

Tested, although no scenario names them:

- No two commands share a shortcut: `tests/app_pages.rs` no_two_actions_share_keys.
- A click outside the question changes nothing: `crates/read/tests/changes.rs` escape_and_a_click_beside_change_nothing.
- What is typed while the next object or vault is read is saved: `crates/shell/tests/leaving.rs` what_is_typed_while_another_page_loads_is_saved, what_is_typed_while_another_vault_loads_is_saved.
- A page the person just created opens for writing: `crates/tree/tests/features/changing.rs` ctrl_n_makes_one_note_at_once_even_over_a_dialog.
- A diagram that cannot be drawn shows its source: `crates/read/tests/markdown.rs` a_broken_diagram_shows_why_and_its_source.
- A save that takes longer than five seconds stops leaving, with the reason: `crates/tree/tests/features/changing.rs` a_write_that_failed_after_the_wait_does_not_keep_the_next_page_closed.
- A pasted file that is still being stored is waited for: `crates/write/tests/attach.rs` a_pasted_picture_is_linked_before_the_window_closes, a_pasted_picture_is_linked_before_another_vault_opens.
- Raw HTML in a message of the agent is shown as text: `crates/agent/tests/tab/feed.rs` an_answer_is_markdown_that_can_be_copied.
- Another field keeps its text while a page is made: `crates/shell/tests/ahead.rs` another_field_keeps_its_keys_meanwhile.
- A page asked for in the search gets what is typed next: `tests/app_pages.rs` what_is_typed_after_search_waits_for_a_slow_disk.
- Escape closes the floating tree of a narrow window: `crates/tree/tests/features/rows.rs` escape_in_the_drawer_of_a_narrow_window_closes_it.
- The bar says that the page stays open, and its buttons stay on the screen: `crates/write/tests/editor.rs` the_ways_out_stay_on_the_screen_under_a_long_error.
- A deleted page offers to copy the text: `crates/write/tests/editor.rs` a_page_deleted_elsewhere_comes_back_with_what_was_typed.
- A press on a message does not reach the page: `crates/shell/tests/messages.rs` a_press_on_a_message_does_not_reach_the_page.
- An error stays until it is closed, and the same message is shown once: `crates/shell/tests/frame.rs` a_message_goes_away_and_an_error_stays, `crates/shell/tests/messages.rs` the_same_message_stands_there_once.
- A canvas change without a place is told: `crates/data/tests/data/canvas.rs` a_change_without_a_place_stops_leaving_once.
- The daemon goes on when the window closes: `tests/smoke.rs` the_daemon_is_started_and_outlives_the_window.

Not tested:

- The link pickers list objects other than notes (Write mode). The tests of the pickers have only notes.
- There is no Schema view and no button for it (Ontologies without a drawn schema).
- Commit and sync say that they are unavailable without the daemon, and why (One daemon for all clients). Only the commit at quit is tested.
- Messages beside the dialogs of features (Messages leave the work alone). Only the questions of the window itself are tested. A tall dialog in a narrow window can still be covered at its top.
- Moving the window and its rounded corners (Window border). By hand, as resizing.
