use super::*;
use crate::api::schema::AgentStatus;
use crate::client::endpoint::{
    ClientEndpointId, ClientEndpointStatus, ProfileId, SavedSshEndpoint,
};
use crate::input::{KeybindAction, KeybindMatch};
use crossterm::event::{KeyModifiers, MouseButton, MouseEventKind};

fn remote_profile() -> SavedSshEndpoint {
    SavedSshEndpoint {
        id: ProfileId::parse("0123456789abcdef0123456789abcdef").unwrap(),
        label: "Build".into(),
        target: "dev@build.example".into(),
        session: "agents".into(),
        enabled: true,
    }
}

fn hidden_spaces_config() -> Config {
    let mut config = Config::default();
    config.ui.sidebar_show_spaces = false;
    config
}

fn make_agent(pane_id: &str, name: &str, status: AgentStatus, focused: bool) -> ClientShellAgent {
    ClientShellAgent {
        pane_id: pane_id.into(),
        workspace_id: "ws_1".into(),
        tab_id: "tab_1".into(),
        name: Some(name.into()),
        display_agent: None,
        agent: Some("claude".into()),
        title: None,
        terminal_title: None,
        terminal_title_stripped: None,
        agent_status: status,
        state_change_seq: 1,
        state_labels: Vec::new(),
        tokens: Vec::new(),
        focused,
    }
}

fn snapshot_with_agents(count: usize) -> ClientShellSnapshot {
    let mut snap = snapshot();
    snap.workspaces.push(ClientShellWorkspace {
        workspace_id: "ws_2".into(),
        active_tab_id: "tab_2".into(),
        new_workspace_cwd: "/repo-2".into(),
        number: 2,
        label: "second".into(),
        custom_label: false,
        branch: Some("dev".into()),
        git_ahead_behind: None,
        tokens: Vec::new(),
        worktree: None,
        focused: false,
        agent_status: AgentStatus::Idle,
    });
    snap.agents = (1..=count)
        .map(|i| {
            make_agent(
                &format!("pane_{i}"),
                &format!("agent-{i}"),
                if i % 2 == 0 {
                    AgentStatus::Working
                } else {
                    AgentStatus::Idle
                },
                i == 1,
            )
        })
        .collect();
    snap.panes = (1..=count)
        .map(|i| ClientShellPane {
            pane_id: format!("pane_{i}"),
            focused: i == 1,
            ..snap.panes[0].clone()
        })
        .collect();
    snap
}

fn state_with_config(
    config: &Config,
    multi_endpoint: bool,
    agents_per_endpoint: usize,
) -> (ClientShellState, Option<ClientEndpointId>) {
    let mut state = ClientShellState::new(ClientShellConfig::from_config(config));
    let remote_id = if multi_endpoint {
        let profile = remote_profile();
        let id = ClientEndpointId::Ssh(profile.id.clone());
        state.set_endpoint_catalog(&[profile]);
        state.set_endpoint_status(&id, ClientEndpointStatus::Online);
        let mut remote = snapshot_with_agents(agents_per_endpoint);
        remote.boot_id = "remote-boot".into();
        for agent in &mut remote.agents {
            agent.focused = false;
        }
        state.set_endpoint_snapshot(&id, Box::new(remote));
        Some(id)
    } else {
        None
    };
    state.set_snapshot(Box::new(snapshot_with_agents(agents_per_endpoint)));
    state.set_pane_surface(surface());
    (state, remote_id)
}

fn frame_rows(frame: &crate::client::frame_output::ComposedFrame) -> Vec<String> {
    frame
        .cells
        .chunks(frame.width as usize)
        .map(|row| row.iter().map(|cell| cell.symbol.as_str()).collect())
        .collect()
}

fn sidebar_row_text(
    frame: &crate::client::frame_output::ComposedFrame,
    row: u16,
    width: u16,
) -> String {
    let start = usize::from(row) * usize::from(frame.width);
    frame.cells[start..start + usize::from(width)]
        .iter()
        .map(|cell| cell.symbol.as_str())
        .collect()
}

#[test]
fn hidden_spaces_expanded_single_and_multi_endpoint_layout_and_hits() {
    for multi in [false, true] {
        let config = hidden_spaces_config();
        let (mut state, _) = state_with_config(&config, multi, 3);
        let rows = 24u16;
        let frame = state.compose(100, rows).expect("composed frame");
        let sidebar_w = state.hits.sidebar_divider.x + 1;
        assert_eq!(sidebar_w, config.ui.sidebar_width);

        // Row 0 is the " agents" header directly (no top horizontal divider, no spaces/machines).
        let row0 = sidebar_row_text(&frame, 0, sidebar_w);
        assert!(row0.starts_with(" agents"), "multi={multi} row0={row0:?}");
        assert!(row0.contains("grouped"), "multi={multi} row0={row0:?}");
        assert!(!row0.contains('─'), "multi={multi} row0={row0:?}");

        let all_sidebar: String = (0..rows)
            .map(|y| sidebar_row_text(&frame, y, sidebar_w))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!all_sidebar.contains(" spaces"), "multi={multi}");
        assert!(!all_sidebar.contains(" machines"), "multi={multi}");
        assert!(!all_sidebar.contains(" new"), "multi={multi}");

        // Agent body starts at y=2 and stops above the reserved footer row.
        assert_eq!(state.hits.agent_body.y, 2, "multi={multi}");
        assert_eq!(state.hits.agent_body.bottom(), rows - 1, "multi={multi}");
        assert_eq!(state.hits.agent_sort_toggle.y, 0, "multi={multi}");

        // Spaces/machines hits are completely empty.
        assert_eq!(state.hits.sidebar_section_divider, Rect::default());
        assert_eq!(state.hits.workspace_body, Rect::default());
        assert_eq!(state.hits.workspace_scrollbar, Rect::default());
        assert_eq!(state.hits.new_workspace, Rect::default());
        assert!(state.hits.workspaces.is_empty());
        assert!(state.hits.machines.is_empty());

        // Sidebar right border drag hit remains populated.
        assert_eq!(state.hits.sidebar_divider.height, rows);

        // Dragging where the old section divider would have been does not start SidebarSection drag.
        let initial_split = state.sidebar_section_split;
        let _ = state.handle_raw_events(vec![
            RawInputEvent::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: 2,
                row: rows / 2,
                modifiers: KeyModifiers::NONE,
            }),
            RawInputEvent::Mouse(MouseEvent {
                kind: MouseEventKind::Drag(MouseButton::Left),
                column: 2,
                row: rows / 2 + 3,
                modifiers: KeyModifiers::NONE,
            }),
        ]);
        assert!(state.chrome_drag.is_none());
        assert_eq!(state.sidebar_section_split, initial_split);

        // Right-clicking in sidebar does not open a workspace context menu.
        let _ = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Right),
            column: 2,
            row: 3,
            modifiers: KeyModifiers::NONE,
        })]);
        assert!(state.overlay.is_none());
    }
}

#[test]
fn hidden_spaces_footer_menu_and_toggle_controls_with_and_without_attention() {
    for multi in [false, true] {
        for attention in [false, true] {
            for width in [18u16, 26u16] {
                let mut config = hidden_spaces_config();
                config.ui.sidebar_width = width;
                let (mut state, _) = state_with_config(&config, multi, 10);
                if attention {
                    let mut snap = snapshot_with_agents(10);
                    snap.update_available = Some("0.9.6".into());
                    state.set_snapshot(Box::new(snap));
                }
                let rows = 20u16;
                let frame = state.compose(100, rows).expect("composed frame");
                let footer_y = rows - 1;
                let footer = sidebar_row_text(&frame, footer_y, width);
                assert!(footer.contains("menu"), "footer={footer:?}");
                assert!(footer.contains('«'), "footer={footer:?}");
                if attention {
                    assert!(footer.contains('●'), "footer={footer:?}");
                }

                // Launcher and toggle sit on footer_y with at least 1 blank column between them.
                let launcher = state.hits.global_launcher;
                let toggle = state.hits.sidebar_toggle;
                assert_eq!(launcher.y, footer_y);
                assert_eq!(toggle.y, footer_y);
                assert!(
                    launcher.right() < toggle.x,
                    "launcher={launcher:?} toggle={toggle:?}"
                );
                // Scrollbar ends strictly above footer_y.
                assert!(!state.hits.agent_scrollbar.is_empty());
                assert_eq!(state.hits.agent_scrollbar.bottom(), footer_y);

                // Clicking launcher opens GlobalMenu strictly above footer_y without covering launcher.
                let open = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: launcher.x,
                    row: launcher.y,
                    modifiers: KeyModifiers::NONE,
                })]);
                assert!(open.repaint);
                assert!(matches!(
                    state.overlay,
                    Some(ClientShellOverlay::GlobalMenu(_))
                ));
                let menu_frame = state.compose(100, rows).expect("menu frame");
                let menu_rows = frame_rows(&menu_frame);
                assert!(menu_rows.iter().any(|r| r.contains("settings")));
                assert!(state
                    .hits
                    .global_menu_rows
                    .iter()
                    .all(|(rect, _)| rect.y < footer_y));

                // Clicking launcher again closes GlobalMenu.
                let close = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: launcher.x,
                    row: launcher.y,
                    modifiers: KeyModifiers::NONE,
                })]);
                assert!(close.repaint);
                assert!(state.overlay.is_none());

                // Clicking toggle collapses and re-expands without starting scrollbar drag.
                let collapse = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: toggle.x,
                    row: toggle.y,
                    modifiers: KeyModifiers::NONE,
                })]);
                assert!(state.sidebar_collapsed);
                assert!(collapse.resize);
                assert!(state.chrome_drag.is_none());
                assert!(state.pane_surface.is_none());

                // Immediately after collapse, pane_surface is None so compose() goes through
                // compose_unavailable(): it must render true collapsed chrome (not expanded
                // chrome squished into 4 columns) and never print the offline prompt on healthy
                // single-endpoint collapse.
                let collapsed_frame = state.compose(100, rows).expect("collapsed frame");
                let expand_toggle = state.hits.sidebar_toggle;
                assert_eq!(expand_toggle, Rect::new(1, footer_y, 1, 1));
                let collapsed_buf = collapsed_frame.to_ratatui_buffer().expect("collapsed buf");
                assert_eq!(
                    collapsed_buf[(expand_toggle.x, expand_toggle.y)].symbol(),
                    "»"
                );
                assert_eq!(state.hits.sidebar_divider, Rect::default());
                assert_eq!(state.hits.global_launcher, Rect::default());
                assert_eq!(state.hits.agent_sort_toggle, Rect::default());
                let collapsed_row0 = sidebar_row_text(&collapsed_frame, 0, 4);
                let collapsed_footer = sidebar_row_text(&collapsed_frame, footer_y, 4);
                assert!(!collapsed_row0.contains("gro"), "row0={collapsed_row0:?}");
                assert!(
                    !collapsed_footer.contains('«') && !collapsed_footer.contains('m'),
                    "footer={collapsed_footer:?}"
                );
                assert!(
                    !frame_rows(&collapsed_frame)
                        .join("\n")
                        .contains("Select a connected machine"),
                    "multi={multi} healthy collapse must not show offline prompt"
                );
                if !multi {
                    assert!(!state.hits.agents.is_empty());
                    assert!(state.hits.endpoint_agents.is_empty());
                }

                let expand = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: expand_toggle.x,
                    row: expand_toggle.y,
                    modifiers: KeyModifiers::NONE,
                })]);
                assert!(!state.sidebar_collapsed);
                assert!(expand.resize);
                assert!(state.chrome_drag.is_none());
            }
        }
    }

    // With mouse_capture = false, "menu" is not rendered and interactive hits are cleared.
    let mut config = hidden_spaces_config();
    config.ui.mouse_capture = false;
    let (mut state, _) = state_with_config(&config, true, 8);
    let rows = 20u16;
    let frame = state.compose(100, rows).expect("no-mouse frame");
    let footer = sidebar_row_text(&frame, rows - 1, config.ui.sidebar_width);
    assert!(!footer.contains("menu"), "footer={footer:?}");
    assert!(footer.contains('«'), "footer={footer:?}");
    assert_eq!(state.hits.global_launcher, Rect::default());
    assert_eq!(state.hits.agent_scrollbar, Rect::default());
    assert_eq!(state.hits.agent_sort_toggle, Rect::default());
    assert!(state.hits.agents.is_empty());
    assert!(state.hits.endpoint_agents.is_empty());
}

#[test]
fn hidden_spaces_agent_scrollbar_wheel_drag_and_reveal() {
    for multi in [false, true] {
        let config = hidden_spaces_config();
        let agents_count = if multi { 8 } else { 14 };
        let (mut state, remote_id) = state_with_config(&config, multi, agents_count);
        let rows = 20u16;
        state.compose(100, rows).expect("frame");
        let track = state.hits.agent_scrollbar;
        assert_eq!(track.y, 2, "multi={multi}");
        assert_eq!(track.bottom(), rows - 1, "multi={multi}");
        assert!(state.hits.agent_max_scroll > 0, "multi={multi}");

        // Wheel down inside agent_body scrolls the agent list.
        let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: state.hits.agent_body.x + 1,
            row: state.hits.agent_body.y + 1,
            modifiers: KeyModifiers::NONE,
        })]);
        assert!(outcome.repaint, "multi={multi}");
        assert!(state.agent_scroll > 0, "multi={multi}");

        // Clicking/dragging at the bottom of the scrollbar reaches max scroll without colliding
        // with "«".
        let bottom_track_row = track.bottom() - 1;
        assert_ne!(bottom_track_row, state.hits.sidebar_toggle.y);
        let _ = state.handle_raw_events(vec![
            RawInputEvent::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: track.x,
                row: track.y,
                modifiers: KeyModifiers::NONE,
            }),
            RawInputEvent::Mouse(MouseEvent {
                kind: MouseEventKind::Drag(MouseButton::Left),
                column: track.x,
                row: bottom_track_row,
                modifiers: KeyModifiers::NONE,
            }),
            RawInputEvent::Mouse(MouseEvent {
                kind: MouseEventKind::Up(MouseButton::Left),
                column: track.x,
                row: bottom_track_row,
                modifiers: KeyModifiers::NONE,
            }),
        ]);
        assert!(!state.sidebar_collapsed, "multi={multi}");
        assert_eq!(
            state.agent_scroll, state.hits.agent_max_scroll,
            "multi={multi}"
        );

        // NextAgent / PreviousAgent / FocusAgent reveal offscreen agents accurately.
        state.agent_scroll = state.hits.agent_max_scroll;
        state.compose(100, rows).expect("scrolled bottom");
        if multi {
            let mut input = ClientShellInput::default();
            state.record_binding(
                KeybindMatch::Action(KeybindAction::FocusAgent(0)),
                &mut input,
            );
            assert_eq!(state.agent_scroll, 0);

            state.compose(100, rows).expect("scrolled top");
            let mut prev = ClientShellInput::default();
            state.record_binding(
                KeybindMatch::Action(KeybindAction::PreviousAgent),
                &mut prev,
            );
            let remote_id = remote_id.unwrap();
            assert!(prev.actions.iter().any(|action| matches!(
                action,
                ClientShellAction::ActivateEndpoint { endpoint_id, .. } if endpoint_id == &remote_id
            )));
            assert!(state.activate_endpoint_projection(&remote_id));
            state.set_pane_surface(surface());
            state.compose(100, rows).expect("revealed last agent");
            assert!(
                state
                    .hits
                    .endpoint_agents
                    .iter()
                    .any(|(_, eid, pid)| *eid == remote_id && pid == "pane_8"),
                "expected remote pane_8 to be visible after PreviousAgent + activation"
            );
        } else {
            // NextAgent from scrolled bottom targets offscreen pane_2 and scrolls up to reveal it.
            let mut next = ClientShellInput::default();
            state.record_binding(KeybindMatch::Action(KeybindAction::NextAgent), &mut next);
            assert!(next.actions.iter().any(|action| matches!(
                action,
                ClientShellAction::Endpoint { request, .. }
                    if matches!(&request.method, crate::api::schema::Method::PaneFocus(target) if target.pane_id == "pane_2")
            )));
            state.compose(100, rows).expect("revealed pane_2");
            assert!(
                state.hits.agents.iter().any(|(_, pid)| pid == "pane_2"),
                "expected local pane_2 to be visible after NextAgent"
            );

            // PreviousAgent from scrolled top wraps to offscreen last pane and scrolls down.
            state.agent_scroll = 0;
            state.compose(100, rows).expect("scrolled top");
            let mut prev = ClientShellInput::default();
            state.record_binding(
                KeybindMatch::Action(KeybindAction::PreviousAgent),
                &mut prev,
            );
            let last_pane = format!("pane_{agents_count}");
            assert!(prev.actions.iter().any(|action| matches!(
                action,
                ClientShellAction::Endpoint { request, .. }
                    if matches!(&request.method, crate::api::schema::Method::PaneFocus(target) if target.pane_id == last_pane)
            )));
            state.compose(100, rows).expect("revealed last local agent");
            assert!(
                state.hits.agents.iter().any(|(_, pid)| pid == &last_pane),
                "expected local {last_pane} to be visible after PreviousAgent"
            );
        }
    }
}

