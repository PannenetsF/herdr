use super::agent_view::pane_matches_active_agent_view;
use super::AppState;
use crate::app::state::ToastKind;
use crate::config::AgentNotificationPolicy;
use crate::layout::PaneId;

impl AppState {
    /// Whether an agent-state notification for `pane_id` is allowed under the
    /// configured `[ui.notifications] agent_policy`.
    ///
    /// [`AgentNotificationPolicy::All`] keeps the historical behavior and
    /// allows every agent transition. [`AgentNotificationPolicy::VisibleAttention`]
    /// keeps only needs-attention events (an agent blocked on input) for panes
    /// currently presented in the active agent view; finished/done and
    /// working/idle transitions, and panes filtered out of the view, stay
    /// silent.
    ///
    /// This governs agent sounds and popups, including delayed deliveries that
    /// are re-evaluated against the latest view. It never applies to the custom
    /// `notification.show` API or update-available notices, which are routed
    /// independently.
    pub(crate) fn agent_notification_allowed(&self, pane_id: PaneId, kind: ToastKind) -> bool {
        match self.notification_config.agent_policy {
            AgentNotificationPolicy::All => true,
            AgentNotificationPolicy::VisibleAttention => {
                kind == ToastKind::NeedsAttention && pane_matches_active_agent_view(self, pane_id)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::schema::{
        AgentViewBuiltinField, AgentViewContext, AgentViewField, AgentViewFilter,
        AgentViewSetParams, AgentViewValue,
    };
    use crate::config::AgentNotificationPolicy;
    use crate::detect::{Agent, AgentState};
    use crate::workspace::Workspace;
    use std::collections::HashMap;
    use std::time::Instant;

    fn two_workspace_state() -> AppState {
        let mut state = AppState::test_new();
        state.workspaces = vec![Workspace::test_new("one"), Workspace::test_new("two")];
        state.ensure_test_terminals();
        state.active = Some(0);
        // Sidebar entries only include agent panes, so mark each terminal as a
        // blocked agent the way a real StateChanged event would.
        for ws_idx in 0..state.workspaces.len() {
            let id = state.workspaces[ws_idx].tabs[0].root_pane;
            let terminal_id = state.workspaces[ws_idx].tabs[0].panes[&id]
                .attached_terminal_id
                .clone();
            let terminal = state.terminals.get_mut(&terminal_id).unwrap();
            terminal.detected_agent = Some(Agent::Claude);
            terminal.state = AgentState::Blocked;
        }
        state
    }

    fn pane_id(state: &AppState, ws_idx: usize) -> PaneId {
        state.workspaces[ws_idx].tabs[0].root_pane
    }

    fn set_agent_token(state: &mut AppState, ws_idx: usize, token: &str, value: &str) {
        let id = pane_id(state, ws_idx);
        let terminal_id = state.workspaces[ws_idx].tabs[0].panes[&id]
            .attached_terminal_id
            .clone();
        state
            .terminals
            .get_mut(&terminal_id)
            .unwrap()
            .metadata_tokens
            .patch(
                HashMap::from([(token.to_string(), Some(value.to_string()))]),
                None,
                Instant::now(),
            );
    }

    fn current_workspace_view() -> AgentViewSetParams {
        AgentViewSetParams {
            source: "test.views".to_string(),
            label: None,
            filter: Some(AgentViewFilter::Eq {
                field: AgentViewField::Builtin(AgentViewBuiltinField::WorkspaceId),
                value: AgentViewValue::Context {
                    context: AgentViewContext::CurrentWorkspaceId,
                },
            }),
            sort: Vec::new(),
        }
    }

    fn radar_manual_view() -> AgentViewSetParams {
        AgentViewSetParams {
            source: "test.radar".to_string(),
            label: None,
            filter: Some(AgentViewFilter::Eq {
                field: AgentViewField::Token {
                    token: "dn_session".to_string(),
                },
                value: AgentViewValue::String("manual".to_string()),
            }),
            sort: Vec::new(),
        }
    }

    #[test]
    fn all_policy_allows_every_agent_notification_kind() {
        let state = two_workspace_state();
        let pane = pane_id(&state, 1);
        assert!(state.agent_notification_allowed(pane, ToastKind::NeedsAttention));
        assert!(state.agent_notification_allowed(pane, ToastKind::Finished));
    }

    #[test]
    fn visible_attention_without_view_override_keeps_only_attention() {
        let mut state = two_workspace_state();
        state.notification_config.agent_policy = AgentNotificationPolicy::VisibleAttention;
        let pane = pane_id(&state, 1);
        assert!(state.agent_notification_allowed(pane, ToastKind::NeedsAttention));
        assert!(!state.agent_notification_allowed(pane, ToastKind::Finished));
        assert!(!state.agent_notification_allowed(pane, ToastKind::UpdateInstalled));
    }

    #[test]
    fn visible_attention_rejects_attention_for_pane_hidden_by_view() {
        let mut state = two_workspace_state();
        state.notification_config.agent_policy = AgentNotificationPolicy::VisibleAttention;
        // Active workspace is ws 0, so the current-workspace filter hides ws 1.
        state.agent_view_override = Some(current_workspace_view());
        assert!(state.agent_notification_allowed(pane_id(&state, 0), ToastKind::NeedsAttention));
        assert!(!state.agent_notification_allowed(pane_id(&state, 1), ToastKind::NeedsAttention));
    }

    #[test]
    fn visible_attention_radar_token_hides_worker_thread_pane() {
        let mut state = two_workspace_state();
        state.notification_config.agent_policy = AgentNotificationPolicy::VisibleAttention;
        set_agent_token(&mut state, 0, "dn_session", "manual");
        set_agent_token(&mut state, 1, "dn_session", "thread");
        state.agent_view_override = Some(radar_manual_view());

        // The manual session stays audible; the worker thread is hidden.
        assert!(state.agent_notification_allowed(pane_id(&state, 0), ToastKind::NeedsAttention));
        assert!(!state.agent_notification_allowed(pane_id(&state, 1), ToastKind::NeedsAttention));
    }
}
