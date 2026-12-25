use super::*;
impl Discussion {
    pub(super) unsafe fn choose_reaction(&mut self, ui: &Ui, current: String) {
        let d = ui.discussion;
        self.current = current;
        self.choices = REACTIONS.iter().map(|s| s.to_string()).collect();
        if !self.current.is_empty() {
            self.choices.push(tr!(remove_reaction).into());
        }
        self.value.clear();
        d.picker.clear();
        for item in &self.choices {
            d.picker.push(crate::i18n::reaction(item));
        }
        d.picker.select(
            self.choices
                .iter()
                .position(|r| *r == self.current)
                .unwrap_or(0),
        );
        self.view = View::Picker;
        d.mode(self.view, &tr!(react_to, self.who()), false);
        ui.feedback(
            d.status,
            &tr!(
                current_reaction_use_arrows_and_enter,
                if self.current.is_empty() {
                    tr!(none)
                } else {
                    crate::i18n::reaction(&self.current)
                }
            ),
        );
    }
    pub(super) unsafe fn leave_people(&mut self, ui: &Ui) -> bool {
        if self.entry != VK_C {
            return true;
        }
        self.people.clear();
        self.people_pager.reset();
        self.begin(Op::CloseRoster);
        self.list(ui);
        false
    }
}