#[test]
fn hidden_spaces_collapsed_sidebar_single_and_multi_endpoint() {
    for multi in [false, true] {
        for rows in [5u16, 14u16] {
            let mut config = hidden_spaces_config();
            config.ui.sidebar_start_collapsed = true;
            let (mut state, _) = state_with_config(&config, multi, 16);
            let mut snap = snapshot_with_agents(16);
            snap.update_available = Some("0.9.6".into());
            state.set_snapshot(Box::new(snap));

            let frame = state.compose(100, rows).expect("collapsed frame");
            let toggle = state.hits.sidebar_toggle;
            assert_eq!(toggle.y, rows - 1);
            assert_eq!(toggle.x, 1); // content.width == 3 -> centered at x = 1

            let buf = frame.to_ratatui_buffer().expect("buf");
            assert_eq!(buf[(toggle.x, toggle.y)].symbol(), "»");
            assert_eq!(buf[(toggle.x, toggle.y)].fg, state.config.palette.accent);

            // No spaces/machines hits and no horizontal divider.
            assert!(state.hits.workspaces.is_empty());
            assert!(state.hits.machines.is_empty());
            for y in 0..rows {
                let text = sidebar_row_text(&frame, y, 4);
                assert!(
                    !text.contains('─'),
                    "multi={multi} rows={rows} y={y} text={text:?}"
                );
            }

            // Agents start at y=0 and never occupy the bottom toggle row (rows - 1).
            if multi {
                assert_eq!(state.hits.endpoint_agents.len(), usize::from(rows - 1));
                assert_eq!(state.hits.endpoint_agents[0].0.y, 0);
                assert!(state
                    .hits
                    .endpoint_agents
                    .iter()
                    .all(|(rect, _, _)| rect.y < rows - 1));
            } else {
                assert_eq!(state.hits.agents.len(), usize::from(rows - 1));
                assert_eq!(state.hits.agents[0].0.y, 0);
                assert!(state.hits.agents.iter().all(|(rect, _)| rect.y < rows - 1));
            }
        }
    }
}

#[test]
fn hidden_spaces_navigate_mode_temporarily_reveals_spaces_and_restores_on_exit() {
    for multi in [false, true] {
        let config = hidden_spaces_config();
        let (mut state, _) = state_with_config(&config, multi, 2);
        let sidebar_w = config.ui.sidebar_width;

        // Baseline: spaces/machines hidden.
        let base = state.compose(100, 24).expect("base frame");
        assert!(sidebar_row_text(&base, 0, sidebar_w).starts_with(" agents"));
        assert!(state.hits.workspaces.is_empty());

        // Enter Navigate mode -> spaces/machines temporarily revealed.
        let mut open = ClientShellInput::default();
        state.record_binding(
            KeybindMatch::Action(KeybindAction::WorkspacePicker),
            &mut open,
        );
        assert_eq!(state.mode, ClientShellMode::Navigate);
        let nav = state.compose(100, 24).expect("navigate frame");
        let expected_header = if multi { " machines" } else { " spaces" };
        assert!(
            sidebar_row_text(&nav, 0, sidebar_w).starts_with(expected_header),
            "multi={multi} row0={:?}",
            sidebar_row_text(&nav, 0, sidebar_w)
        );
        assert!(!state.hits.workspaces.is_empty());

        // Cancel with Esc -> immediately hides spaces again.
        let _ = state.handle_input_bytes(b"\x1b");
        assert_eq!(state.mode, ClientShellMode::Terminal);
        let after_esc = state.compose(100, 24).expect("after esc");
        assert!(sidebar_row_text(&after_esc, 0, sidebar_w).starts_with(" agents"));
        assert!(state.hits.workspaces.is_empty());

        // Re-enter Navigate mode, move down, and confirm with Enter -> hides spaces even while
        // pending_workspace_highlight is active.
        let mut open2 = ClientShellInput::default();
        state.record_binding(
            KeybindMatch::Action(KeybindAction::WorkspacePicker),
            &mut open2,
        );
        let _ = state.handle_input_bytes(b"\x1b[B");
        let _ = state.handle_input_bytes(b"\r");
        assert_eq!(state.mode, ClientShellMode::Terminal);
        if !multi {
            assert!(state.pending_workspace_highlight.is_some());
        }
        let after_enter = state.compose(100, 24).expect("after enter");
        assert!(sidebar_row_text(&after_enter, 0, sidebar_w).starts_with(" agents"));
        assert!(state.hits.workspaces.is_empty());
    }
}

#[test]
fn compose_unavailable_renders_navigator_overlay_and_keeps_recovery_working() {
    let config = hidden_spaces_config();
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
    let profile = remote_profile();
    let remote_id = ClientEndpointId::Ssh(profile.id.clone());
    state.set_endpoint_catalog(&[profile]);
    state.set_endpoint_status(&remote_id, ClientEndpointStatus::Online);
    // Remote is online with 0 agents.
    let mut remote_snap = snapshot();
    remote_snap.boot_id = "remote-boot".into();
    remote_snap.agents.clear();
    state.set_endpoint_snapshot(&remote_id, Box::new(remote_snap));
    // Active local endpoint is disconnected with no snapshot / pane_surface.
    state.set_endpoint_status(&ClientEndpointId::Local, ClientEndpointStatus::Reconnecting);

    let frame = state.compose(100, 24).expect("unavailable frame");
    // Multi-endpoint unavailable screen keeps machines recovery section visible.
    let row0 = sidebar_row_text(&frame, 0, config.ui.sidebar_width);
    assert!(row0.starts_with(" machines"), "row0={row0:?}");
    assert!(state
        .hits
        .machines
        .iter()
        .any(|hit| hit.endpoint_id == remote_id));

    // Open Navigator (prefix+g) while unavailable: must actually render and populate hits.
    let mut open = ClientShellInput::default();
    state.record_binding(
        KeybindMatch::Action(KeybindAction::OpenNavigator),
        &mut open,
    );
    assert!(matches!(
        state.overlay,
        Some(ClientShellOverlay::Navigator(_))
    ));
    let nav_frame = state.compose(100, 24).expect("unavailable navigator frame");
    let rows_text = frame_rows(&nav_frame).join("\n");
    assert!(
        rows_text.contains(" Go to "),
        "Navigator overlay did not render"
    );
    assert!(!state.hits.navigator_rows.is_empty());

    // Clicking the remote row in Navigator switches to the online remote machine.
    let remote_row = state
        .hits
        .navigator_rows
        .iter()
        .find(|(_, target)| match target {
            ClientNavigatorTarget::Machine { endpoint_id }
            | ClientNavigatorTarget::Workspace { endpoint_id, .. }
            | ClientNavigatorTarget::Pane { endpoint_id, .. } => endpoint_id == &remote_id,
        })
        .expect("remote machine row in navigator")
        .0;
    let pick = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: remote_row.x + 1,
        row: remote_row.y,
        modifiers: KeyModifiers::NONE,
    })]);
    assert!(pick.actions.iter().any(|action| matches!(
        action,
        ClientShellAction::ActivateEndpoint { endpoint_id, .. } if endpoint_id == &remote_id
    )));
}

#[test]
fn hidden_spaces_tiny_terminal_heights_and_mobile_unchanged() {
    for multi in [false, true] {
        for collapsed in [false, true] {
            for rows in 1u16..=5 {
                let mut config = hidden_spaces_config();
                config.ui.sidebar_start_collapsed = collapsed;
                let (mut state, _) = state_with_config(&config, multi, 3);
                let frame = state.compose(100, rows).expect("tiny frame");
                if !collapsed && rows == 1 {
                    let row0 = sidebar_row_text(&frame, 0, config.ui.sidebar_width);
                    assert!(!row0.contains("agents"), "row0={row0:?}");
                    assert!(row0.contains('«'), "row0={row0:?}");
                }
            }
        }
    }

    // Mobile layout (cols <= mobile_width_threshold) is unchanged and still shows spaces & machines
    // in both compose() and compose_unavailable() (expanded or collapsed, single- or multi-endpoint)
    // without exposing desktop sidebar_toggle / sidebar_divider hits.
    let config = hidden_spaces_config();
    let (mut state, _) = state_with_config(&config, true, 1);
    let mut open = ClientShellInput::default();
    state.record_binding(
        KeybindMatch::Action(KeybindAction::WorkspacePicker),
        &mut open,
    );
    let mobile_frame = state.compose(60, 24).expect("mobile frame");
    let text = frame_rows(&mobile_frame).join("\n");
    assert!(text.contains("machines"));
    assert!(text.contains("spaces"));

    for multi in [false, true] {
        for collapsed in [false, true] {
            let mut mobile_cfg = hidden_spaces_config();
            mobile_cfg.ui.sidebar_start_collapsed = collapsed;

            // Mobile startup (snapshot == None).
            let mut startup = ClientShellState::new(ClientShellConfig::from_config(&mobile_cfg));
            if multi {
                startup.set_endpoint_catalog(&[remote_profile()]);
            }
            startup.set_endpoint_status(&ClientEndpointId::Local, ClientEndpointStatus::Connecting);
            let startup_frame = startup.compose(60, 24).expect("mobile startup");
            let startup_text = frame_rows(&startup_frame).join("\n");
            assert!(
                startup_text.contains("machines"),
                "multi={multi} collapsed={collapsed} startup_text={startup_text:?}"
            );
            assert!(
                !startup_text.contains('«'),
                "multi={multi} collapsed={collapsed} mobile must not paint desktop collapse glyph"
            );
            assert!(
                !startup_text.contains('│'),
                "multi={multi} collapsed={collapsed} mobile fallback must not paint desktop divider"
            );
            assert_eq!(startup.hits.sidebar_toggle, Rect::default());
            assert_eq!(startup.hits.sidebar_divider, Rect::default());

            // Mobile healthy resize (snapshot == Some, pane_surface == None).
            let (mut resize, _) = state_with_config(&mobile_cfg, multi, 2);
            resize.pane_surface = None;
            let resize_frame = resize.compose(60, 24).expect("mobile resize");
            let resize_text = frame_rows(&resize_frame).join("\n");
            let expected_header = if multi { "machines" } else { "spaces" };
            assert!(
                resize_text.contains(expected_header),
                "multi={multi} collapsed={collapsed} expected {expected_header} resize_text={resize_text:?}"
            );
            if !multi {
                assert!(
                    resize.hits.machines.is_empty(),
                    "single-endpoint healthy mobile resize must not emit machine hits"
                );
            }
            assert!(
                !resize_text.contains("Select a connected machine"),
                "multi={multi} collapsed={collapsed} healthy mobile resize must not show offline prompt"
            );
            assert!(
                !resize_text.contains('«'),
                "multi={multi} collapsed={collapsed} mobile must not paint desktop collapse glyph"
            );
            assert!(
                !resize_text.contains('│'),
                "multi={multi} collapsed={collapsed} mobile fallback must not paint desktop divider"
            );
            assert_eq!(resize.hits.sidebar_toggle, Rect::default());
            assert_eq!(resize.hits.sidebar_divider, Rect::default());
        }
    }
}

#[test]
fn mid_session_multi_endpoint_disconnect_reveals_machines_and_healthy_switch_stays_agents_only() {
    for collapsed in [false, true] {
        let mut config = hidden_spaces_config();
        config.ui.sidebar_start_collapsed = collapsed;
        let (mut state, remote_id) = state_with_config(&config, true, 2);
        let remote_id = remote_id.unwrap();
        let sidebar_w = if collapsed {
            4
        } else {
            config.ui.sidebar_width
        };

        // Make remote online with 0 agents so recovery requires the machines section.
        let mut remote_snap = snapshot();
        remote_snap.boot_id = "remote-boot".into();
        remote_snap.agents.clear();
        state.set_endpoint_snapshot(&remote_id, Box::new(remote_snap));

        // Baseline: online active endpoint hides machines.
        let online_frame = state.compose(100, 24).expect("online frame");
        assert!(state.hits.machines.is_empty());
        if !collapsed {
            assert!(sidebar_row_text(&online_frame, 0, sidebar_w).starts_with(" agents"));
        }

        // Mid-session disconnect retains snapshot + pane_surface and stays in compose(), yet must
        // reveal the machines recovery section.
        state.mark_endpoint_disconnected(&ClientEndpointId::Local);
        assert!(state.snapshot.is_some());
        assert!(state.pane_surface.is_some());
        let disconnected_frame = state.compose(100, 24).expect("disconnected frame");
        if !collapsed {
            assert!(
                sidebar_row_text(&disconnected_frame, 0, sidebar_w).starts_with(" machines"),
                "row0={:?}",
                sidebar_row_text(&disconnected_frame, 0, sidebar_w)
            );
        }
        assert!(
            state
                .hits
                .machines
                .iter()
                .any(|hit| hit.endpoint_id == remote_id),
            "collapsed={collapsed} expected remote machine recovery hit"
        );

        // Attention status with retained snapshot/surface also reveals machines.
        state.set_endpoint_status(&ClientEndpointId::Local, ClientEndpointStatus::Attention);
        let attention_frame = state.compose(100, 24).expect("attention frame");
        if !collapsed {
            assert!(sidebar_row_text(&attention_frame, 0, sidebar_w).starts_with(" machines"));
        }
        assert!(state
            .hits
            .machines
            .iter()
            .any(|hit| hit.endpoint_id == remote_id));

        // Clicking the online remote machine label (outside collapse_toggle) switches to it cleanly.
        let remote_hit = state
            .hits
            .machines
            .iter()
            .find(|hit| hit.endpoint_id == remote_id)
            .expect("remote machine hit")
            .rect;
        let switch = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: remote_hit.right().saturating_sub(1),
            row: remote_hit.y,
            modifiers: KeyModifiers::NONE,
        })]);
        assert!(switch.actions.iter().any(|action| matches!(
            action,
            ClientShellAction::ActivateEndpoint { endpoint_id, .. } if endpoint_id == &remote_id
        )));

        // Returning Local to Online hides machines again.
        state.set_endpoint_status(&ClientEndpointId::Local, ClientEndpointStatus::Online);
        let recovered_frame = state.compose(100, 24).expect("recovered frame");
        assert!(state.hits.machines.is_empty());
        if !collapsed {
            assert!(sidebar_row_text(&recovered_frame, 0, sidebar_w).starts_with(" agents"));
        }
    }

    // Healthy activate_endpoint_projection (status == Online, pane_surface == None) stays
    // agents-only in compose_unavailable() with zero flicker.
    let config = hidden_spaces_config();
    let (mut state, remote_id) = state_with_config(&config, true, 2);
    let remote_id = remote_id.unwrap();
    assert!(state.activate_endpoint_projection(&remote_id));
    assert!(state.pane_surface.is_none());
    let switching_frame = state.compose(100, 24).expect("healthy switch frame");
    let row0 = sidebar_row_text(&switching_frame, 0, config.ui.sidebar_width);
    assert!(row0.starts_with(" agents"), "row0={row0:?}");
    assert!(state.hits.machines.is_empty());
    assert!(
        !frame_rows(&switching_frame)
            .join("\n")
            .contains("Select a connected machine"),
        "healthy multi-endpoint switch must not show offline prompt"
    );
}

