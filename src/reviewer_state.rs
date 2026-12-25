//! Neutral reviewer observations; display wording must never drive routing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewerStatus {
    ReportRetained,
    ReplySaved,
    WaitingReply,
    CommandUncertain,
    CommandSaved,
    CommandFailed,
    Stopped,
    Paused,
    Stopping,
    UnfinishedBilling,
    WaitingHuman,
    HumanUnfinished,
    Running,
    Unfinished,
    Queued,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReviewerState {
    pub status: ReviewerStatus,
    pub queued_guidance: usize,
}
impl ReviewerState {
    pub fn waiting_reply(self) -> bool {
        self.status == ReviewerStatus::WaitingReply
    }
    pub fn needs_input(self) -> bool {
        matches!(
            self.status,
            ReviewerStatus::ReplySaved
                | ReviewerStatus::Paused
                | ReviewerStatus::Stopped
                | ReviewerStatus::Unfinished
                | ReviewerStatus::UnfinishedBilling
                | ReviewerStatus::HumanUnfinished
        )
    }
}
