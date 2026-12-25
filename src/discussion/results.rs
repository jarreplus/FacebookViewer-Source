use super::*;
impl App {
    pub unsafe fn poll_discussion(&mut self) {
        let d = self.ui.discussion;
        let Some(s) = self.discussion.as_mut() else {
            return;
        };
        if s.web_open || s.job.is_none() {
            return;
        }
        let report = match s.watch() {
            request::Watch::Pending => return,
            request::Watch::AnnounceLoading => {
                let op = s.job.as_ref().map(|j| j.op);
                if matches!(op, Some(Op::More | Op::Next)) {
                    if s.view == View::List {
                        self.ui.feedback(d.status, tr!(loading_more_comments));
                        self.play("loading.wav");
                    } else if let Some(j) = &mut s.job {
                        j.announced = false;
                    }
                } else if s.view == View::People {
                    self.ui.feedback(d.status, tr!(loading_more_people));
                }
                return;
            }
            request::Watch::Ready(report) => Ok(report),
            request::Watch::Failed(msg) => Err(msg),
        };
        let Some(job) = s.job.take() else { return };
        let op = job.op;
        if s.uncertain && report.is_err() {
            if let Some(key) = s.mutation.take() {
                self.unconfirmed.insert(key);
            }
            trace!("상호작용 결과 미확인 단계={op:?} 자동재전송=false");
        }
        if report.is_ok() && matches!(op, Op::Reacted | Op::Edited | Op::Sent) {
            if let Some(key) = s.mutation.take() {
                self.unconfirmed.remove(&key);
            }
        }
        trace!(
            "게시물 상호작용 단계={op:?} 성공={} 경과_ms={}",
            report.is_ok(),
            job.start.elapsed().as_millis()
        );
        if s.notice.is_some() && report.is_err() {
            let s = self.discussion.take().unwrap();
            self.end_discussion(s);
            self.play("loaded.wav");
            self.open_notice_web(false);
            return;
        }
        let Ok(report) = report else {
            let err_msg = report.err().unwrap_or(tr!(action_failed));
            if matches!(op, Op::More | Op::Next) {
                let announced = s.comments_pager.fail_exhausted() || job.announced;
                if s.view == View::List {
                    d.error(err_msg);
                    if announced {
                        self.play("loaded.wav");
                    }
                }
                return;
            }
            if matches!(op, Op::ScrollRoster | Op::MorePeople) {
                s.people_pager.fail_exhausted();
                if s.view == View::People {
                    d.error(tr!(no_more_people));
                }
                return;
            }
            let message = if s.uncertain && s.entry == VK_R {
                tr!(reaction_unconfirmed_press_o_to_check)
            } else if s.uncertain {
                tr!(result_unknown_no_automatic_retry_check_with)
            } else {
                err_msg
            };
            if matches!(s.entry, VK_R | SHOW_REACTORS) {
                let s = self.discussion.take().unwrap();
                self.end_discussion(s);
                self.ui.error(message);
                return;
            }
            if matches!(op, Op::Roster | Op::SwitchRoster) {
                s.begin(Op::CloseRoster);
            }
            if s.view == View::Write {
                EnableWindow(d.input, 1);
                EnableWindow(d.accept, (!s.uncertain) as i32);
                SetFocus(d.input);
            } else {
                s.uncertain = false;
                s.entry = VK_C;
                s.show_list(&self.ui);
                if matches!(
                    op,
                    Op::Aim | Op::React | Op::Reacted | Op::Picker | Op::Hover
                ) {
                    s.begin(Op::Dismiss);
                }
            }
            d.error(message);
            if matches!(op, Op::Load | Op::Expand | Op::Children) {
                self.play("loaded.wav");
            }
            return;
        };
        match op {
            Op::OpenRoster => s.begin(Op::SwitchRoster),
            Op::SwitchRoster => s.begin(Op::Roster),
            Op::ScrollRoster => match s.people_pager.note_probe(report.probe) {
                crate::pager::ProbeEffect::Exhausted => {
                    if s.view == View::People {
                        d.error(tr!(no_more_people));
                    }
                }
                crate::pager::ProbeEffect::AnnounceLoading => {
                    let notify = s.view == View::People;
                    s.begin_paging(Op::MorePeople, notify);
                    if notify {
                        self.ui.feedback(d.status, tr!(loading_more_people));
                    }
                }
                crate::pager::ProbeEffect::Continue => s.begin_paging(Op::MorePeople, false),
            },
            Op::Roster | Op::MorePeople => {
                if op == Op::Roster {
                    SendMessageW(d.filter, CB_RESETCONTENT, 0, 0);
                    for choice in &report.choices {
                        SendMessageW(d.filter, CB_ADDSTRING, 0, wide(choice).as_ptr() as isize);
                    }
                    SendMessageW(d.filter, CB_SETCURSEL, s.tab, 0);
                    d.people.clear();
                    s.people.clear();
                }
                let mut seen: std::collections::HashSet<_> =
                    s.people.iter().map(|p| p.url.clone()).collect();
                for p in report.people {
                    if !seen.insert(p.url.clone()) {
                        continue;
                    }
                    let label = if p.kind.is_empty() {
                        p.name.clone()
                    } else {
                        format!("{}, {}", p.name, crate::i18n::reaction(&p.kind))
                    };
                    if d.people.push(&label) {
                        s.people.push(p);
                    }
                }
                if op == Op::Roster {
                    if !s.people.is_empty() {
                        d.people.select(0);
                    }
                    s.view = View::People;
                    d.mode(s.view, &tr!(reaction_counts_by_type, s.who()), false);
                } else {
                    let loaded = s.people_pager.on_items(
                        s.people.len(),
                        d.people.index(),
                        s.view == View::People && GetFocus() == d.people.hwnd,
                    );
                    if let Some(next_idx) = loaded.advance_to {
                        d.people.select_and_notify(next_idx);
                    }
                    if s.view != View::People {
                        return;
                    }
                }

                trace!(
                    "공감 명단 종류={} 표시={}",
                    report.choices.len(),
                    s.people.len()
                );
                if s.people.is_empty() {
                    self.ui
                        .feedback(d.status, tr!(no_names_available_shift_tab_to_choose));
                } else {
                    self.ui.feedback(
                        d.status,
                        &tr!(people_shift_tab_category_enter_timeline_w, s.people.len()),
                    );
                }
            }
            Op::Manage => match s.management {
                Some(Management::Edit) => s.begin(Op::Edit),
                Some(Management::Delete) => s.begin(Op::Delete),
                None => d.error(tr!(action_unverified_stopped)),
            },
            Op::Edit => s.begin(Op::SelectEdit),
            Op::SelectEdit => s.begin(Op::Replace),
            Op::Replace => s.begin(Op::SaveEdit),
            Op::SaveEdit => s.begin(Op::Edited),
            Op::Delete => s.begin(Op::ConfirmDelete),
            Op::ConfirmDelete => s.begin(Op::Deleted),
            Op::Edited | Op::Deleted => {
                EnableWindow(d.input, 1);
                EnableWindow(d.accept, 1);
                let deleted = op == Op::Deleted;
                s.uncertain = false;
                let mut keep = s.target.clone();
                if deleted {
                    if let Some(row) = s.rows.iter().find(|r| r.id == s.target) {
                        keep = row.parent.clone();
                    }
                    s.rows.retain(|r| r.id != s.target && r.parent != s.target);
                    s.expanded.remove(&s.target);
                }
                for row in report.rows {
                    if let Some(item) = s.rows.iter_mut().find(|v| v.id == row.id) {
                        *item = row;
                    }
                }
                if let Some(post) = self.posts.iter_mut().find(|p| p.url == s.url) {
                    post.comments = report.count;
                    self.ui.action_labels(post);
                }
                set(d.input, "");
                s.value.clear();
                s.fill(d, &keep);
                s.show_list(&self.ui);
                self.ui.feedback(
                    d.status,
                    if deleted {
                        tr!(deleted)
                    } else {
                        tr!(changes_saved)
                    },
                );
                self.play("interaction.wav");
            }
            Op::Aim => s.begin(Op::React),
            Op::More => match s.comments_pager.note_probe(report.probe) {
                crate::pager::ProbeEffect::Exhausted => {
                    if s.view == View::List {
                        d.error(tr!(no_more_comments_found));
                    }
                }
                crate::pager::ProbeEffect::AnnounceLoading => {
                    let notify = s.view == View::List;
                    s.begin_paging(Op::Next, notify);
                    if notify {
                        self.ui.feedback(d.status, tr!(loading_more_comments));
                        self.play("loading.wav");
                    }
                }
                crate::pager::ProbeEffect::Continue => s.begin_paging(Op::Next, false),
            },
            Op::Expand => s.begin(Op::Children),
            Op::Hover => s.begin(Op::Picker),
            Op::NewComment => {
                s.rows = report.rows;
                s.write = report.write;
                s.begin(Op::Prepare);
            }
            Op::Prepare => s.begin(Op::Insert),
            Op::Insert => s.begin(Op::Submit),
            Op::Submit => s.begin(Op::Sent),
            Op::React => s.begin(Op::Reacted),
            Op::Picker => {
                // A choice is only a request. Verify the live target and controls before clicking.
                let already = s.value == report.current;
                let changed = !s.current.is_empty() && s.current != report.current;
                let unavailable = !s.value.is_empty() && !report.choices.contains(&s.value);
                if already || changed || unavailable {
                    let msg = if already {
                        tr!(already_selected)
                    } else if changed {
                        tr!(reaction_changed_refresh_before_retrying)
                    } else {
                        tr!(reaction_unavailable)
                    };
                    if s.entry == VK_R {
                        let s = self.discussion.take().unwrap();
                        self.end_discussion(s);
                        if already {
                            self.ui.announce(msg, self.ui.voice_enabled);
                        } else {
                            self.ui.error(msg);
                        }
                    } else {
                        s.begin(Op::Dismiss);
                        s.show_list(&self.ui);
                        if already {
                            self.ui.feedback(d.status, msg);
                        } else {
                            d.error(msg);
                        }
                    }
                } else {
                    s.current = report.current;
                    s.begin(Op::Aim);
                }
            }
            Op::Reacted => {
                s.uncertain = false;
                if s.target.is_empty() {
                    if let Some((index, post)) = self
                        .posts
                        .iter_mut()
                        .enumerate()
                        .find(|(_, p)| p.url == s.url)
                    {
                        post.reacted = s.value.clone();
                        self.ui.action_labels(post);
                        self.ui.update_post(&self.posts, index, self.preview);
                    }
                } else if let Some(updated) = report.rows.into_iter().find(|r| r.id == s.target) {
                    if let Some(row) = s.rows.iter_mut().find(|r| r.id == updated.id) {
                        *row = updated;
                    }
                    let keep = s.target.clone();
                    s.fill(d, &keep);
                }
                let msg = if s.value.is_empty() {
                    tr!(reaction_removed).into()
                } else {
                    tr!(applied, crate::i18n::reaction(&s.value))
                };
                if s.entry != VK_C {
                    let s = self.discussion.take().unwrap();
                    self.end_discussion(s);
                    self.ui.announce(&msg, self.ui.voice_enabled);
                } else {
                    s.show_list(&self.ui);
                    self.ui.feedback(d.status, &msg);
                }
                self.play("interaction.wav");
            }
            Op::Load | Op::Next | Op::Children | Op::Sent => {
                let mut keep = s.selected(d).map(|r| r.id.clone()).unwrap_or_default();
                let mut positions: std::collections::HashMap<_, _> = s
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(i, r)| (r.id.clone(), i))
                    .collect();
                let added = report
                    .rows
                    .iter()
                    .filter(|r| !positions.contains_key(&r.id))
                    .count();
                let reload = op == Op::Load && !s.rows.is_empty();
                if op == Op::Load {
                    s.rows = report.rows;
                    s.comments_pager.reset();
                } else {
                    let fresh = if op == Op::Children {
                        report
                            .rows
                            .iter()
                            .find(|r| !positions.contains_key(&r.id) && r.parent == s.target)
                            .map(|r| r.id.clone())
                    } else {
                        None
                    };
                    for row in report.rows {
                        if let Some(&i) = positions.get(&row.id) {
                            s.rows[i] = row;
                        } else {
                            // ordered() groups replies by parent, independent of arrival order.
                            positions.insert(row.id.clone(), s.rows.len());
                            s.rows.push(row);
                        }
                    }
                    if op == Op::Children {
                        s.expanded.insert(s.target.clone());
                    }
                    if op == Op::Sent {
                        s.comments_pager.reset();
                        keep = report.added;
                        if let Some(r) =
                            s.rows.iter().find(|r| r.id == keep && !r.parent.is_empty())
                        {
                            s.expanded.insert(r.parent.clone());
                        }
                        set(d.input, "");
                        s.value.clear();
                        s.uncertain = false;
                        EnableWindow(d.input, 1);
                        EnableWindow(d.accept, 1);
                        s.entry = VK_C;
                    } else if let Some(id) = fresh {
                        keep = id;
                    }
                }
                if !report.count.is_empty() {
                    if let Some(post) = self.posts.iter_mut().find(|p| p.url == s.url) {
                        post.comments = report.count.clone();
                        self.ui.action_labels(post);
                    }
                }
                if let Some((id, parent)) = s.notice.take() {
                    if !parent.is_empty() {
                        s.expanded.insert(parent);
                    }
                    keep = id;
                    trace!("알림 처리 댓글 위치 확인");
                }
                s.write = report.write;
                let announced = if op == Op::Next {
                    s.sync_list(d, &keep, s.sort == 0);
                    let loaded = s.comments_pager.on_items(
                        s.visible.len(),
                        d.list.index(),
                        s.view == View::List && GetFocus() == d.list.hwnd,
                    );
                    if let Some(next_idx) = loaded.advance_to {
                        d.list.select_and_notify(next_idx);
                        s.availability(d);
                    }
                    trace!("댓글 수신 표시={} 전체={}", s.visible.len(), s.rows.len());
                    if s.view == View::List {
                        self.ui.feedback(
                            d.status,
                            &tr!(new_total, report.count, added, s.visible.len()),
                        );
                        loaded.announced_loading || job.announced || added > 0
                    } else {
                        false
                    }
                } else {
                    s.fill(d, &keep);
                    trace!("댓글 수신 표시={} 전체={}", s.visible.len(), s.rows.len());
                    s.entry = VK_C;
                    s.show_list(&self.ui);
                    if op == Op::Sent {
                        self.ui.feedback(d.status, tr!(post_confirmed));
                    } else if op == Op::Children {
                        self.ui
                            .feedback(d.status, &tr!(replies_added_items, added, s.visible.len()));
                    } else if reload {
                        self.ui.feedback(
                            d.status,
                            &tr!(new_total, report.count, added, s.visible.len()),
                        );
                    } else if s.visible.is_empty() {
                        self.ui
                            .feedback(d.status, tr!(no_comments_visible_f5_refresh_f6_web));
                    } else {
                        self.ui.feedback(
                            d.status,
                            &tr!(
                                items_enter_read_b_reply_r_react,
                                report.count,
                                s.visible.len()
                            ),
                        );
                    }
                    true
                };
                if announced {
                    self.play(if op == Op::Sent {
                        "interaction.wav"
                    } else {
                        "loaded.wav"
                    });
                }
            }
            Op::Dismiss | Op::CloseRoster => {}
        }
    }
}