#[test]
fn compose_unavailable_offline_overlays_and_mode_bar_preserve_footer() {
    // 1. Snapshot == None (single-endpoint agents-only AND multi-endpoint): clicking the rendered
    //    menu launcher opens a visible, interactive GlobalMenu that activates items cleanly.
    for multi in [false, true] {
        let config = hidden_spaces_config();
        let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
        if multi {
            let profile = remote_profile();
            state.set_endpoint_catalog(&[profile]);
        }
        state.set_endpoint_status(&ClientEndpointId::Local, ClientEndpointStatus::Connecting);
        assert!(state.snapshot.is_none());

        let base = state.compose(100, 24).expect("offline base");
        let launcher = state.hits.global_launcher;
        assert!(!launcher.is_empty(), "multi={multi}");
        let launcher_row = sidebar_row_text(&base, launcher.y, config.ui.sidebar_width);
        assert!(
            launcher_row.contains("menu"),
            "multi={multi} launcher_row={launcher_row:?}"
        );

        let open = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: launcher.x,
            row: launcher.y,
            modifiers: KeyModifiers::NONE,
        })]);
        assert!(open.repaint);
        assert!(matches!(
            state.overlay,
            Some(ClientShellOverlay::GlobalMenu(_))
        ));

        let menu_frame = state.compose(100, 24).expect("offline global menu");
        let text = frame_rows(&menu_frame).join("\n");
        assert!(text.contains("settings"), "multi={multi}");
        assert!(text.contains("keybinds"), "multi={multi}");
        assert!(text.contains("reload config"), "multi={multi}");
        assert!(text.contains("detach"), "multi={multi}");
        assert!(!state.hits.global_menu_rows.is_empty(), "multi={multi}");

        // Move down to "keybinds" (index 1) and activate with Enter.
        let down = state.handle_input_bytes(b"\x1b[B");
        assert!(down.repaint);
        let activate = state.handle_input_bytes(b"\r");
        assert!(activate.repaint);
        assert!(
            matches!(state.overlay, Some(ClientShellOverlay::Help(_))),
            "multi={multi} overlay={:?}",
            state.overlay
        );

        // Settings overlay renders cleanly when snapshot is None.
        state.open_settings_overlay();
        let settings_frame = state.compose(100, 24).expect("offline settings");
        assert!(frame_rows(&settings_frame).join("\n").contains(" settings"));
        assert!(!state.hits.settings_popup.is_empty());

        // ReleaseNotes overlay when snapshot is None must NOT dim the buffer or suppress the mode bar.
        state.overlay = None;
        state.mode = ClientShellMode::Prefix;
        let baseline_prefix = state.compose(100, 24).expect("baseline prefix");
        state.overlay = Some(ClientShellOverlay::ReleaseNotes(
            crate::app::state::ReleaseNotesState {
                version: "0.9.5".into(),
                body: "notes".into(),
                scroll: 0,
                preview: false,
            },
        ));
        let release_notes_frame = state.compose(100, 24).expect("unrenderable release notes");
        assert_eq!(release_notes_frame.cells, baseline_prefix.cells);
    }

    // 2. Small-terminal Help and Settings overlays in compose_unavailable() must not dim or leave
    //    ghost panel boxes, and must keep the mode bar intact.
    for overlay in [
        ClientShellOverlay::Help(ClientHelpOverlay {
            query: TextEditor::default(),
            search_focused: false,
            scroll: 0,
        }),
        ClientShellOverlay::Settings(ClientSettingsOverlay {
            section: ClientSettingsSection::Theme,
            selected: 0,
            original_theme_name: String::new(),
            original_palette: ClientShellConfig::from_config(&Config::default()).palette,
            theme_preview: None,
            integrations: Vec::new(),
            integration_messages: Vec::new(),
            loading_integrations: false,
            installing_integrations: false,
        }),
    ] {
        let mut config = hidden_spaces_config();
        config.ui.mobile_width_threshold = 0;
        let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
        state.set_endpoint_status(&ClientEndpointId::Local, ClientEndpointStatus::Connecting);
        state.mode = ClientShellMode::Prefix;
        let baseline = state.compose(20, 6).expect("tiny unavailable baseline");

        state.overlay = Some(overlay);
        let with_unfit_overlay = state.compose(20, 6).expect("tiny unavailable overlay");
        assert_eq!(with_unfit_overlay.cells, baseline.cells);
        assert_eq!(state.hits.help_popup, Rect::default());
        assert_eq!(state.hits.settings_popup, Rect::default());
    }

    // 3. Mode bar (endpoint_error and Prefix) in compose_unavailable() stays to the right of the
    //    sidebar and never overwrites the agents-only footer ("menu" / "«"), for both Top and
    //    Bottom tab bar positions.
    for tab_pos in [
        crate::config::TabBarPositionConfig::Top,
        crate::config::TabBarPositionConfig::Bottom,
    ] {
        let mut config = hidden_spaces_config();
        config.ui.tab_bar_position = tab_pos;
        let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
        state.set_endpoint_status(&ClientEndpointId::Local, ClientEndpointStatus::Connecting);
        state.endpoint_error = Some("connection refused".into());

        let layout = state.layout(100, 24);
        let err_frame = state.compose(100, 24).expect("error unavailable frame");
        let footer = sidebar_row_text(&err_frame, 23, layout.sidebar.width);
        assert!(
            footer.contains("menu"),
            "tab_pos={tab_pos:?} footer={footer:?}"
        );
        assert!(
            footer.contains('«'),
            "tab_pos={tab_pos:?} footer={footer:?}"
        );
        let right_row = &frame_rows(&err_frame)[23][usize::from(layout.pane_surface.x)..];
        assert!(
            right_row.contains("ERROR") && right_row.contains("connection refused"),
            "tab_pos={tab_pos:?} right_row={right_row:?}"
        );

        state.endpoint_error = None;
        state.mode = ClientShellMode::Prefix;
        let prefix_frame = state.compose(100, 24).expect("prefix unavailable frame");
        let prefix_footer = sidebar_row_text(&prefix_frame, 23, layout.sidebar.width);
        assert!(prefix_footer.contains("menu"));
        assert!(prefix_footer.contains('«'));
        let prefix_right = &frame_rows(&prefix_frame)[23][usize::from(layout.pane_surface.x)..];
        assert!(
            prefix_right.contains("PREFIX"),
            "tab_pos={tab_pos:?} prefix_right={prefix_right:?}"
        );
    }
}

#[test]
fn single_endpoint_overflowing_navigate_reveals_selected_workspace() {
    let config = hidden_spaces_config();
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
    let mut snap = snapshot_with_agents(2);
    snap.workspaces = (1..=12)
        .map(|i| ClientShellWorkspace {
            workspace_id: format!("ws_{i}"),
            active_tab_id: format!("tab_{i}"),
            new_workspace_cwd: format!("/repo-{i}"),
            number: i,
            label: format!("space-{i}"),
            custom_label: false,
            branch: Some(format!("branch-{i}")),
            git_ahead_behind: None,
            tokens: Vec::new(),
            worktree: None,
            focused: i == 1,
            agent_status: AgentStatus::Idle,
        })
        .collect();
    state.set_snapshot(Box::new(snap));
    state.set_pane_surface(surface());
    state.compose(100, 20).expect("baseline");

    // Enter Navigate mode and immediately press Up (wraps from ws_1 to ws_12) BEFORE composing.
    let mut open = ClientShellInput::default();
    state.record_binding(
        KeybindMatch::Action(KeybindAction::WorkspacePicker),
        &mut open,
    );
    let _ = state.handle_input_bytes(b"\x1b[A");
    state.compose(100, 20).expect("nav wrapped to ws_12");
    assert!(
        state
            .hits
            .workspaces
            .iter()
            .any(|hit| hit.workspace_id == "ws_12"),
        "expected ws_12 to be revealed in hits.workspaces, scroll={}",
        state.workspace_scroll
    );
    assert!(state.workspace_scroll > 0);

    // Cancel with Esc and compose (spaces hidden), then re-enter Navigate mode (targets focused
    // ws_1) and compose -> ws_1 must be revealed back at workspace_scroll == 0.
    let _ = state.handle_input_bytes(b"\x1b");
    state.compose(100, 20).expect("back to terminal");
    assert!(state.hits.workspaces.is_empty());

    let mut reopen = ClientShellInput::default();
    state.record_binding(
        KeybindMatch::Action(KeybindAction::WorkspacePicker),
        &mut reopen,
    );
    state.compose(100, 20).expect("re-entered nav at ws_1");
    assert_eq!(state.workspace_scroll, 0);
    assert!(
        state
            .hits
            .workspaces
            .iter()
            .any(|hit| hit.workspace_id == "ws_1"),
        "expected ws_1 to be revealed after re-entering Navigate"
    );
}

#[test]
fn hidden_spaces_interactive_controls_collapsed_navigate_and_endpoint_collapsed_bounds() {
    // 1. Clicking agent_sort_toggle at y = 0 toggles sort mode, and custom agent_view_label
    //    renders while clearing agent_sort_toggle.
    for multi in [false, true] {
        let config = hidden_spaces_config();
        let (mut state, remote_id) = state_with_config(&config, multi, 3);
        let sidebar_w = config.ui.sidebar_width;
        let frame = state.compose(100, 24).expect("initial agents-only");
        assert!(sidebar_row_text(&frame, 0, sidebar_w).contains("grouped"));
        let sort_rect = state.hits.agent_sort_toggle;
        assert_eq!(sort_rect.y, 0);
        assert!(!sort_rect.is_empty());

        let toggle_sort = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: sort_rect.x,
            row: sort_rect.y,
            modifiers: KeyModifiers::NONE,
        })]);
        assert!(toggle_sort.repaint);
        let sorted_frame = state.compose(100, 24).expect("priority sorted");
        assert!(
            sidebar_row_text(&sorted_frame, 0, sidebar_w).contains("priority"),
            "multi={multi} row0={:?}",
            sidebar_row_text(&sorted_frame, 0, sidebar_w)
        );

        // Clicking an expanded agent row emits a focus/activation action.
        if multi {
            let remote_id = remote_id.clone().unwrap();
            let (rect, _, _) = state
                .hits
                .endpoint_agents
                .iter()
                .find(|(_, eid, pid)| *eid == remote_id && pid == "pane_2")
                .cloned()
                .expect("expanded remote agent hit");
            let click = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: rect.x,
                row: rect.y,
                modifiers: KeyModifiers::NONE,
            })]);
            assert!(click.actions.iter().any(|action| matches!(
                action,
                ClientShellAction::ActivateEndpoint { endpoint_id, .. } if endpoint_id == &remote_id
            )));
        } else {
            let (rect, _) = state
                .hits
                .agents
                .iter()
                .find(|(_, pid)| pid == "pane_2")
                .cloned()
                .expect("expanded local agent hit");
            let click = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: rect.x,
                row: rect.y,
                modifiers: KeyModifiers::NONE,
            })]);
            assert!(click.actions.iter().any(|action| matches!(
                action,
                ClientShellAction::Endpoint { request, .. }
                    if matches!(&request.method, crate::api::schema::Method::PaneFocus(target) if target.pane_id == "pane_2")
            )));
        }

        // Custom agent_view_label replaces sort label and clears agent_sort_toggle hit.
        let mut custom_snap = snapshot_with_agents(3);
        custom_snap.agent_view_label = Some("radar".into());
        state.set_snapshot(Box::new(custom_snap));
        let custom_frame = state.compose(100, 24).expect("custom label frame");
        let row0 = sidebar_row_text(&custom_frame, 0, sidebar_w);
        assert!(row0.contains("radar"), "multi={multi} row0={row0:?}");
        assert_eq!(state.hits.agent_sort_toggle, Rect::default());
    }

    // 2. Clicking agent rows in collapsed agents-only mode AND Navigate mode while collapsed.
    for multi in [false, true] {
        let mut config = hidden_spaces_config();
        config.ui.sidebar_start_collapsed = true;
        let (mut state, remote_id) = state_with_config(&config, multi, 3);
        state.compose(100, 20).expect("collapsed agents-only");
        assert!(state.hits.workspaces.is_empty());

        if multi {
            let remote_id = remote_id.unwrap();
            let (rect, _, _) = state
                .hits
                .endpoint_agents
                .iter()
                .find(|(_, eid, _)| *eid == remote_id)
                .cloned()
                .expect("collapsed remote agent hit");
            let click = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: rect.x,
                row: rect.y,
                modifiers: KeyModifiers::NONE,
            })]);
            assert!(click.actions.iter().any(|action| matches!(
                action,
                ClientShellAction::ActivateEndpoint { endpoint_id, .. } if endpoint_id == &remote_id
            )));
        } else {
            let (rect, _) = state
                .hits
                .agents
                .iter()
                .find(|(_, pid)| pid == "pane_2")
                .cloned()
                .expect("collapsed local agent hit");
            let click = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: rect.x,
                row: rect.y,
                modifiers: KeyModifiers::NONE,
            })]);
            assert!(click.actions.iter().any(|action| matches!(
                action,
                ClientShellAction::Endpoint { request, .. }
                    if matches!(&request.method, crate::api::schema::Method::PaneFocus(target) if target.pane_id == "pane_2")
            )));
        }

        // Entering Navigate mode while collapsed temporarily shows spaces/machines, and Esc hides
        // them again.
        let mut open = ClientShellInput::default();
        state.record_binding(
            KeybindMatch::Action(KeybindAction::WorkspacePicker),
            &mut open,
        );
        state.compose(100, 20).expect("collapsed navigate");
        assert!(!state.hits.workspaces.is_empty(), "multi={multi}");
        let _ = state.handle_input_bytes(b"\x1b");
        state.compose(100, 20).expect("collapsed after esc");
        assert!(state.hits.workspaces.is_empty(), "multi={multi}");
    }

    // 3. endpoint_sidebar::render_collapsed with show_spaces_section = true and overflowing agents:
    //    hits.endpoint_agents never overlap hits.sidebar_toggle.y, and "»" styling tracks
    //    active_snapshot attention (accent vs overlay0).
    for attention in [false, true] {
        let mut config = Config::default();
        config.ui.sidebar_start_collapsed = true;
        let (mut state, _) = state_with_config(&config, true, 16);
        // Set attention directly on active self.snapshot (not via endpoints cache) to confirm
        // render_collapsed reads active_snapshot.
        if attention {
            let mut active = snapshot_with_agents(16);
            active.update_available = Some("0.9.6".into());
            state.snapshot = Some(Box::new(active));
        }
        let rows = 12u16;
        let frame = state.compose(100, rows).expect("default collapsed multi");
        let toggle = state.hits.sidebar_toggle;
        assert_eq!(toggle.y, rows - 1);
        assert!(state
            .hits
            .endpoint_agents
            .iter()
            .all(|(rect, _, _)| rect.y < toggle.y));
        let buf = frame.to_ratatui_buffer().expect("buf");
        assert_eq!(buf[(toggle.x, toggle.y)].symbol(), "»");
        let expected_fg = if attention {
            state.config.palette.accent
        } else {
            state.config.palette.overlay0
        };
        assert_eq!(buf[(toggle.x, toggle.y)].fg, expected_fg);
    }
}

