use super::*;

pub(super) enum Watch {
    Pending,
    AnnounceLoading,
    Ready(Report),
    Failed(&'static str),
}

impl Discussion {
    pub(super) unsafe fn watch(&mut self) -> Watch {
        let stale = self.job.as_ref().is_some_and(|job| {
            job.generation.is_some_and(|expected_gen| {
                let current_gen = match job.op {
                    Op::ScrollRoster | Op::MorePeople => self.people_pager.generation(),
                    _ => self.comments_pager.generation(),
                };
                expected_gen != current_gen
            })
        });
        if stale {
            self.job = None;
            return Watch::Pending;
        }
        let Some(job) = &mut self.job else {
            return Watch::Pending;
        };
        let elapsed = job.start.elapsed();
        let op = job.op;
        if self.notice.is_some() && op == Op::Load && elapsed > Duration::from_secs(5) {
            return Watch::Failed(tr!(cannot_locate_notification_comment));
        }
        if op.is_paging() {
            let outcome = match op {
                Op::ScrollRoster | Op::MorePeople => self.people_pager.poll_timeout(),
                _ => self.comments_pager.poll_timeout(),
            };
            if matches!(outcome, crate::pager::PollOutcome::TimedOut { .. }) {
                return Watch::Failed(match op {
                    Op::ScrollRoster | Op::MorePeople => tr!(no_more_people),
                    _ => tr!(no_more_comments_found),
                });
            }
        } else if elapsed
            > Duration::from_secs(match op {
                Op::Load | Op::Sent | Op::NewComment => 16,
                Op::Hover | Op::OpenRoster if self.target.is_empty() => 16,
                Op::Children => 8,
                _ => 6,
            })
        {
            return Watch::Failed(match op {
                Op::Children => tr!(no_new_replies_found),
                _ => tr!(no_response_confirmed_press_f5),
            });
        }
        if let Some(rx) = &job.rx {
            let report = match rx.try_recv() {
                Ok(Some(v)) => v,
                Err(TryRecvError::Empty) => return Watch::Pending,
                _ => return Watch::Failed(tr!(cannot_read_facebook_page)),
            };
            job.rx = None;
            // An explicit refusal from the page precedes any submit or click.
            // Keep the lock on lost responses and failures during verification.
            if op.writes()
                && matches!(
                    report.state.as_str(),
                    "draft" | "stale" | "missing" | "login"
                )
            {
                self.uncertain = false;
            }
            match report.state.as_str() {
                "wait" => return Watch::Pending,
                "unavailable"
                    if op == Op::Hover
                        && self.target.is_empty()
                        && elapsed < Duration::from_secs(3) =>
                {
                    return Watch::Pending
                }
                "ok" => {}
                "login" => return Watch::Failed(tr!(login_required_press_f5_on_home)),
                "missing" => return Watch::Failed(tr!(comment_not_found_refresh)),
                "draft" => return Watch::Failed(tr!(editor_or_text_unverified_not_sent_draft)),
                "noRoster" if self.target.is_empty() && elapsed < Duration::from_secs(3) => {
                    return Watch::Pending
                }
                "noRoster" => return Watch::Failed(tr!(no_reaction_list_available)),
                "empty" => {
                    return Watch::Failed(match op {
                        Op::More | Op::Next => tr!(no_more_comments_found),
                        Op::ScrollRoster | Op::MorePeople => tr!(no_more_people),
                        _ => tr!(no_more_items),
                    })
                }
                "stale" => return Watch::Failed(tr!(target_changed_or_unverified_press_f5)),
                _ => return Watch::Failed(tr!(action_unavailable_here_check_with_f6)),
            }
            // Facebook can expose the count tabs before adding any profile links.
            if op == Op::Roster && report.people.is_empty() && elapsed < Duration::from_secs(4) {
                return Watch::Pending;
            }
            if op == Op::MorePeople {
                let known: std::collections::HashSet<_> =
                    self.people.iter().map(|p| p.url.as_str()).collect();
                if report.people.iter().all(|p| known.contains(p.url.as_str())) {
                    return match self.people_pager.note_probe(report.probe) {
                        crate::pager::ProbeEffect::AnnounceLoading => {
                            job.announced = true;
                            Watch::AnnounceLoading
                        }
                        crate::pager::ProbeEffect::Exhausted => Watch::Failed(tr!(no_more_people)),
                        crate::pager::ProbeEffect::Continue => Watch::Pending,
                    };
                }
            }
            if op == Op::NewComment && !report.write {
                if elapsed < Duration::from_secs(6) {
                    return Watch::Pending;
                }
                return Watch::Failed(tr!(comment_box_missing_draft_kept));
            }
            if let Some((id, parent)) = &self.notice {
                if op == Op::Load
                    && (!report
                        .rows
                        .iter()
                        .any(|r| &r.id == id && &r.parent == parent)
                        || !parent.is_empty()
                            && !report
                                .rows
                                .iter()
                                .any(|r| &r.id == parent && r.parent.is_empty()))
                {
                    return Watch::Pending;
                }
            }
            if op == Op::Load && report.rows.is_empty() && elapsed < Duration::from_secs(3) {
                return Watch::Pending;
            }
            if matches!(op, Op::Next | Op::Children) {
                let known: std::collections::HashSet<_> =
                    self.rows.iter().map(|r| r.id.as_str()).collect();
                if !report.rows.iter().any(|r| {
                    let relevant = if op == Op::Children {
                        r.parent == self.target
                    } else {
                        r.parent.is_empty()
                    };
                    relevant && !known.contains(r.id.as_str())
                }) {
                    if op == Op::Next {
                        return match self.comments_pager.note_probe(report.probe) {
                            crate::pager::ProbeEffect::AnnounceLoading => {
                                job.announced = true;
                                Watch::AnnounceLoading
                            }
                            crate::pager::ProbeEffect::Exhausted => {
                                Watch::Failed(tr!(no_more_comments_found))
                            }
                            crate::pager::ProbeEffect::Continue => Watch::Pending,
                        };
                    }
                    return Watch::Pending;
                }
            }
            return Watch::Ready(report);
        }
        if (matches!(op, Op::Roster | Op::Load) && elapsed < Duration::from_millis(850))
            || (matches!(op, Op::Sent | Op::Reacted | Op::Edited | Op::Deleted)
                && elapsed < Duration::from_millis(1200))
        {
            return Watch::Pending;
        }
        let id = match op {
            Op::Load
            | Op::Next
            | Op::Children
            | Op::NewComment
            | Op::MorePeople
            | Op::More
            | Op::CloseRoster
            | Op::Roster
            | Op::SwitchRoster
            | Op::ScrollRoster => "",
            _ => &self.target,
        };
        let mut request = serde_json::json!({
            "op": op.wire(), "url": self.url, "id": id, "tab": self.tab, "own": self.own
        });
        if op == Op::Picker && !job.tried_menu && elapsed >= Duration::from_millis(1400) {
            job.tried_menu = true;
            request["tryMenu"] = serde_json::json!(true);
        }
        if self.management.is_some() {
            request["original"] = serde_json::json!(self.original);
        }
        if matches!(
            op,
            Op::Aim
                | Op::React
                | Op::Reacted
                | Op::Insert
                | Op::Submit
                | Op::Sent
                | Op::Replace
                | Op::SaveEdit
                | Op::Edited
        ) {
            request["value"] = serde_json::json!(self.value);
            request["previous"] = serde_json::json!(self.current);
        }
        if op == Op::Sent {
            request["before"] =
                serde_json::json!(self.rows.iter().map(|r| &r.id).collect::<Vec<_>>());
        }
        let script = format!(
            "({})({}, {})",
            crate::i18n::script(include_str!("../discussion.js")),
            request,
            crate::web::FACEBOOK
        );
        let Some(web) = self.web.as_ref() else {
            return Watch::Failed(tr!(cannot_open_original_page));
        };
        let Ok(rx) = web.read_page(script) else {
            return Watch::Failed(tr!(cannot_start_facebook_request));
        };
        job.rx = Some(rx);
        if op.writes() {
            self.uncertain = true;
        }
        Watch::Pending
    }
}
