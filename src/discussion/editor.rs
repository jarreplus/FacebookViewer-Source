use super::*;
impl Discussion {
    pub(super) unsafe fn compose(&mut self, ui: &Ui, id: String) {
        let d = ui.discussion;
        set(
            d.input_label,
            if id.is_empty() {
                tr!(enter_comment)
            } else {
                tr!(enter_reply)
            },
        );
        self.target = id;
        self.management = None;
        self.original.clear();
        self.view = View::Write;
        self.uncertain = false;
        set(d.input, "");
        EnableWindow(d.input, 1);
        EnableWindow(d.accept, 1);
        d.mode(
            self.view,
            &tr!(
                on,
                self.who(),
                if self.target.is_empty() {
                    tr!(comment)
                } else {
                    tr!(reply)
                }
            ),
            self.write,
        );
        ui.feedback(d.status, tr!(enter_new_line_ctrl_enter_post_esc));
    }
    pub(super) unsafe fn modify(&mut self, ui: &Ui, row: Comment, delete: bool) {
        let d = ui.discussion;
        if !row.mine {
            d.error(tr!(only_your_own_comments_can_be_edited));
            return;
        }
        if delete
            && !confirm(
                d.window,
                &tr!(
                    delete_this_replies_may_also_be_deleted,
                    if row.parent.is_empty() {
                        tr!(comment)
                    } else {
                        tr!(reply)
                    },
                    row.body.chars().take(240).collect::<String>()
                ),
            )
        {
            SetFocus(d.field(self.view));
            return;
        }
        self.mutation = None;
        self.target = row.id;
        self.original = row.body;
        self.uncertain = false;
        if delete {
            self.management = Some(Management::Delete);
            self.begin(Op::Manage);
            ui.feedback(d.status, tr!(deleting_comment));
        } else {
            set(
                d.input_label,
                if row.parent.is_empty() {
                    tr!(edit_comment)
                } else {
                    tr!(edit_reply)
                },
            );
            self.management = Some(Management::Edit);
            self.view = View::Write;
            EnableWindow(d.input, 1);
            EnableWindow(d.accept, 1);
            set(d.input, &self.original.replace('\n', "\r\n"));
            d.mode(
                self.view,
                if row.parent.is_empty() {
                    tr!(edit_my_comment)
                } else {
                    tr!(edit_my_reply)
                },
                self.write,
            );
            ShowWindow(d.generate, SW_HIDE);
            set(d.accept, tr!(save_ctrl_enter));
            SendMessageW(d.input, EM_SETSEL, 0, 0);
            ui.feedback(d.status, tr!(ctrl_enter_saves_esc_cancels));
        }
    }
}