#[test]
fn hidden_spaces_narrow_sidebar_widths_and_degenerate_dimensions() {
    // 1. Degenerate terminal sizes rows = 0..=6, cols = 1..=12 (both desktop with
    //    mobile_width_threshold = 0 and compose_unavailable) must never panic.
    for unavailable in [false, true] {
        for multi in [false, true] {
            let mut config = hidden_spaces_config();
            config.ui.mobile_width_threshold = 0;
            config.ui.sidebar_min_width = 1;
            let (mut state, _) = state_with_config(&config, multi, 3);
            if unavailable {
                state.snapshot = None;
                state.pane_surface = None;
            }
            for rows in 0u16..=6 {
                for cols in 1u16..=12 {
                    let _ = state.compose(cols, rows);
                }
            }
        }
    }

    // 2. Narrow sidebar widths 1..=10 cover every render_agents_only_footer branch and
    //    render_agent_panel_header truncation for attention = false/true.
    for attention in [false, true] {
        for width in 1u16..=10 {
            let mut config = hidden_spaces_config();
            config.ui.mobile_width_threshold = 0;
            config.ui.sidebar_min_width = 1;
            config.ui.sidebar_width = width;
            let (mut state, _) = state_with_config(&config, false, 3);
            if attention {
                let mut snap = snapshot_with_agents(3);
                snap.update_available = Some("0.9.6".into());
                state.set_snapshot(Box::new(snap));
            }
            let rows = 10u16;
            let frame = state.compose(80, rows).expect("narrow sidebar frame");
            let footer_y = rows - 1;
            let content_w = width.saturating_sub(1);
            let toggle = state.hits.sidebar_toggle;
            let launcher = state.hits.global_launcher;
            if content_w == 0 {
                assert_eq!(toggle, Rect::default(), "width={width}");
                assert_eq!(launcher, Rect::default(), "width={width}");
                continue;
            }
            let footer = sidebar_row_text(&frame, footer_y, width);
            assert_eq!(toggle.y, footer_y, "width={width}");
            assert_eq!(toggle.x, content_w - 1, "width={width}");
            assert!(footer.contains('«'), "width={width} footer={footer:?}");

            let launcher_max = content_w.saturating_sub(2);
            if launcher_max == 0 {
                assert_eq!(launcher, Rect::default(), "width={width}");
            } else {
                assert_eq!(launcher.y, footer_y, "width={width}");
                assert!(
                    launcher.right() < toggle.x,
                    "width={width} attention={attention} launcher={launcher:?} toggle={toggle:?}"
                );
                let expected = match (attention, launcher_max) {
                    (true, 1) => "●",
                    (true, 2) => "● ",
                    (true, 3) => "● m",
                    (true, 4) => "● me",
                    (true, 5) => "● men",
                    (true, 6) => "● menu",
                    (true, _) => " ● menu",
                    (false, 1) => "m",
                    (false, 2) => "me",
                    (false, 3) => "men",
                    (false, 4) => "menu",
                    (false, _) => " menu",
                };
                assert!(
                    footer.starts_with(expected),
                    "width={width} attention={attention} expected={expected:?} footer={footer:?}"
                );
            }
        }
    }
}

#[test]
fn compose_unavailable_collapsed_modes_startup_and_healthy_switch() {
    use crate::config::SidebarCollapsedModeConfig;

    for mode in [
        SidebarCollapsedModeConfig::Compact,
        SidebarCollapsedModeConfig::Hidden,
    ] {
        // 1. Single-endpoint startup (snapshot == None) while collapsed.
        let mut config = hidden_spaces_config();
        config.ui.sidebar_start_collapsed = true;
        config.ui.sidebar_collapsed_mode = mode;
        let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
        state.set_endpoint_status(&ClientEndpointId::Local, ClientEndpointStatus::Connecting);
        let frame = state.compose(100, 20).expect("collapsed startup");
        assert_eq!(state.hits.sidebar_divider, Rect::default());
        assert_eq!(state.hits.global_launcher, Rect::default());
        assert_eq!(state.hits.agent_sort_toggle, Rect::default());
        assert!(state.hits.endpoint_agents.is_empty());
        let full_text = frame_rows(&frame).join("\n");
        assert!(!full_text.contains("gro"), "mode={mode:?}");
        assert!(!full_text.contains('«'), "mode={mode:?}");
        if mode == SidebarCollapsedModeConfig::Compact {
            assert_eq!(state.hits.sidebar_toggle, Rect::new(1, 19, 1, 1));
            let buf = frame.to_ratatui_buffer().expect("buf");
            assert_eq!(buf[(1, 19)].symbol(), "»");
        } else {
            assert_eq!(state.hits.sidebar_toggle, Rect::default());
            assert!(
                !full_text.contains(" agents"),
                "Hidden mode must not render full-screen sidebar"
            );
        }

        // 2. Single-endpoint healthy resize/collapse (snapshot == Some, pane_surface == None)
        //    while collapsed — for both sidebar_show_spaces = false AND default true.
        for show_spaces in [false, true] {
            let mut single_cfg = hidden_spaces_config();
            single_cfg.ui.sidebar_start_collapsed = true;
            single_cfg.ui.sidebar_collapsed_mode = mode;
            single_cfg.ui.sidebar_show_spaces = show_spaces;
            let (mut state, _) = state_with_config(&single_cfg, false, 4);
            state.pane_surface = None;
            let frame = state.compose(100, 20).expect("collapsed single resize");
            let full_text = frame_rows(&frame).join("\n");
            assert!(
                !full_text.contains("Select a connected machine"),
                "mode={mode:?} show_spaces={show_spaces} healthy single-endpoint must not show offline message"
            );
            assert!(
                !full_text.contains('«'),
                "mode={mode:?} show_spaces={show_spaces} must not render expanded collapse glyph"
            );
            assert!(
                !full_text.contains("gro"),
                "mode={mode:?} show_spaces={show_spaces} must not squish expanded header"
            );
            assert_eq!(state.hits.sidebar_divider, Rect::default());
            assert_eq!(state.hits.global_launcher, Rect::default());
            assert_eq!(state.hits.agent_sort_toggle, Rect::default());
            assert!(state.hits.endpoint_agents.is_empty());
            if mode == SidebarCollapsedModeConfig::Compact {
                assert_eq!(state.hits.sidebar_toggle, Rect::new(1, 19, 1, 1));
                let buf = frame.to_ratatui_buffer().expect("buf");
                assert_eq!(buf[(1, 19)].symbol(), "»");
                assert!(!state.hits.agents.is_empty());
                assert_eq!(!state.hits.workspaces.is_empty(), show_spaces);
            } else {
                assert_eq!(state.hits.sidebar_toggle, Rect::default());
                assert!(state.hits.agents.is_empty());
                assert!(state.hits.workspaces.is_empty());
                assert!(!full_text.contains(" agents"));
                assert!(!full_text.contains(" machines"));
            }
        }

        // 3. Healthy multi-endpoint activate_endpoint_projection (status == Online,
        //    pane_surface == None) while collapsed.
        let (mut state, remote_id) = state_with_config(&config, true, 3);
        let remote_id = remote_id.unwrap();
        assert!(state.activate_endpoint_projection(&remote_id));
        assert!(state.pane_surface.is_none());
        let frame = state.compose(100, 20).expect("collapsed healthy switch");
        let full_text = frame_rows(&frame).join("\n");
        assert!(
            !full_text.contains("Select a connected machine"),
            "mode={mode:?} healthy multi-endpoint switch must not show offline message"
        );
        assert!(state.hits.machines.is_empty(), "mode={mode:?}");
        assert_eq!(state.hits.sidebar_divider, Rect::default());
        assert_eq!(state.hits.global_launcher, Rect::default());
        assert_eq!(state.hits.agent_sort_toggle, Rect::default());
        assert!(!full_text.contains('«'), "mode={mode:?}");
        if mode == SidebarCollapsedModeConfig::Compact {
            assert_eq!(state.hits.sidebar_toggle, Rect::new(1, 19, 1, 1));
            let buf = frame.to_ratatui_buffer().expect("buf");
            assert_eq!(buf[(1, 19)].symbol(), "»");
            assert!(!state.hits.endpoint_agents.is_empty());
        } else {
            assert_eq!(state.hits.sidebar_toggle, Rect::default());
            assert!(state.hits.endpoint_agents.is_empty());
            assert!(!full_text.contains(" agents"));
        }

        // 4. Multi-endpoint offline/startup (snapshot == None AND disconnected pane_surface == None)
        //    while collapsed: show_spaces_section flips true for machine recovery.
        for with_snapshot in [false, true] {
            let (mut state, remote_id) = if with_snapshot {
                let (mut s, r) = state_with_config(&config, true, 2);
                s.mark_endpoint_disconnected(&ClientEndpointId::Local);
                s.pane_surface = None;
                (s, r.unwrap())
            } else {
                let mut s = ClientShellState::new(ClientShellConfig::from_config(&config));
                let profile = remote_profile();
                let rid = ClientEndpointId::Ssh(profile.id.clone());
                s.set_endpoint_catalog(&[profile]);
                s.set_endpoint_status(&ClientEndpointId::Local, ClientEndpointStatus::Connecting);
                s.set_endpoint_status(&rid, ClientEndpointStatus::Online);
                s.set_endpoint_snapshot(&rid, Box::new(snapshot()));
                (s, rid)
            };
            let frame = state.compose(100, 20).expect("collapsed multi offline");
            let full_text = frame_rows(&frame).join("\n");
            assert!(
                full_text.contains("Select a connected machine"),
                "mode={mode:?} with_snapshot={with_snapshot}"
            );
            assert!(
                state
                    .hits
                    .machines
                    .iter()
                    .any(|hit| hit.endpoint_id == remote_id),
                "mode={mode:?} with_snapshot={with_snapshot} expected remote machine recovery hit"
            );
            assert!(!full_text.contains('«'), "mode={mode:?}");
            assert_eq!(state.hits.sidebar_divider, Rect::default());
            if mode == SidebarCollapsedModeConfig::Compact {
                assert!(!full_text.contains("gro"), "mode={mode:?}");
                assert_eq!(state.hits.global_launcher, Rect::default());
                assert_eq!(state.hits.agent_sort_toggle, Rect::default());
                assert_eq!(state.hits.sidebar_toggle, Rect::new(1, 19, 1, 1));
                let buf = frame.to_ratatui_buffer().expect("buf");
                assert_eq!(buf[(1, 19)].symbol(), "»");
            } else {
                assert_eq!(state.hits.sidebar_toggle, Rect::default());
                assert!(full_text.contains("machines"));
            }
        }

        // 5. Collapsed Navigate mode while pane_surface == None (single- and multi-endpoint):
        //    show_spaces_section flips true for workspace navigation.
        for multi in [false, true] {
            let (mut state, _) = state_with_config(&config, multi, 2);
            state.pane_surface = None;
            state.mode = ClientShellMode::Navigate;
            let frame = state.compose(100, 20).expect("collapsed navigate");
            let full_text = frame_rows(&frame).join("\n");
            assert!(
                !state.hits.workspaces.is_empty(),
                "mode={mode:?} multi={multi} navigate must expose workspace hits"
            );
            assert!(
                !full_text.contains("Select a connected machine"),
                "mode={mode:?} multi={multi} healthy navigate must not show offline prompt"
            );
            assert!(!full_text.contains('«'), "mode={mode:?} multi={multi}");
            assert_eq!(state.hits.sidebar_divider, Rect::default());
            if mode == SidebarCollapsedModeConfig::Compact {
                assert!(!full_text.contains("gro"), "mode={mode:?} multi={multi}");
                assert_eq!(state.hits.global_launcher, Rect::default());
                assert_eq!(state.hits.agent_sort_toggle, Rect::default());
                assert_eq!(state.hits.sidebar_toggle, Rect::new(1, 19, 1, 1));
                let buf = frame.to_ratatui_buffer().expect("buf");
                assert_eq!(buf[(1, 19)].symbol(), "»");
            } else {
                assert_eq!(state.hits.sidebar_toggle, Rect::default());
                assert_eq!(state.hits.sidebar_section_divider, Rect::default());
                if multi {
                    assert!(full_text.contains("machines"));
                } else {
                    assert!(full_text.contains("spaces"));
                    assert!(state.hits.machines.is_empty());
                }
            }
        }
    }
}

