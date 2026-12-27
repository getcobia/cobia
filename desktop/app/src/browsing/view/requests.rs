// SPDX-License-Identifier: AGPL-3.0-or-later

use iced_widget::{column, row};

use super::*;

pub(super) fn requests<'a>(b: &'a Browsing, look: &Look) -> View<'a> {
    let mut page = column![row![
        heading("Requests", look),
        space().width(Fill),
        button(if b.can().manage_shows { "Add media" } else { "Request media" }, look)
            .primary()
            .icon(Icon::Plus)
            .on_press(AppMessage::Navigate(Route::Discover))
            .boxed()
    ]]
    .width(Fill);
    let Some(d) = b.data(&Key::Requests) else { return page.push((pending(b, &Key::Requests, look)).boxed()).boxed() };
    if d.requests.is_empty() {
        return page.push((layout::empty("No requests yet", None, look)).boxed()).boxed();
    }
    for pending_group in [true, false] {
        let mut list = Column::<View<'a>>::new().spacing(8);
        for r in d.requests.iter().filter(|r| (r.state == "PENDING") == pending_group) {
            let to = r.title.as_ref().map(|t| Route::Title(t.id as u64));
            let to = to.or_else(|| r.book.as_ref().map(|b| Route::Book(b.id as u64)));
            let download = r.download.as_ref().map(|d| d.state.as_str());
            let kind =
                (r.kind != "SHOW" && !r.kind.is_empty()).then(|| super::discover::kind_label(&r.kind).to_owned());
            let about = kind.into_iter().chain(r.year.map(|y| y.to_string())).collect::<Vec<_>>().join(" · ");
            let mut details = column![
                row![
                    title_link(&r.name, to, look),
                    text(about, ty::XS, look.ink_3),
                    if download == Some("READY") { badge("Available", Tone::Ok, look) } else { state(&r.state, look) }
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                row![
                    if let Some(user) = r.user.as_ref().filter(|u| b.viewer().is_none_or(|v| v.id != u.id)) {
                        watch_image(
                            b,
                            user.avatar.as_deref(),
                            media::avatar(
                                &user.username,
                                user.avatar.as_deref().and_then(|p| b.images.get(p)),
                                16.0,
                                None,
                                look,
                            ),
                        )
                    } else {
                        space().boxed()
                    },
                    text(
                        format!(
                            "{} asked {}{}",
                            if r.user.as_ref().is_some_and(|u| b.viewer().is_some_and(|v| v.id == u.id)) {
                                "You"
                            } else {
                                r.user.as_ref().map_or("Someone", |u| u.username.as_str())
                            },
                            relative(r.created_at),
                            r.library.as_ref().map(|l| format!(" · for {l}")).unwrap_or_default()
                        ),
                        ty::XS,
                        look.ink_3
                    )
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            ]
            .spacing(4)
            .width(Fill);
            if let Some(release) = &r.release {
                let size = release.size.filter(|n| *n > 0).map(bytes);
                let words = [release.title.clone(), release.source.clone()].into_iter().chain(size);
                details = details.push(text(words.collect::<Vec<_>>().join(" · "), ty::XS, look.ink_3).boxed());
            }
            if let Some(note) = &r.note {
                details = details.push((text(format!("“{note}”"), ty::S13, look.ink_2)).boxed());
            }
            if r.state == "APPROVED"
                && let Some(aired) = r.aired.filter(|n| *n > 0)
            {
                details = details
                    .push((progress(Some(r.have.unwrap_or(0) as f32 / aired as f32), look.ok, look)).boxed())
                    .push((text(format!("{} of {aired} episodes", r.have.unwrap_or(0)), ty::XS, look.ink_3)).boxed());
            }
            if let Some(d) = r.download.as_ref().filter(|d| d.state == "DOWNLOADING") {
                let share = row![
                    container(progress(Some(d.progress as f32), look.info, look)).width(Fill.max(384)),
                    text(format!("{}%", (d.progress * 100.0) as i64), ty::XS, look.ink_3)
                ];
                details = details.push(share.spacing(12).align_y(Alignment::Center).boxed());
            } else if download == Some("FAILED") {
                let words = if b.can().downloads {
                    "It couldn't be added; see why in Downloads"
                } else {
                    "It couldn't be added"
                };
                details = details.push(text(words, ty::XS, look.danger).boxed());
            }
            let mut actions = Vec::new();
            if r.state == "PENDING" {
                if b.can().manage_requests {
                    actions.push(
                        button("Decline", look)
                            .plain()
                            .small()
                            .on_press_maybe((!b.busy).then(|| act(b, Action::Decline(r.id))))
                            .boxed(),
                    );
                    actions.push(
                        button("Approve", look)
                            .primary()
                            .small()
                            .on_press_maybe((!b.busy).then(|| act(b, Action::Approve(r.id))))
                            .boxed(),
                    );
                } else if r.user.as_ref().is_some_and(|u| b.viewer().is_some_and(|v| v.id == u.id)) {
                    actions.push(
                        button("Cancel", look).plain().small().on_press(act(b, Action::CancelRequest(r.id))).boxed(),
                    );
                }
            }
            list = list.push(
                (raised(
                    row![picture(b, r.poster.as_deref(), 56.0, 84.0, 10.0, look), details, line(actions)]
                        .spacing(16)
                        .align_y(Alignment::Start)
                        .boxed(),
                    look,
                ))
                .boxed(),
            );
        }
        if d.requests.iter().any(|r| (r.state == "PENDING") == pending_group) {
            page = page.push(
                (section(
                    if pending_group {
                        if b.can().manage_requests { "Waiting for you" } else { "Waiting for approval" }
                    } else {
                        "Earlier"
                    },
                    list.boxed(),
                    look,
                ))
                .boxed(),
            );
        }
    }
    page.boxed()
}
