//! Explicit, read-only access to the existing scoped forensic transcript.
use super::*;

impl App {
    pub(super) fn conversation_detail_target(&self) -> Option<(&str, &Option<String>)> {
        if self.composer_active() && self.conversing_with_child() {
            let target = self.compose.reviewer_targets.get(&self.compose.scope)?;
            Some((&target.job, &target.attempt))
        } else if self.view == View::Conversation && self.grouped_activity() {
            let (group, _) = self.progress.selected()?;
            Some((group.child.as_deref()?, &group.attempt))
        } else {
            None
        }
    }

    pub(super) fn open_conversation_details(&mut self, store: &Store) -> Result<()> {
        let (child, attempt) = self
            .conversation_detail_target()
            .map(|(child, attempt)| (child.to_owned(), attempt.clone()))
            .context("Select an agent conversation or activity record first")?;
        let session = self.session().context("No selected session")?;
        let snapshot =
            crate::tui::reviewers::read(&crate::application::LiveApplication::new(store), session)?
                .context("Agent conversation unavailable")?;
        if attempt.is_none() || snapshot.checkpoint.attempt != attempt {
            bail!("The agent attempt changed or its identity is unavailable. Use the full session dump for historical evidence; no other conversation was opened.");
        }
        let index = snapshot
            .jobs()
            .iter()
            .position(|job| job.id == child)
            .context("The selected agent is no longer in this group")?;
        let text = crate::tui::reviewers::transcript(
            &crate::application::LiveApplication::new(store),
            session,
            &snapshot,
            index,
        )?;
        self.compose.details_scroll =
            (self.composer_active() && self.conversing_with_child()).then_some(self.detail_scroll);
        self.context_detail = Some(format!("Conversation details · {child} agent\nRead-only captured evidence. Includes recorded model inputs, outputs, tool results and error feedback; no requests are sent.\n\n{text}"));
        self.detail_scroll = 0;
        Ok(())
    }
}