#[test]
fn compose_unavailable_skips_snapshot_gated_modals_and_preserves_overlay_scroll() {
    // 1. Onboarding (including startup_onboarding = true) and ProductAnnouncement do not render
    //    or dim compose_unavailable when snapshot == None, leaving hits.overlay_primary empty and
    //    the mode bar intact.
    let config = hidden_spaces_config();
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
    state.set_endpoint_status(&ClientEndpointId::Local, ClientEndpointStatus::Connecting);
    state.mode = ClientShellMode::Prefix;
    let baseline = state.compose(100, 24).expect("baseline");
    assert!(frame_rows(&baseline)[23].contains("PREFIX"));

    for overlay in [
        ClientShellOverlay::Onboarding,
        ClientShellOverlay::ProductAnnouncement(crate::app::state::ProductAnnouncementState {
            version: "0.9.5".into(),
            id: "ann-1".into(),
            title: "news".into(),
            body: "body".into(),
            scroll: 5,
            preview: false,
        }),
        ClientShellOverlay::ReleaseNotes(crate::app::state::ReleaseNotesState {
            version: "0.9.5".into(),
            body: "notes".into(),
            scroll: 5,
            preview: false,
        }),
    ] {
        state.overlay = Some(overlay);
        let frame = state.compose(100, 24).expect("unrenderable modal frame");
        assert_eq!(frame.cells, baseline.cells);
        assert_eq!(state.hits.overlay_primary, Rect::default());
        match &state.overlay {
            Some(ClientShellOverlay::ProductAnnouncement(a)) => assert_eq!(a.scroll, 5),
            Some(ClientShellOverlay::ReleaseNotes(n)) => assert_eq!(n.scroll, 5),
            Some(ClientShellOverlay::Onboarding) => {}
            other => panic!("unexpected overlay {other:?}"),
        }
    }

    // Also verify startup_onboarding = true at startup with snapshot == None.
    let mut startup_state = ClientShellState::new(
        ClientShellConfig::from_config(&config).with_startup_onboarding(true),
    );
    startup_state.set_endpoint_status(&ClientEndpointId::Local, ClientEndpointStatus::Connecting);
    startup_state.mode = ClientShellMode::Prefix;
    let startup_frame = startup_state.compose(100, 24).expect("startup onboarding");
    assert_eq!(startup_frame.cells, baseline.cells);
    assert_eq!(startup_state.hits.overlay_primary, Rect::default());

    // 2. Non-zero scroll offsets survive unrenderable small-terminal Help and ProductAnnouncement
    //    frames in compose_unavailable().
    let mut tiny_config = hidden_spaces_config();
    tiny_config.ui.mobile_width_threshold = 0;
    let mut help_state = ClientShellState::new(ClientShellConfig::from_config(&tiny_config));
    help_state.set_endpoint_status(&ClientEndpointId::Local, ClientEndpointStatus::Connecting);
    help_state.mode = ClientShellMode::Prefix;
    let help_base = help_state.compose(20, 6).expect("tiny help baseline");
    help_state.overlay = Some(ClientShellOverlay::Help(ClientHelpOverlay {
        query: TextEditor::default(),
        search_focused: false,
        scroll: 5,
    }));
    let help_unfit = help_state.compose(20, 6).expect("tiny help unfit");
    assert_eq!(help_unfit.cells, help_base.cells);
    let Some(ClientShellOverlay::Help(help)) = &help_state.overlay else {
        panic!("expected Help overlay");
    };
    assert_eq!(help.scroll, 5);

    for (cols, rows) in [(7u16, 5u16), (20, 9), (100, 10)] {
        let (mut modal_state, _) = state_with_config(&tiny_config, false, 2);
        modal_state.pane_surface = None;
        modal_state.mode = ClientShellMode::Prefix;
        let baseline = modal_state
            .compose(cols, rows)
            .expect("small modal baseline");

        modal_state.overlay = Some(ClientShellOverlay::ProductAnnouncement(
            crate::app::state::ProductAnnouncementState {
                version: "0.9.5".into(),
                id: "ann-2".into(),
                title: "news".into(),
                body: "body".into(),
                scroll: 5,
                preview: false,
            },
        ));
        let ann_unfit = modal_state
            .compose(cols, rows)
            .expect("small announcement unfit");
        assert_eq!(
            ann_unfit.cells, baseline.cells,
            "ProductAnnouncement ({cols}x{rows}) must not dim or paint ghost box"
        );
        assert_eq!(modal_state.hits.overlay_primary, Rect::default());
        let Some(ClientShellOverlay::ProductAnnouncement(ann)) = &modal_state.overlay else {
            panic!("expected ProductAnnouncement overlay");
        };
        assert_eq!(ann.scroll, 5);

        modal_state.overlay = Some(ClientShellOverlay::ReleaseNotes(
            crate::app::state::ReleaseNotesState {
                version: "0.9.5".into(),
                body: "notes".into(),
                scroll: 5,
                preview: false,
            },
        ));
        let notes_unfit = modal_state
            .compose(cols, rows)
            .expect("small release notes unfit");
        assert_eq!(
            notes_unfit.cells, baseline.cells,
            "ReleaseNotes ({cols}x{rows}) must not dim or paint ghost box"
        );
        assert_eq!(modal_state.hits.overlay_primary, Rect::default());
        let Some(ClientShellOverlay::ReleaseNotes(notes)) = &modal_state.overlay else {
            panic!("expected ReleaseNotes overlay");
        };
        assert_eq!(notes.scroll, 5);
    }

    for (cols, rows) in [(7u16, 5u16), (20, 9), (100, 12)] {
        let (mut ob_state, _) = state_with_config(&tiny_config, false, 2);
        ob_state.pane_surface = None;
        ob_state.mode = ClientShellMode::Prefix;
        let baseline = ob_state
            .compose(cols, rows)
            .expect("small onboarding baseline");
        ob_state.overlay = Some(ClientShellOverlay::Onboarding);
        let ob_unfit = ob_state
            .compose(cols, rows)
            .expect("small onboarding unfit");
        assert_eq!(
            ob_unfit.cells, baseline.cells,
            "Onboarding ({cols}x{rows}) must not dim or paint ghost box"
        );
        assert_eq!(ob_state.hits.overlay_primary, Rect::default());
    }
}

#[test]
fn live_config_reload_toggles_sidebar_show_spaces_end_to_end() {
    for multi in [false, true] {
        let mut config = Config::default();
        assert!(config.ui.sidebar_show_spaces);
        let (mut state, _) = state_with_config(&config, multi, 4);
        let sidebar_w = config.ui.sidebar_width;
        let expected_top = if multi { " machines" } else { " spaces" };

        // Start with sidebar_show_spaces = true.
        let frame_shown = state.compose(100, 24).expect("shown");
        assert!(sidebar_row_text(&frame_shown, 0, sidebar_w).starts_with(expected_top));
        assert!(!state.hits.workspaces.is_empty());
        assert_ne!(state.hits.sidebar_section_divider, Rect::default());
        assert_ne!(state.hits.workspace_body, Rect::default());
        assert!(state.hits.agent_body.y > 2);
        assert!(state.hits.agent_sort_toggle.y > 0);
        assert!(state.hits.global_launcher.y < 23);
        if multi {
            assert!(!state.hits.machines.is_empty());
        }

        // Live-reload to sidebar_show_spaces = false.
        config.ui.sidebar_show_spaces = false;
        let reload_off = state.config.apply_live_config(&config, &[], &[]);
        assert!(reload_off.is_empty());
        let frame_hidden = state.compose(100, 24).expect("hidden");
        assert!(sidebar_row_text(&frame_hidden, 0, sidebar_w).starts_with(" agents"));
        assert!(state.hits.workspaces.is_empty());
        assert!(state.hits.machines.is_empty());
        assert_eq!(state.hits.sidebar_section_divider, Rect::default());
        assert_eq!(state.hits.workspace_body, Rect::default());
        assert_eq!(state.hits.agent_body.y, 2);
        assert_eq!(state.hits.agent_sort_toggle.y, 0);
        assert_eq!(state.hits.global_launcher.y, 23);

        // Live-reload back to sidebar_show_spaces = true.
        config.ui.sidebar_show_spaces = true;
        let reload_on = state.config.apply_live_config(&config, &[], &[]);
        assert!(reload_on.is_empty());
        let frame_restored = state.compose(100, 24).expect("restored");
        assert!(sidebar_row_text(&frame_restored, 0, sidebar_w).starts_with(expected_top));
        assert!(!state.hits.workspaces.is_empty());
        assert_ne!(state.hits.sidebar_section_divider, Rect::default());
        assert_ne!(state.hits.workspace_body, Rect::default());
        assert!(state.hits.agent_body.y > 2);
        assert!(state.hits.agent_sort_toggle.y > 0);
        assert!(state.hits.global_launcher.y < 23);
        if multi {
            assert!(!state.hits.machines.is_empty());
        }
    }
}

#[test]
fn toggle_sidebar_stale_navigation_flag_does_not_swallow_focus_reveal() {
    for multi in [false, true] {
        let mut config = hidden_spaces_config();
        let (mut state, _) = state_with_config(&config, multi, 2);
        let mut snap = snapshot_with_agents(2);
        snap.workspaces = (1..=12)
            .map(|i| ClientShellWorkspace {
                workspace_id: format!("ws_{i}"),
                active_tab_id: format!("tab_{i}"),
                new_workspace_cwd: format!("/repo-{i}"),
                number: i,
                label: format!("space-{i}"),
                custom_label: false,
                branch: Some(format!("branch-{i}")),
                git_ahead_behind: None,
                tokens: Vec::new(),
                worktree: None,
                focused: i == 12,
                agent_status: AgentStatus::Idle,
            })
            .collect();
        snap.focused_workspace_id = Some("ws_12".into());
        state.set_snapshot(Box::new(snap));
        state.set_pane_surface(surface());
        state.workspace_scroll = 0;

        // Trigger ToggleSidebar twice in Terminal mode while spaces are hidden, leaving
        // reveal_navigation_workspace = true alongside reveal_focused_workspace = true.
        let mut toggle = ClientShellInput::default();
        state.record_binding(
            KeybindMatch::Action(KeybindAction::ToggleSidebar),
            &mut toggle,
        );
        state.record_binding(
            KeybindMatch::Action(KeybindAction::ToggleSidebar),
            &mut toggle,
        );
        state.set_pane_surface(surface());
        state.reveal_focused_workspace = true;
        assert_eq!(state.mode, ClientShellMode::Terminal);
        assert!(state.reveal_navigation_workspace);

        // Reveal machines/spaces via live reload in Terminal mode -> ws_12 must scroll into view.
        config.ui.sidebar_show_spaces = true;
        assert!(state.config.apply_live_config(&config, &[], &[]).is_empty());
        state.compose(100, 20).expect("revealed with focus");
        assert!(
            state
                .hits
                .workspaces
                .iter()
                .any(|hit| hit.endpoint_id.is_local() && hit.workspace_id == "ws_12"),
            "multi={multi} expected focused off-screen ws_12 to be revealed, scroll={}",
            state.workspace_scroll
        );
        assert!(state.workspace_scroll > 0, "multi={multi}");
    }
}

#[test]
fn connected_compose_handles_undersized_overlays_without_dropping_frames_or_scroll() {
    let mut tiny_config = hidden_spaces_config();
    tiny_config.ui.mobile_width_threshold = 0;

    // 1. Onboarding (< 15 rows), ProductAnnouncement & ReleaseNotes (< 12 rows or < 26 cols),
    //    Settings (< 12 rows or < 26 cols), Help (< 10 rows or < 26 cols), Navigator (20x6),
    //    GlobalMenu & ContextMenu (2x1) all return Some(frame) in connected compose(), match the
    //    no-overlay baseline (including mode bar and no dimming), keep overlay hits empty, and
    //    preserve non-zero scroll offsets.
    for (cols, rows) in [(100u16, 14u16), (20, 9), (7, 5)] {
        let (mut state, _) = state_with_config(&tiny_config, false, 2);
        state.mode = ClientShellMode::Prefix;
        let baseline = state.compose(cols, rows).expect("connected baseline");
        assert!(state.pane_surface.is_some());
        if state.layout(cols, rows).pane_surface.width >= 8 {
            assert!(frame_rows(&baseline)[usize::from(rows - 1)].contains("PREFIX"));
        }

        state.overlay = Some(ClientShellOverlay::Onboarding);
        let ob = state
            .compose(cols, rows)
            .expect("connected onboarding unfit must not drop frame");
        assert_eq!(
            ob.cells, baseline.cells,
            "connected Onboarding ({cols}x{rows}) must match baseline with mode bar"
        );
        assert_eq!(state.hits.overlay_primary, Rect::default());
    }

    for (cols, rows) in [(100u16, 10u16), (20, 9), (7, 5)] {
        let (mut state, _) = state_with_config(&tiny_config, false, 2);
        state.mode = ClientShellMode::Prefix;
        let baseline = state.compose(cols, rows).expect("connected modal baseline");

        state.overlay = Some(ClientShellOverlay::ProductAnnouncement(
            crate::app::state::ProductAnnouncementState {
                version: "0.9.5".into(),
                id: "ann-connected".into(),
                title: "news".into(),
                body: "body".into(),
                scroll: 5,
                preview: false,
            },
        ));
        let ann = state
            .compose(cols, rows)
            .expect("connected ProductAnnouncement unfit must not drop frame");
        assert_eq!(ann.cells, baseline.cells);
        assert_eq!(state.hits.overlay_primary, Rect::default());
        assert!(matches!(
            &state.overlay,
            Some(ClientShellOverlay::ProductAnnouncement(a)) if a.scroll == 5
        ));

        state.overlay = Some(ClientShellOverlay::ReleaseNotes(
            crate::app::state::ReleaseNotesState {
                version: "0.9.5".into(),
                body: "notes".into(),
                scroll: 5,
                preview: false,
            },
        ));
        let notes = state
            .compose(cols, rows)
            .expect("connected ReleaseNotes unfit must not drop frame");
        assert_eq!(notes.cells, baseline.cells);
        assert_eq!(state.hits.overlay_primary, Rect::default());
        assert!(matches!(
            &state.overlay,
            Some(ClientShellOverlay::ReleaseNotes(n)) if n.scroll == 5
        ));

        state.open_settings_overlay();
        let settings = state
            .compose(cols, rows)
            .expect("connected Settings unfit must not drop frame");
        assert_eq!(settings.cells, baseline.cells);
        assert_eq!(state.hits.settings_popup, Rect::default());
    }

    for (cols, rows) in [(100u16, 8u16), (20, 6)] {
        let (mut state, _) = state_with_config(&tiny_config, false, 2);
        state.mode = ClientShellMode::Prefix;
        let baseline = state.compose(cols, rows).expect("connected help baseline");

        state.overlay = Some(ClientShellOverlay::Help(ClientHelpOverlay {
            query: TextEditor::default(),
            search_focused: false,
            scroll: 5,
        }));
        let help = state
            .compose(cols, rows)
            .expect("connected Help unfit must not drop frame");
        assert_eq!(help.cells, baseline.cells);
        assert_eq!(state.hits.help_popup, Rect::default());
        assert!(matches!(
            &state.overlay,
            Some(ClientShellOverlay::Help(h)) if h.scroll == 5
        ));

        state.open_navigator_overlay();
        if cols < 26 || rows < 8 {
            let nav = state
                .compose(cols, rows)
                .expect("connected Navigator unfit must not drop frame");
            assert_eq!(nav.cells, baseline.cells);
            assert_eq!(state.hits.navigator_popup, Rect::default());
        }
    }

    // GlobalMenu & ContextMenu on tiny 2x1 connected frame must also not return None.
    let (mut state, _) = state_with_config(&tiny_config, false, 2);
    let tiny_base = state.compose(2, 1).expect("tiny connected baseline");
    state.overlay = Some(ClientShellOverlay::GlobalMenu(ClientGlobalMenuOverlay {
        highlighted: 0,
    }));
    let gm = state
        .compose(2, 1)
        .expect("connected GlobalMenu unfit must not drop frame");
    assert_eq!(gm.cells, tiny_base.cells);
    assert!(state.hits.global_menu_rows.is_empty());

    state.overlay = Some(ClientShellOverlay::ContextMenu(ClientContextMenuOverlay {
        target: ClientContextMenuTarget::Workspace {
            workspace_id: "ws_1".into(),
            is_git: false,
            is_linked_worktree: false,
            has_worktree_children: false,
            close_group: false,
            collapsed: false,
        },
        x: 0,
        y: 0,
        highlighted: 0,
    }));
    let cm = state
        .compose(2, 1)
        .expect("connected ContextMenu unfit must not drop frame");
    assert_eq!(cm.cells, tiny_base.cells);
    assert!(state.hits.context_menu_rows.is_empty());
}

#[test]
fn startup_onboarding_with_unavailable_snapshot_does_not_deadlock_input() {
    let config = hidden_spaces_config();
    let mut state = ClientShellState::new(
        ClientShellConfig::from_config(&config).with_startup_onboarding(true),
    );
    let online_profile = remote_profile();
    let online_id = ClientEndpointId::Ssh(online_profile.id.clone());
    let failed_profile = SavedSshEndpoint {
        id: ProfileId::parse("fedcba9876543210fedcba9876543210").unwrap(),
        label: "Broken".into(),
        target: "dev@broken.example".into(),
        session: "agents".into(),
        enabled: true,
    };
    let failed_id = ClientEndpointId::Ssh(failed_profile.id.clone());
    state.set_endpoint_catalog(&[online_profile, failed_profile]);
    state.set_endpoint_status(&ClientEndpointId::Local, ClientEndpointStatus::Connecting);
    state.set_endpoint_status(&online_id, ClientEndpointStatus::Online);
    state.set_endpoint_snapshot(&online_id, Box::new(snapshot()));
    state.set_endpoint_status(&failed_id, ClientEndpointStatus::Attention);
    state.set_machine_diagnostic(&failed_id, "connection refused".into());
    assert!(matches!(
        state.overlay,
        Some(ClientShellOverlay::Onboarding)
    ));
    assert!(state.snapshot.is_none());

    state.compose(100, 24).expect("unavailable onboarding");
    assert_eq!(state.hits.overlay_primary, Rect::default());

    // 1. Clicking the connected remote machine activates it (not swallowed by unrendered Onboarding).
    let remote_hit = state
        .hits
        .machines
        .iter()
        .find(|hit| hit.endpoint_id == online_id)
        .expect("online remote machine hit")
        .rect;
    let switch = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: remote_hit.right().saturating_sub(1),
        row: remote_hit.y,
        modifiers: KeyModifiers::NONE,
    })]);
    assert!(switch.actions.iter().any(|action| matches!(
        action,
        ClientShellAction::ActivateEndpoint { endpoint_id, .. } if endpoint_id == &online_id
    )));

    // 2. Clicking the failed machine's retry status badge retries it.
    let retry_badge = state
        .hits
        .machines
        .iter()
        .find(|hit| hit.endpoint_id == failed_id)
        .expect("failed remote machine hit")
        .status_badge;
    assert!(!retry_badge.is_empty());
    let retry = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: retry_badge.x,
        row: retry_badge.y,
        modifiers: KeyModifiers::NONE,
    })]);
    assert!(retry.repaint);
    assert_eq!(state.take_machine_retries(), vec![failed_id.clone()]);

    // 3. Prefix + q (default KeysConfig) detaches cleanly instead of being swallowed.
    let prefix = state.handle_input_bytes(b"\x02");
    assert_eq!(state.mode, ClientShellMode::Prefix);
    assert!(prefix.repaint);
    let detach = state.handle_input_bytes(b"q");
    assert!(detach.detach, "prefix+q must detach while snapshot is None");
    state.mode = ClientShellMode::Terminal;

    // 4. Clicking the menu launcher opens GlobalMenu, and closing it still lets Onboarding
    //    appear once the snapshot arrives.
    let launcher = state.hits.global_launcher;
    assert!(!launcher.is_empty());
    let open_menu = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: launcher.x,
        row: launcher.y,
        modifiers: KeyModifiers::NONE,
    })]);
    assert!(open_menu.repaint);
    assert!(matches!(
        state.overlay,
        Some(ClientShellOverlay::GlobalMenu(_))
    ));
    // Close GlobalMenu with Esc.
    let _ = state.handle_input_bytes(b"\x1b");
    assert!(state.overlay.is_none());

    // Once snapshot arrives, startup_onboarding re-activates Onboarding cleanly.
    state.set_snapshot(Box::new(snapshot()));
    assert!(matches!(
        state.overlay,
        Some(ClientShellOverlay::Onboarding)
    ));
    state.set_pane_surface(surface());
    state.compose(100, 24).expect("onboarding visible");
    assert!(!state.hits.overlay_primary.is_empty());
}

#[test]
fn collapsed_sidebar_short_heights_reserve_bottom_row_for_expand_toggle() {
    for multi in [false, true] {
        let mut config = Config::default();
        config.ui.sidebar_show_spaces = true;
        config.ui.sidebar_start_collapsed = true;
        config.ui.mobile_width_threshold = 0;
        let (mut state, _) = state_with_config(&config, multi, 2);
        let mut snap = snapshot_with_agents(2);
        snap.workspaces = (1..=8)
            .map(|i| ClientShellWorkspace {
                workspace_id: format!("ws_{i}"),
                active_tab_id: format!("tab_{i}"),
                new_workspace_cwd: format!("/repo-{i}"),
                number: i,
                label: format!("space-{i}"),
                custom_label: false,
                branch: Some("main".into()),
                git_ahead_behind: None,
                tokens: Vec::new(),
                worktree: None,
                focused: i == 1,
                agent_status: AgentStatus::Working,
            })
            .collect();
        snap.focused_workspace_id = Some("ws_1".into());
        state.set_snapshot(Box::new(snap));
        state.set_pane_surface(surface());

        for rows in 1u16..=6 {
            let frame = state.compose(100, rows).expect("short collapsed frame");
            let toggle = state.hits.sidebar_toggle;
            assert_eq!(
                toggle,
                Rect::new(1, rows - 1, 1, 1),
                "multi={multi} rows={rows}"
            );
            for hit in &state.hits.workspaces {
                assert!(
                    hit.rect.y < toggle.y,
                    "multi={multi} rows={rows} workspace hit {:?} overlapped toggle {:?}",
                    hit.rect,
                    toggle
                );
            }
            for hit in &state.hits.machines {
                assert!(
                    hit.rect.y < toggle.y,
                    "multi={multi} rows={rows} machine hit {:?} overlapped toggle {:?}",
                    hit.rect,
                    toggle
                );
            }
            let bottom_rail = sidebar_row_text(&frame, rows - 1, 3);
            assert_eq!(
                bottom_rail, " » ",
                "multi={multi} rows={rows} bottom rail must render clean expand toggle"
            );
        }
    }
}

#[test]
fn mouse_sidebar_toggle_sets_reveal_navigation_workspace() {
    let mut config = hidden_spaces_config();
    config.ui.sidebar_start_collapsed = true;
    let (mut state, _) = state_with_config(&config, true, 2);
    state.compose(100, 20).expect("collapsed frame");
    state.reveal_navigation_workspace = false;
    let toggle = state.hits.sidebar_toggle;
    assert!(!toggle.is_empty());

    let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: toggle.x,
        row: toggle.y,
        modifiers: KeyModifiers::NONE,
    })]);
    assert!(!state.sidebar_collapsed);
    assert!(outcome.resize);
    assert!(state.reveal_navigation_workspace);
}

#[test]
fn undersized_unrendered_overlays_do_not_swallow_input_and_resume_on_resize() {
    let mut cfg = hidden_spaces_config();
    cfg.ui.mobile_width_threshold = 0;

    // 1. Test key/text/paste/mouse pass-through for all undersized modals, then resume on resize.
    type OverlayCase = (&'static str, (u16, u16), fn(&mut ClientShellState));
    let cases: [OverlayCase; 6] = [
        ("onboarding", (100, 14), |s| {
            s.overlay = Some(ClientShellOverlay::Onboarding)
        }),
        ("product_announcement", (100, 11), |s| {
            s.overlay = Some(ClientShellOverlay::ProductAnnouncement(
                crate::app::state::ProductAnnouncementState {
                    version: "0.9.5".into(),
                    id: "ann-undersized".into(),
                    title: "news".into(),
                    body: "line\n".repeat(40),
                    scroll: 4,
                    preview: false,
                },
            ));
        }),
        ("release_notes", (100, 11), |s| {
            s.overlay = Some(ClientShellOverlay::ReleaseNotes(
                crate::app::state::ReleaseNotesState {
                    version: "0.9.5".into(),
                    body: "line\n".repeat(40),
                    scroll: 4,
                    preview: false,
                },
            ));
        }),
        ("settings", (100, 11), |s| s.open_settings_overlay()),
        ("help", (100, 9), |s| {
            s.overlay = Some(ClientShellOverlay::Help(ClientHelpOverlay {
                query: TextEditor::default(),
                search_focused: true,
                scroll: 3,
            }));
        }),
        ("navigator", (20, 6), |s| s.open_navigator_overlay()),
    ];

    for (name, (small_cols, small_rows), setup_overlay) in cases {
        let (mut state, _) = state_with_config(&cfg, false, 2);
        setup_overlay(&mut state);
        state
            .compose(small_cols, small_rows)
            .expect("undersized compose");
        assert!(
            state.active_overlay().is_none(),
            "{name} at {small_cols}x{small_rows} must not be active"
        );

        // Text commit forwards to focused pane instead of being swallowed or editing hidden modal.
        let typed = state.handle_raw_events(vec![RawInputEvent::Text(
            crate::input::TextCommit::new("hi"),
        )]);
        assert!(
            typed.requests.iter().any(|msg| matches!(
                msg,
                ClientMessage::ClientShellPaneInput { events, .. }
                    if events.iter().any(|ev| matches!(ev, ClientPaneInputEvent::TextCommit(t) if t == "hi"))
            )),
            "{name}: Text must reach focused pane when overlay does not fit"
        );

        // Paste forwards to focused pane instead of being swallowed.
        let pasted = state.handle_raw_events(vec![RawInputEvent::Paste("clip".into())]);
        assert!(
            pasted.requests.iter().any(|msg| matches!(
                msg,
                ClientMessage::ClientShellPaneInput { events, .. }
                    if events.iter().any(|ev| matches!(ev, ClientPaneInputEvent::Paste(t) if t == "clip"))
            )),
            "{name}: Paste must reach focused pane when overlay does not fit"
        );

        // Default prefix + q detaches instead of being swallowed.
        let _ = state.handle_input_bytes(b"\x02");
        assert_eq!(state.mode, ClientShellMode::Prefix, "{name}: prefix works");
        let detach = state.handle_input_bytes(b"q");
        assert!(detach.detach, "{name}: prefix+q detaches");
        state.mode = ClientShellMode::Terminal;

        // Clicking sidebar_toggle toggles sidebar instead of being swallowed by unrendered overlay.
        let toggle = state.hits.sidebar_toggle;
        if !toggle.is_empty() {
            let click = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: toggle.x,
                row: toggle.y,
                modifiers: KeyModifiers::NONE,
            })]);
            assert!(
                state.sidebar_collapsed && click.resize,
                "{name}: mouse click must reach chrome when overlay is unrendered"
            );
            state.sidebar_collapsed = false;
            state.set_pane_surface(surface());
        }

        // Resizing back to 100x24 resumes the overlay cleanly.
        state.compose(100, 24).expect("resized compose");
        assert!(
            state.active_overlay().is_some(),
            "{name}: overlay must resume once viewport fits"
        );
    }

    // 2. On mobile with rows <= 14 and Onboarding open, mobile switcher is not suppressed.
    let (mut mobile, _) = state_with_config(&hidden_spaces_config(), false, 2);
    mobile.overlay = Some(ClientShellOverlay::Onboarding);
    mobile.mode = ClientShellMode::Navigate;
    let frame = mobile
        .compose(60, 14)
        .expect("mobile undersized onboarding");
    assert!(mobile.active_overlay().is_none());
    let text = frame_rows(&frame).join("\n");
    assert!(
        text.contains("spaces") || !mobile.hits.workspaces.is_empty(),
        "mobile switcher must render when Onboarding is undersized"
    );
}

#[test]
fn occluded_endpoint_notice_does_not_hijack_overlay_clicks() {
    let config = hidden_spaces_config();
    for unavailable in [false, true] {
        let (mut state, _) = state_with_config(&config, true, 2);
        if unavailable {
            state.pane_surface = None;
        }
        state.receive_machine_unavailable(
            &ClientEndpointId::Local,
            "temporary disconnect notice".into(),
        );
        assert!(state.visible_endpoint_notice.is_some());

        // Open Help overlay at 100x24 where [ esc close ] overlaps the top-right toast region.
        state.overlay = Some(ClientShellOverlay::Help(ClientHelpOverlay {
            query: TextEditor::default(),
            search_focused: false,
            scroll: 0,
        }));
        state.compose(100, 24).expect("help over notice");
        assert_eq!(
            state.hits.notification_toast,
            Rect::default(),
            "unavailable={unavailable}: overlay must clear notification_toast hit"
        );
        let close = state.hits.overlay_cancel;
        assert!(!close.is_empty());

        let click = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: close.x,
            row: close.y,
            modifiers: KeyModifiers::NONE,
        })]);
        assert!(click.repaint);
        assert!(
            state.overlay.is_none(),
            "unavailable={unavailable}: clicking Help close must close Help"
        );
        assert!(
            state.visible_endpoint_notice.is_some(),
            "unavailable={unavailable}: occluded endpoint notice must remain untouched"
        );
    }
}

#[test]
fn worktree_rename_and_confirm_close_modals_guard_tiny_heights_and_keep_hits_in_bounds() {
    let mut cfg = hidden_spaces_config();
    cfg.ui.mobile_width_threshold = 0;

    let make_overlays = || -> Vec<(&'static str, ClientShellOverlay)> {
        vec![
            (
                "rename",
                ClientShellOverlay::Rename(ClientRenameOverlay {
                    title: "rename workspace",
                    input: TextEditor::new("main", false),
                    target: ClientRenameTarget::Workspace {
                        workspace_id: "ws_1".into(),
                    },
                }),
            ),
            (
                "confirm_close",
                ClientShellOverlay::ConfirmClose(ClientConfirmCloseOverlay {
                    workspace_id: "ws_1".into(),
                    close_group: false,
                    tab_target: None,
                    title: "close workspace?".into(),
                    detail: "1 pane will close".into(),
                }),
            ),
            (
                "worktree_create",
                ClientShellOverlay::WorktreeCreate(ClientWorktreeCreateOverlay {
                    source_workspace_id: "ws_1".into(),
                    repo_name: "demo".into(),
                    branch: TextEditor::new("feat/test", false),
                    checkout_path: "/tmp/demo-feat".into(),
                    error: Some("sample error".into()),
                    creating: false,
                }),
            ),
            (
                "worktree_open",
                ClientShellOverlay::WorktreeOpen(ClientWorktreeOpenOverlay {
                    source_workspace_id: "ws_1".into(),
                    entries: vec![ClientWorktreeOpenEntry {
                        path: "/tmp/demo-wt".into(),
                        branch: Some("feat/wt".into()),
                        is_linked_worktree: true,
                        is_detached: false,
                        open_workspace_id: None,
                        label: "feat/wt".into(),
                    }],
                    selected: 0,
                    query: TextEditor::default(),
                    search_focused: false,
                    error: Some("open failed".into()),
                    opening: false,
                }),
            ),
            (
                "worktree_remove",
                ClientShellOverlay::WorktreeRemove(ClientWorktreeRemoveOverlay {
                    workspace_id: "ws_1".into(),
                    path: "/tmp/demo-wt".into(),
                    error: Some("dirty checkout".into()),
                    removing: false,
                    force_confirmation: true,
                }),
            ),
        ]
    };

    let rect_within = |r: Rect, bounds: Rect| -> bool {
        r.is_empty()
            || (r.x >= bounds.x
                && r.y >= bounds.y
                && r.right() <= bounds.right()
                && r.bottom() <= bounds.bottom())
    };

    for unavailable in [false, true] {
        for rows in 1u16..=14 {
            let cols = 100u16;
            let screen = Rect::new(0, 0, cols, rows);
            let (mut baseline_state, _) = state_with_config(&cfg, false, 2);
            if unavailable {
                baseline_state.pane_surface = None;
            }
            let baseline = baseline_state.compose(cols, rows).expect("baseline");

            for (name, overlay) in make_overlays() {
                let (mut state, _) = state_with_config(&cfg, false, 2);
                if unavailable {
                    state.pane_surface = None;
                }
                state.overlay = Some(overlay);
                let frame = state.compose(cols, rows).expect("overlay compose");
                if state.active_overlay().is_none() {
                    assert_eq!(
                        frame.cells, baseline.cells,
                        "unavailable={unavailable} {name} rows={rows}: unfit overlay must match undimmed baseline"
                    );
                    assert_eq!(state.hits.overlay_primary, Rect::default());
                    assert_eq!(state.hits.overlay_cancel, Rect::default());
                    assert!(state.hits.worktree_rows.is_empty());
                } else {
                    assert!(rect_within(state.hits.overlay_primary, screen));
                    assert!(rect_within(state.hits.overlay_clear, screen));
                    assert!(rect_within(state.hits.overlay_cancel, screen));
                    assert!(rect_within(state.hits.worktree_search, screen));
                    for (r, _) in &state.hits.worktree_rows {
                        assert!(
                            rect_within(*r, screen),
                            "unavailable={unavailable} {name} rows={rows}: worktree row {r:?} out of {screen:?}"
                        );
                    }
                    // Verify popup top and bottom borders remain intact (no content overwriting corners).
                    let buf = frame.to_ratatui_buffer().expect("buf");
                    let mut top_left = None;
                    let mut bottom_left = None;
                    for y in 0..rows {
                        for x in 0..cols {
                            let sym = buf[(x, y)].symbol();
                            if sym == "┌" && top_left.is_none() {
                                top_left = Some((x, y));
                            }
                            if sym == "└" {
                                bottom_left = Some((x, y));
                            }
                        }
                    }
                    let (lx, ty) = top_left.unwrap_or_else(|| {
                        panic!(
                            "unavailable={unavailable} {name} rows={rows}: missing top-left border"
                        )
                    });
                    let (blx, by) = bottom_left.unwrap_or_else(|| {
                        panic!("unavailable={unavailable} {name} rows={rows}: missing bottom-left border")
                    });
                    assert_eq!(lx, blx);
                    assert!(by > ty + 1);
                    for (r, _) in &state.hits.worktree_rows {
                        assert!(
                            r.y > ty && r.bottom() <= by,
                            "unavailable={unavailable} {name} rows={rows}: worktree row {r:?} outside border {ty}..{by}"
                        );
                    }
                    for btn in [
                        state.hits.overlay_primary,
                        state.hits.overlay_clear,
                        state.hits.overlay_cancel,
                    ] {
                        if !btn.is_empty() {
                            assert!(
                                btn.y > ty && btn.bottom() <= by,
                                "unavailable={unavailable} {name} rows={rows}: button {btn:?} outside border {ty}..{by}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn snapshot_gated_modals_do_not_deadlock_input_or_scroll_when_snapshot_is_none() {
    let config = hidden_spaces_config();
    let online_profile = remote_profile();
    let online_id = ClientEndpointId::Ssh(online_profile.id.clone());
    let failed_profile = SavedSshEndpoint {
        id: ProfileId::parse("fedcba9876543210fedcba9876543210").unwrap(),
        label: "Broken".into(),
        target: "dev@broken.example".into(),
        session: "agents".into(),
        enabled: true,
    };
    let failed_id = ClientEndpointId::Ssh(failed_profile.id.clone());

    let make_cases = || -> Vec<(&'static str, ClientShellOverlay)> {
        vec![
            ("onboarding", ClientShellOverlay::Onboarding),
            (
                "product_announcement",
                ClientShellOverlay::ProductAnnouncement(
                    crate::app::state::ProductAnnouncementState {
                        version: "0.9.5".into(),
                        id: "ann-none".into(),
                        title: "news".into(),
                        body: "line\n".repeat(40),
                        scroll: 7,
                        preview: false,
                    },
                ),
            ),
            (
                "release_notes",
                ClientShellOverlay::ReleaseNotes(crate::app::state::ReleaseNotesState {
                    version: "0.9.5".into(),
                    body: "line\n".repeat(40),
                    scroll: 7,
                    preview: false,
                }),
            ),
        ]
    };

    for (name, overlay) in make_cases() {
        let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
        state.set_endpoint_catalog(&[online_profile.clone(), failed_profile.clone()]);
        state.set_endpoint_status(&ClientEndpointId::Local, ClientEndpointStatus::Connecting);
        state.set_endpoint_status(&online_id, ClientEndpointStatus::Online);
        state.set_endpoint_snapshot(&online_id, Box::new(snapshot()));
        state.set_endpoint_status(&failed_id, ClientEndpointStatus::Attention);
        state.set_machine_diagnostic(&failed_id, "connection refused".into());
        state.overlay = Some(overlay);
        state.compose(100, 24).expect("compose unavailable");

        assert!(state.active_overlay().is_none(), "{name}");
        assert!(
            state.current_release_notes_input_geometry().is_none(),
            "{name}: release notes geometry must be None"
        );

        // Scroll wheel must not mutate hidden modal scroll offset.
        for kind in [MouseEventKind::ScrollDown, MouseEventKind::ScrollUp] {
            let _ = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
                kind,
                column: 50,
                row: 12,
                modifiers: KeyModifiers::NONE,
            })]);
        }
        match &state.overlay {
            Some(ClientShellOverlay::ProductAnnouncement(a)) => assert_eq!(a.scroll, 7),
            Some(ClientShellOverlay::ReleaseNotes(n)) => assert_eq!(n.scroll, 7),
            _ => {}
        }

        // Clicking online remote activates it.
        let remote_hit = state
            .hits
            .machines
            .iter()
            .find(|hit| hit.endpoint_id == online_id)
            .expect("online hit")
            .rect;
        let switch = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: remote_hit.right().saturating_sub(1),
            row: remote_hit.y,
            modifiers: KeyModifiers::NONE,
        })]);
        assert!(
            switch.actions.iter().any(|action| matches!(
                action,
                ClientShellAction::ActivateEndpoint { endpoint_id, .. } if endpoint_id == &online_id
            )),
            "{name}: clicking online remote must activate it"
        );

        // Clicking failed retry badge queues a retry.
        let retry_badge = state
            .hits
            .machines
            .iter()
            .find(|hit| hit.endpoint_id == failed_id)
            .expect("failed hit")
            .status_badge;
        let _ = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: retry_badge.x,
            row: retry_badge.y,
            modifiers: KeyModifiers::NONE,
        })]);
        assert_eq!(state.take_machine_retries(), vec![failed_id.clone()]);

        // Default prefix + q detaches cleanly.
        let _ = state.handle_input_bytes(b"\x02");
        assert_eq!(state.mode, ClientShellMode::Prefix, "{name}");
        assert!(state.handle_input_bytes(b"q").detach, "{name}");
        state.mode = ClientShellMode::Terminal;

        // Global launcher opens GlobalMenu.
        let launcher = state.hits.global_launcher;
        assert!(!launcher.is_empty(), "{name}");
        let _ = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: launcher.x,
            row: launcher.y,
            modifiers: KeyModifiers::NONE,
        })]);
        assert!(
            matches!(state.overlay, Some(ClientShellOverlay::GlobalMenu(_))),
            "{name}: global launcher must open GlobalMenu"
        );
    }
}

#[test]
fn full_screen_fallback_uses_full_width_and_clears_section_divider() {
    let mut cfg = hidden_spaces_config();
    cfg.ui.sidebar_start_collapsed = true;
    cfg.ui.sidebar_collapsed_mode = SidebarCollapsedModeConfig::Hidden;
    cfg.ui.mobile_width_threshold = 0;

    // 1. Standard width: full-width divider line (no blank trailing column), no section-divider hit,
    //    and single-endpoint renders " spaces" while multi-endpoint renders " machines".
    for multi in [false, true] {
        let (mut state, _) = state_with_config(&cfg, multi, 2);
        state.pane_surface = None;
        state.mode = ClientShellMode::Navigate;
        let frame = state.compose(40, 16).expect("full-screen fallback");
        assert_eq!(state.hits.sidebar_divider, Rect::default());
        assert_eq!(state.hits.sidebar_section_divider, Rect::default());
        assert_eq!(state.hits.sidebar_toggle, Rect::default());
        let rows = frame_rows(&frame);
        let expected = if multi { "machines" } else { "spaces" };
        assert!(rows.iter().any(|r| r.contains(expected)));
        if !multi {
            assert!(state.hits.machines.is_empty());
        }
        // The horizontal section divider fills all 40 columns without wasting column 39.
        assert!(
            rows.iter().any(|r| r == &"─".repeat(40)),
            "multi={multi}: horizontal divider must fill full width without wasted divider column: {rows:?}"
        );
    }

    // 2. Degenerate cols == 1 still renders non-blank content in FULL_SCREEN_FALLBACK.
    let (mut narrow, _) = state_with_config(&cfg, false, 2);
    narrow.pane_surface = None;
    narrow.mode = ClientShellMode::Navigate;
    let narrow_frame = narrow.compose(1, 10).expect("1-col full-screen fallback");
    assert_eq!(narrow.hits.sidebar_section_divider, Rect::default());
    let narrow_rows = frame_rows(&narrow_frame);
    assert!(
        narrow_rows.iter().any(|r| r == "─"),
        "cols=1 full-screen fallback must not waste its only column on a nonexistent divider: {narrow_rows:?}"
    );
}

#[test]
fn mouse_capture_false_preserves_sidebar_toggle_and_scroll_regions_in_compose_unavailable() {
    let mut cfg = hidden_spaces_config();
    cfg.ui.mouse_capture = false;
    let (mut state, _) = state_with_config(&cfg, false, 4);
    state
        .compose(100, 20)
        .expect("connected mouse_capture=false");
    let toggle = state.hits.sidebar_toggle;
    assert!(!toggle.is_empty());
    assert_eq!(state.hits.global_launcher, Rect::default());
    assert!(state.hits.agents.is_empty());

    // Clicking "«" collapses the sidebar and invalidates pane_surface -> compose_unavailable().
    let collapse = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: toggle.x,
        row: toggle.y,
        modifiers: KeyModifiers::NONE,
    })]);
    assert!(state.sidebar_collapsed && collapse.resize);
    assert!(state.pane_surface.is_none());

    state
        .compose(100, 20)
        .expect("unavailable collapsed mouse_capture=false");
    assert!(
        !state.hits.sidebar_toggle.is_empty(),
        "compose_unavailable must preserve hits.sidebar_toggle when mouse_capture is false"
    );
    assert_eq!(state.hits.global_launcher, Rect::default());
    assert!(state.hits.agents.is_empty());
    assert!(state.hits.workspaces.is_empty());

    // Clicking "»" re-expands cleanly; expanded compose_unavailable also preserves agent_body.
    let expand_toggle = state.hits.sidebar_toggle;
    let expand = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: expand_toggle.x,
        row: expand_toggle.y,
        modifiers: KeyModifiers::NONE,
    })]);
    assert!(!state.sidebar_collapsed && expand.resize);
    assert!(state.pane_surface.is_none());
    state
        .compose(100, 20)
        .expect("unavailable expanded mouse_capture=false");
    assert!(!state.hits.sidebar_toggle.is_empty());
    assert!(
        !state.hits.agent_body.is_empty(),
        "expanded compose_unavailable must preserve hits.agent_body for scrolling"
    );
    assert_eq!(state.hits.global_launcher, Rect::default());
    assert!(state.hits.agents.is_empty());
}

#[test]
fn narrow_widths_and_tiny_heights_keep_spaces_chrome_in_bounds_and_disjoint() {
    let disjoint = |a: Rect, b: Rect| -> bool {
        a.is_empty()
            || b.is_empty()
            || a.right() <= b.x
            || b.right() <= a.x
            || a.bottom() <= b.y
            || b.bottom() <= a.y
    };
    let within = |r: Rect, bounds: Rect| -> bool {
        r.is_empty()
            || (r.x >= bounds.x
                && r.y >= bounds.y
                && r.right() <= bounds.right()
                && r.bottom() <= bounds.bottom())
    };

    // 1. Narrow sidebar widths (cols 1..=14) with show_spaces_section = true (via Navigate mode)
    //    and attention = true/false across single and multi endpoints.
    for multi in [false, true] {
        for attention in [false, true] {
            for sidebar_w in 1u16..=14 {
                let mut cfg = hidden_spaces_config();
                cfg.ui.mobile_width_threshold = 0;
                cfg.ui.sidebar_width = sidebar_w;
                let (mut state, _) = state_with_config(&cfg, multi, 2);
                state.sidebar_width = sidebar_w;
                if attention {
                    let mut snap = snapshot_with_agents(2);
                    snap.integration_updates_available = true;
                    state.set_snapshot(Box::new(snap));
                    state.set_pane_surface(surface());
                }
                state.mode = ClientShellMode::Navigate;
                let cols = sidebar_w.saturating_add(20);
                let rows = 14u16;
                let frame = state.compose(cols, rows).expect("narrow navigate frame");
                let layout = state.layout(cols, rows);
                let sb = layout.sidebar;
                let content_right = sb.right().saturating_sub(1);

                assert!(
                    disjoint(state.hits.new_workspace, state.hits.global_launcher),
                    "multi={multi} attn={attention} sw={sidebar_w}: new_workspace {:?} overlaps global_launcher {:?}",
                    state.hits.new_workspace,
                    state.hits.global_launcher
                );
                for r in [
                    state.hits.new_workspace,
                    state.hits.global_launcher,
                    state.hits.sidebar_toggle,
                    state.hits.agent_sort_toggle,
                ] {
                    assert!(within(
                        r,
                        Rect::new(sb.x, sb.y, content_right.saturating_sub(sb.x), sb.height)
                    ));
                }
                // Vertical divider '│' at sb.right() - 1 must remain intact on every row.
                if sb.width > 0 {
                    let buf = frame.to_ratatui_buffer().expect("buf");
                    for y in sb.y..sb.bottom() {
                        assert_eq!(
                            buf[(sb.right() - 1, y)].symbol(),
                            "│",
                            "multi={multi} attn={attention} sw={sidebar_w} row={y}: divider overwritten"
                        );
                    }
                }
            }
        }
    }

    // 2. Tiny heights (rows 1..=6) when show_spaces_section is true (Navigate mode & offline
    //    multi-endpoint recovery): header, footer, sort toggle, and "«" must never collide.
    for multi in [false, true] {
        for rows in 1u16..=6 {
            let mut cfg = hidden_spaces_config();
            cfg.ui.mobile_width_threshold = 0;
            let (mut state, _) = state_with_config(&cfg, multi, 2);
            state.mode = ClientShellMode::Navigate;
            let frame = state.compose(100, rows).expect("tiny height navigate");
            let rects = [
                ("new_workspace", state.hits.new_workspace),
                ("global_launcher", state.hits.global_launcher),
                ("sidebar_toggle", state.hits.sidebar_toggle),
                ("agent_sort_toggle", state.hits.agent_sort_toggle),
            ];
            for i in 0..rects.len() {
                for j in (i + 1)..rects.len() {
                    assert!(
                        disjoint(rects[i].1, rects[j].1),
                        "multi={multi} rows={rows}: {} ({:?}) overlaps {} ({:?})",
                        rects[i].0,
                        rects[i].1,
                        rects[j].0,
                        rects[j].1
                    );
                }
            }
            if rows == 1 {
                assert_eq!(state.hits.new_workspace, Rect::default());
                assert_eq!(state.hits.global_launcher, Rect::default());
            }
            if rows == 4 || rows == 5 {
                let buf = frame.to_ratatui_buffer().expect("buf");
                let toggle = state.hits.sidebar_toggle;
                assert_eq!(buf[(toggle.x, toggle.y)].symbol(), "«");
                let sort = state.hits.agent_sort_toggle;
                assert!(!sort.is_empty());
                assert!(
                    sort.right() < toggle.x,
                    "multi={multi} rows={rows}: sort toggle {sort:?} must leave gap before collapse toggle {toggle:?}"
                );
            }
        }
    }

    // 3. Clearing spaces-dependent drag state when leaving Navigate mode prevents stale
    //    SidebarSection drags from mutating sidebar_section_split in agents-only mode.
    let (mut state, _) = state_with_config(&hidden_spaces_config(), false, 2);
    state.mode = ClientShellMode::Navigate;
    state.compose(100, 20).expect("navigate");
    let divider = state.hits.sidebar_section_divider;
    assert!(!divider.is_empty());
    let _ = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: divider.x,
        row: divider.y,
        modifiers: KeyModifiers::NONE,
    })]);
    assert!(matches!(
        state.chrome_drag,
        Some(ClientChromeDrag::SidebarSection)
    ));
    let before_split = state.sidebar_section_split;
    // Exit Navigate with Esc -> spaces hides and stale SidebarSection drag must clear.
    let _ = state.handle_input_bytes(b"\x1b");
    assert_eq!(state.mode, ClientShellMode::Terminal);
    assert!(state.chrome_drag.is_none());
    let _ = state.handle_raw_events(vec![
        RawInputEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Drag(MouseButton::Left),
            column: 5,
            row: 2,
            modifiers: KeyModifiers::NONE,
        }),
        RawInputEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Up(MouseButton::Left),
            column: 5,
            row: 2,
            modifiers: KeyModifiers::NONE,
        }),
    ]);
    assert!((state.sidebar_section_split - before_split).abs() <= f32::EPSILON);
}

#[test]
fn hidden_spaces_navigate_remote_click_activates_workspace_without_stale_spaces_mutations() {
    let many_workspaces = |snapshot: &mut ClientShellSnapshot| {
        snapshot.workspaces = (1..=8)
            .map(|number| ClientShellWorkspace {
                workspace_id: format!("ws_{number}"),
                active_tab_id: format!("tab_{number}"),
                new_workspace_cwd: format!("/repo-{number}"),
                number,
                label: format!("space-{number}"),
                custom_label: false,
                branch: Some("main".into()),
                git_ahead_behind: None,
                tokens: Vec::new(),
                worktree: None,
                focused: number == 1,
                agent_status: AgentStatus::Idle,
            })
            .collect();
        snapshot.focused_workspace_id = Some("ws_1".into());
    };

    let blocked_state = || {
        let (mut state, remote) = state_with_config(&hidden_spaces_config(), true, 4);
        let remote = remote.expect("remote endpoint");
        let mut local = snapshot_with_agents(4);
        many_workspaces(&mut local);
        let mut remote_snapshot = snapshot_with_agents(4);
        remote_snapshot.boot_id = "remote-boot".into();
        many_workspaces(&mut remote_snapshot);
        state.set_snapshot(Box::new(local));
        state.set_endpoint_snapshot(&remote, Box::new(remote_snapshot));
        state.set_pane_surface(surface());
        state.navigate_workspace_id = state.navigation_target(&remote, "ws_1");
        state.mode = ClientShellMode::Navigate;
        state.compose(100, 28).expect("blocked navigate frame");
        assert!(state.workspace_preview_action_blocked());
        assert!(state.show_spaces_section());
        (state, remote)
    };

    // A workspace click first exits Navigate, then must immediately activate the stale
    // workspace hit rather than storing a press that the hidden-section cleanup would erase.
    let (mut state, remote) = blocked_state();
    let workspace = state
        .hits
        .workspaces
        .iter()
        .find(|hit| hit.endpoint_id == remote && hit.workspace_id == "ws_1")
        .expect("remote workspace hit")
        .rect;
    let click = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: workspace.x,
        row: workspace.y,
        modifiers: KeyModifiers::NONE,
    })]);
    assert_eq!(state.mode, ClientShellMode::Terminal);
    assert!(state.navigate_workspace_id.is_none());
    assert!(state.workspace_press.is_none());
    assert!(click.actions.iter().any(|action| matches!(
        action,
        ClientShellAction::ActivateEndpoint {
            endpoint_id,
            target: Some(ClientEndpointFocusTarget::Workspace(workspace_id)),
        } if endpoint_id == &remote && workspace_id == "ws_1"
    )));

    // Section divider hits from the Navigate frame are consumed without mutating hidden state.
    let (mut state, _) = blocked_state();
    let divider = state.hits.sidebar_section_divider;
    let before_split = state.sidebar_section_split;
    state.sidebar_section_split_manual = false;
    state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: divider.x,
        row: divider.y,
        modifiers: KeyModifiers::NONE,
    })]);
    assert!(state.chrome_drag.is_none());
    assert!(!state.sidebar_section_split_manual);
    assert!((state.sidebar_section_split - before_split).abs() <= f32::EPSILON);

    // Workspace scrollbar hits from the same collapsing frame cannot change workspace_scroll.
    let (mut state, _) = blocked_state();
    let scrollbar = state.hits.workspace_scrollbar;
    assert!(!scrollbar.is_empty());
    let before_scroll = state.workspace_scroll;
    state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: scrollbar.x,
        row: scrollbar.bottom().saturating_sub(1),
        modifiers: KeyModifiers::NONE,
    })]);
    assert!(state.chrome_drag.is_none());
    assert_eq!(state.workspace_scroll, before_scroll);
}

#[test]
fn undersized_overlay_does_not_block_pane_link_activation_completion() {
    let start_link = |state: &mut ClientShellState| {
        state.compose(100, 28).expect("normal frame");
        let pane = state.hits.panes[0].clone();
        let outcome = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: pane.inner_rect.x + 2,
            row: pane.inner_rect.y + 1,
            modifiers: KeyModifiers::CONTROL,
        })]);
        match &outcome.actions[..] {
            [ClientShellAction::Endpoint { request, .. }] => request.id.clone(),
            actions => panic!("expected link request, got {actions:?}"),
        }
    };
    let park_undersized_onboarding = |state: &mut ClientShellState| {
        state.overlay = Some(ClientShellOverlay::Onboarding);
        // Keep the previously composed pane hits intact while making only the overlay
        // viewport-gating decision report the onboarding as unrendered.
        state.last_composed_size = Some((20, 20));
        assert!(state.active_overlay().is_none());
        assert!(state.overlay.is_some());
    };
    let link_result = |url: Option<&str>| {
        Ok(crate::api::schema::ResponseResult::PaneLinkActivated {
            url: url.map(str::to_owned),
            handled: false,
        })
    };

    let mut safe_url = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    safe_url.set_snapshot(Box::new(snapshot()));
    safe_url.set_pane_surface(surface());
    let request_id = start_link(&mut safe_url);
    park_undersized_onboarding(&mut safe_url);
    let (_, actions) = safe_url.handle_endpoint_result(
        "boot-1",
        &request_id,
        link_result(Some("https://example.test")),
    );
    assert!(matches!(
        &actions[..],
        [ClientShellAction::OpenSafeWebUrl(url)] if url == "https://example.test"
    ));

    let mut replay = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    replay.set_snapshot(Box::new(snapshot()));
    replay.set_pane_surface(surface());
    let request_id = start_link(&mut replay);
    park_undersized_onboarding(&mut replay);
    let (_, actions) = replay.handle_endpoint_result("boot-1", &request_id, link_result(None));
    assert!(matches!(&actions[..], [ClientShellAction::ReplayMouse(_)]));

    let mut resized = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    resized.set_snapshot(Box::new(snapshot()));
    resized.set_pane_surface(surface());
    let request_id = start_link(&mut resized);
    park_undersized_onboarding(&mut resized);
    resized.compose(100, 28).expect("active overlay frame");
    assert!(resized.active_overlay().is_some());
    let (_, actions) = resized.handle_endpoint_result("boot-1", &request_id, link_result(None));
    assert!(actions.is_empty());
}

#[test]
fn mobile_unavailable_navigate_uses_desktop_fallback_hits_and_resumes_switcher() {
    let mut config = hidden_spaces_config();
    config.ui.mobile_width_threshold = 100;
    let (mut state, remote) = state_with_config(&config, true, 10);
    let remote = remote.expect("remote endpoint");
    state.pane_surface = None;
    state.navigate_workspace_id = state.navigation_target(&remote, "ws_1");
    state.mode = ClientShellMode::Navigate;
    state.compose(20, 24).expect("mobile unavailable frame");
    assert!(state.mobile_layout_active());
    assert!(!state.hits.mobile_switcher_active);
    assert!(!state.hits.machines.is_empty());
    assert!(!state.hits.workspaces.is_empty());
    assert!(!state.hits.agent_body.is_empty());

    let machine = state
        .hits
        .machines
        .iter()
        .find(|hit| hit.endpoint_id == remote)
        .expect("desktop fallback machine hit")
        .rect;
    let click = state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: machine.x,
        row: machine.y,
        modifiers: KeyModifiers::NONE,
    })]);
    assert!(click.actions.iter().any(|action| matches!(
        action,
        ClientShellAction::ActivateEndpoint { endpoint_id, .. } if endpoint_id == &remote
    )));

    let (mut scroll_state, _) = state_with_config(&config, true, 10);
    scroll_state.pane_surface = None;
    scroll_state.mode = ClientShellMode::Navigate;
    scroll_state.compose(20, 24).expect("second mobile frame");
    assert!(!scroll_state.hits.mobile_switcher_active);
    let point = (
        scroll_state.hits.agent_body.x,
        scroll_state.hits.agent_body.y + 1,
    );
    scroll_state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: point.0,
        row: point.1,
        modifiers: KeyModifiers::NONE,
    })]);
    assert_eq!(scroll_state.mobile_switcher_scroll, 0);
    assert!(scroll_state.agent_scroll > 0 || scroll_state.hits.agent_max_scroll == 0);

    let (mut resume_state, _) = state_with_config(&config, true, 2);
    resume_state.overlay = Some(ClientShellOverlay::Onboarding);
    resume_state.mobile_switcher_suspended = true;
    resume_state
        .compose(20, 20)
        .expect("undersized mobile frame");
    assert!(resume_state.active_overlay().is_none());
    assert!(resume_state.resume_mobile_switcher_if_ready());
    assert!(!resume_state.mobile_switcher_suspended);
    assert_eq!(resume_state.mode, ClientShellMode::Terminal);
    assert!(resume_state.navigate_workspace_id.is_none());
}

#[test]
fn narrow_width_modal_sweeps_keep_unfit_frames_undimmed_and_fit_hits_in_bounds() {
    type OverlaySetupCase = (&'static str, fn(&mut ClientShellState));

    let config = hidden_spaces_config();
    let setups: [OverlaySetupCase; 6] = [
        ("onboarding", |state| {
            state.overlay = Some(ClientShellOverlay::Onboarding)
        }),
        ("announcement", |state| {
            state.overlay = Some(ClientShellOverlay::ProductAnnouncement(
                crate::app::state::ProductAnnouncementState {
                    version: "0.9.5".into(),
                    id: "narrow".into(),
                    title: "news".into(),
                    body: "line\n".repeat(20),
                    scroll: 0,
                    preview: false,
                },
            ))
        }),
        ("release_notes", |state| {
            state.overlay = Some(ClientShellOverlay::ReleaseNotes(
                crate::app::state::ReleaseNotesState {
                    version: "0.9.5".into(),
                    body: "line\n".repeat(20),
                    scroll: 0,
                    preview: false,
                },
            ))
        }),
        ("settings", |state| {
            state.overlay = Some(ClientShellOverlay::Settings(ClientSettingsOverlay {
                section: ClientSettingsSection::Theme,
                selected: 0,
                original_theme_name: String::new(),
                original_palette: ClientShellConfig::from_config(&Config::default()).palette,
                theme_preview: None,
                integrations: Vec::new(),
                integration_messages: Vec::new(),
                loading_integrations: false,
                installing_integrations: false,
            }))
        }),
        ("help", |state| {
            state.overlay = Some(ClientShellOverlay::Help(ClientHelpOverlay {
                query: TextEditor::default(),
                search_focused: false,
                scroll: 0,
            }))
        }),
        ("navigator", ClientShellState::open_navigator_overlay),
    ];

    for cols in 1u16..=30 {
        for (name, setup) in setups {
            let (mut baseline_state, _) = state_with_config(&config, false, 2);
            let baseline = baseline_state.compose(cols, 20).expect("baseline");
            let (mut state, _) = state_with_config(&config, false, 2);
            setup(&mut state);
            let frame = state.compose(cols, 20).expect("overlay frame");
            if state.active_overlay().is_none() {
                assert_eq!(frame.cells, baseline.cells, "{name} at {cols} cols");
                assert_eq!(state.hits.overlay_primary, Rect::default());
            } else {
                let screen = Rect::new(0, 0, cols, 20);
                for hit in [
                    state.hits.overlay_primary,
                    state.hits.overlay_clear,
                    state.hits.overlay_cancel,
                    state.hits.help_popup,
                    state.hits.settings_popup,
                    state.hits.navigator_popup,
                ] {
                    assert!(
                        hit.is_empty()
                            || (hit.x >= screen.x
                                && hit.y >= screen.y
                                && hit.right() <= screen.right()
                                && hit.bottom() <= screen.bottom()),
                        "{name} at {cols} cols has out-of-bounds hit {hit:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn tiny_menus_do_not_render_empty_border_boxes_or_swallow_input() {
    type MenuSetupCase = (&'static str, fn() -> ClientShellOverlay);

    let make_context_menu = || {
        ClientShellOverlay::ContextMenu(ClientContextMenuOverlay {
            target: ClientContextMenuTarget::Workspace {
                workspace_id: "ws_1".into(),
                is_git: false,
                is_linked_worktree: false,
                has_worktree_children: false,
                close_group: false,
                collapsed: false,
            },
            x: 0,
            y: 0,
            highlighted: 0,
        })
    };
    let make_global_menu =
        || ClientShellOverlay::GlobalMenu(ClientGlobalMenuOverlay { highlighted: 0 });
    let menus: [MenuSetupCase; 2] = [("global", make_global_menu), ("context", make_context_menu)];
    for (name, make_menu) in menus {
        for (cols, rows) in [(20u16, 2u16), (2u16, 20u16)] {
            let (mut baseline_state, _) = state_with_config(&hidden_spaces_config(), false, 2);
            let baseline = baseline_state.compose(cols, rows).expect("baseline");
            let (mut state, _) = state_with_config(&hidden_spaces_config(), false, 2);
            state.overlay = Some(make_menu());
            let frame = state.compose(cols, rows).expect("menu frame");
            assert!(state.active_overlay().is_none(), "{name} at {cols}x{rows}");
            assert_eq!(frame.cells, baseline.cells, "{name} at {cols}x{rows}");
            assert!(state.hits.global_menu_rows.is_empty());
            assert!(state.hits.context_menu_rows.is_empty());
        }
        let (mut state, _) = state_with_config(&hidden_spaces_config(), false, 2);
        state.overlay = Some(make_menu());
        state.compose(20, 20).expect("fitting menu frame");
        assert!(state.active_overlay().is_some());
        assert!(
            !state.hits.global_menu_rows.is_empty() || !state.hits.context_menu_rows.is_empty()
        );
    }
}

#[test]
fn narrow_navigator_status_dot_never_overwrites_popup_border() {
    let (mut state, _) = state_with_config(&hidden_spaces_config(), true, 4);
    state.open_navigator_overlay();
    state.compose(10, 12).expect("narrow navigator");
    assert!(state.active_overlay().is_some());
    let popup = state.hits.navigator_popup;
    assert!(popup.width >= 4 && popup.height >= 9);
    let buffer = state
        .compose(10, 12)
        .expect("second frame")
        .to_ratatui_buffer()
        .expect("ratatui buffer");
    let border_x = popup.right().saturating_sub(1);
    for y in popup.y + 1..popup.bottom().saturating_sub(1) {
        assert_eq!(
            buffer[(border_x, y)].symbol(),
            "│",
            "navigator right border overwritten at ({border_x}, {y})"
        );
    }
}

#[test]
fn settings_integrations_status_waits_for_available_content_height() {
    for loading in [true, false] {
        let (mut state, _) = state_with_config(&hidden_spaces_config(), false, 2);
        state.overlay = Some(ClientShellOverlay::Settings(ClientSettingsOverlay {
            section: ClientSettingsSection::Integrations,
            selected: 0,
            original_theme_name: String::new(),
            original_palette: ClientShellConfig::from_config(&Config::default()).palette,
            theme_preview: None,
            integrations: Vec::new(),
            integration_messages: Vec::new(),
            loading_integrations: loading,
            installing_integrations: false,
        }));
        let tiny = state.compose(100, 12).expect("minimum settings frame");
        assert!(state.active_overlay().is_some());
        let text = frame_rows(&tiny).join("\n");
        assert!(!text.contains("loading integrations"));
        assert!(!text.contains("no integration targets available"));

        let taller = state.compose(100, 16).expect("taller settings frame");
        let text = frame_rows(&taller).join("\n");
        assert!(text.contains(if loading {
            "loading integrations"
        } else {
            "no integration targets available"
        }));
    }
}
