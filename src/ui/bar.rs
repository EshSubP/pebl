use super::theme::Tok;
use super::{keys, len, seg, seg_len, segb, Painter, Seg};
use crate::model::TaskState;
use crate::view::{
    AskView, Broadcast, CheckBadge, Clip, CompareView, Finish, InboxView, Layout, Mode, NameFrom,
    NewProject, NoticeKind, Peek, PlanView, PromptStep, PromptsView, QueueView, SearchView, View,
};

fn shell_line(v: &View) -> bool {
    matches!(v.mode, Mode::Normal)
        && v.shell
            .as_ref()
            .is_some_and(|s| !s.open && (s.running.is_some() || s.done.is_some()))
}

pub fn height(v: &View) -> u16 {
    if shell_line(v) {
        return 2;
    }
    match &v.mode {
        Mode::NewProject(np) => prompt_rows(np, 200).len() as u16 + 2,
        Mode::Peek(pk) => pk.lines.len() as u16 + 5,
        Mode::Broadcast(b) => broadcast_rows(b) as u16 + 2,
        Mode::Inbox(iv) => inbox_rows(iv) as u16 + 3,
        Mode::Ask(av) => 2 * ask_shown(av, v.layout.short_keys()) as u16 + 5,
        Mode::Queue(qv) => queue_rows(qv) as u16 + 3,
        Mode::Plan(pv) => pv.rows.len() as u16 + u16::from(pv.more > 0) + 3,
        Mode::Compare(cv) => cv.rows.len().max(1) as u16 + 4 + u16::from(cv.confirm),
        Mode::Search(_) | Mode::Prompts(_) if v.layout.short_keys() => 10,
        Mode::Search(_) | Mode::Prompts(_) => 12,
        Mode::Finish(f) => finish_rows(f, v.flash.as_deref()).len() as u16 + 2,
        _ => 1,
    }
}

pub fn render(v: &View, p: &mut Painter) {
    let h = p.h();
    if let Mode::NewProject(np) = &v.mode {
        let rows = prompt_rows(np, p.w().max(0) as usize);
        for (i, row) in rows.iter().enumerate() {
            p.segs(0, i as i32, row);
        }
        p.caret(10 + seg_len(&rows[2][1..]) as i32, 2);
        if h >= 2 {
            let w = p.w();
            p.hl(0, h - 2, w);
        }
    }
    if let Mode::Finish(f) = &v.mode {
        for (i, row) in finish_rows(f, v.flash.as_deref()).iter().enumerate() {
            p.segs(0, i as i32, row);
        }
        if h >= 2 {
            let w = p.w();
            p.hl(0, h - 2, w);
        }
    }
    if let Mode::Broadcast(b) = &v.mode {
        broadcast(b, p);
        if h >= 2 {
            let w = p.w();
            p.hl(0, h - 2, w);
        }
    }
    if let Mode::Plan(pv) = &v.mode {
        plan(pv, p);
        if h >= 2 {
            let w = p.w();
            p.hl(0, h - 2, w);
        }
    }
    if let Mode::Queue(qv) = &v.mode {
        queue(qv, p);
        if h >= 2 {
            let w = p.w();
            p.hl(0, h - 2, w);
        }
    }
    if let Mode::Compare(cv) = &v.mode {
        compare(cv, p);
        if h >= 2 {
            let w = p.w();
            p.hl(0, h - 2, w);
        }
    }
    if let Mode::Ask(av) = &v.mode {
        ask(av, p, v.layout.short_keys());
        if h >= 2 {
            let w = p.w();
            p.hl(0, h - 2, w);
        }
    }
    if let Mode::Inbox(iv) = &v.mode {
        inbox(iv, p);
        if h >= 2 {
            let w = p.w();
            p.hl(0, h - 2, w);
        }
    }
    if let Mode::Prompts(pv) = &v.mode {
        prompts(pv, p, !v.layout.short_keys());
        if h >= 2 {
            let w = p.w();
            p.hl(0, h - 2, w);
        }
    }
    if let Mode::Search(sv) = &v.mode {
        search(sv, p, !v.layout.short_keys());
        if h >= 2 {
            let w = p.w();
            p.hl(0, h - 2, w);
        }
    }
    if let Mode::Peek(pk) = &v.mode {
        peek(pk, p);
        if h >= 2 {
            let w = p.w();
            p.hl(0, h - 2, w);
        }
    }
    if shell_line(v) && h >= 2 {
        if let Some(s) = &v.shell {
            hidden_shell(s, p, h - 2);
        }
    }
    status_row(v, p, h - 1);
}

fn hidden_shell(s: &crate::view::ShellView, p: &mut Painter, y: i32) {
    let w = p.w();
    let (row, key): (Vec<Seg>, Vec<Seg>) = match (&s.running, &s.done) {
        (Some(cmd), _) => (
            vec![
                seg(" ● ", Tok::Ok),
                segb("shell", Tok::Fg),
                seg(format!(" · {cmd} · running"), Tok::Mute),
            ],
            vec![seg("ctrl+t", Tok::Fg), seg(" open", Tok::Mute)],
        ),
        (None, Some((cmd, true, detail))) => (
            vec![
                seg(" ✕ ", Tok::Err),
                segb("shell", Tok::Fg),
                seg(format!(" · {cmd} failed · "), Tok::Mute),
                seg(detail.clone(), Tok::Err),
            ],
            vec![seg("alt+c", Tok::Fg), seg(" send to Claude", Tok::Mute)],
        ),
        (None, Some((cmd, false, _))) => (
            vec![
                seg(" ✓ ", Tok::Ok),
                segb("shell", Tok::Fg),
                seg(format!(" · {cmd} finished"), Tok::Mute),
            ],
            vec![seg("alt+c", Tok::Fg), seg(" send to Claude", Tok::Mute)],
        ),
        _ => return,
    };
    let kw = seg_len(&key) as i32;
    let room = (w - kw - 3).max(1) as usize;
    let mut used = 0;
    let mut x = 0;
    for (t, tok, b) in row {
        let t = super::fit(&t, room.saturating_sub(used));
        used += len(&t);
        x = p.t(x, y, &t, tok, b);
    }
    p.segs(w - kw - 1, y, &key);
}

fn finish_rows(f: &Finish, flash: Option<&str>) -> Vec<Vec<Seg>> {
    let plural = |n: usize, one: &str, many: &str| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {many}")
        }
    };
    let mut rows = vec![
        vec![
            segb(" Finish  ", Tok::Fg),
            segb(f.branch.clone(), Tok::Acc),
            seg(" → ", Tok::Dim),
            seg(f.into.clone(), Tok::Fg),
            seg(format!("   {}", f.session), Tok::Mute),
        ],
        vec![
            seg("   ", Tok::Fg),
            seg(
                plural(f.ahead, "commit ahead", "commits ahead"),
                if f.ahead > 0 { Tok::Fg } else { Tok::Mute },
            ),
            seg(" · ", Tok::Dim),
            seg(
                plural(f.dirty, "uncommitted file", "uncommitted files"),
                if f.dirty > 0 { Tok::Acc } else { Tok::Mute },
            ),
        ],
        vec![],
    ];
    let opt = |k: &str, text: String, on: bool| {
        vec![
            seg("   ", Tok::Fg),
            segb(k.to_string(), if on { Tok::Acc } else { Tok::Dim }),
            seg(format!("  {text}"), if on { Tok::Fg } else { Tok::Dim }),
        ]
    };
    let clean = f.dirty == 0;
    if !f.conflicts.is_empty() {
        rows.insert(
            2,
            vec![
                seg("   ✕ ", Tok::Err),
                seg(
                    format!("conflicts with {} in {}", f.into, f.conflicts.join(", ")),
                    Tok::Err,
                ),
            ],
        );
        rows.push(opt(
            "c",
            format!("ask Claude to rebase onto {} and resolve them", f.into),
            true,
        ));
    }
    if f.dirty > 0 {
        rows.push(opt("a", "ask Claude to commit its changes".into(), true));
    }
    rows.push(opt(
        "m",
        format!("merge into {}, then remove the worktree", f.into),
        clean && f.ahead > 0,
    ));
    rows.push(opt(
        "p",
        if f.gh {
            "push and open a pull request (keeps the worktree)".into()
        } else {
            "push and open a pull request (needs gh)".into()
        },
        clean && f.gh,
    ));
    rows.push(opt(
        "d",
        "discard: delete the worktree, the branch and the session".into(),
        true,
    ));
    let note = if let Some(b) = &f.busy {
        Some(seg(format!("   {b}"), Tok::Acc))
    } else if f.confirm_discard {
        Some(segb(
            format!(
                "   press d again to throw away {} and {}",
                plural(f.ahead, "commit", "commits"),
                plural(f.dirty, "uncommitted file", "uncommitted files")
            ),
            Tok::Err,
        ))
    } else {
        flash.map(|m| seg(format!("   {m}"), Tok::Acc))
    };
    rows.push(vec![]);
    rows.push(note.into_iter().collect());
    rows
}

fn broadcast_rows(b: &Broadcast) -> usize {
    b.targets.len() + usize::from(b.more > 0) + 6
}

fn broadcast(b: &Broadcast, p: &mut Painter) {
    let w = p.w();
    let n = b.targets.len() + b.more;
    p.segs(
        1,
        0,
        &[
            segb("Send one prompt to ", Tok::Fg),
            segb(
                if n == 1 {
                    "1 session".to_string()
                } else {
                    format!("{n} sessions")
                },
                Tok::Acc,
            ),
        ],
    );
    p.rt(
        w - 1,
        0,
        "each gets it as its next message",
        Tok::Dim,
        false,
    );
    let mut y = 2;
    for t in &b.targets {
        let (g, gt, gb) = super::glyph(t.status);
        p.t(3, y, g, gt, gb);
        let e = p.t(5, y, &t.project, Tok::Mute, false);
        let e = p.t(e, y, " / ", Tok::Dim, false);
        p.t(
            e,
            y,
            &super::fit(&t.session, 30usize.saturating_sub((e - 5) as usize)),
            Tok::Fg,
            false,
        );
        let (word, what, tok) = match t.status {
            crate::model::Status::Running => (
                "running",
                "queued · sends when its current turn ends",
                Tok::Fg,
            ),
            crate::model::Status::Idle => ("idle", "sends now", Tok::Dim),
            _ => ("ready", "sends now", Tok::Dim),
        };
        p.t(40, y, word, Tok::Mute, false);
        p.t(52, y, what, tok, false);
        y += 1;
    }
    if b.more > 0 {
        p.t(3, y, &format!("and {} more", b.more), Tok::Dim, false);
        y += 1;
    }
    y += 1;
    p.boxed(1, y, w - 2, 3, Tok::Acc, true);
    let e = p.segs(3, y + 1, &[seg("> ", Tok::Fg)]);
    let text = fit_left(&b.text, (w - 8).max(1) as usize);
    let e = p.t(e, y + 1, &text, Tok::Fg, false);
    p.caret(e, y + 1);
}

fn snippet(text: &str, q: &str, w: usize, sel: bool) -> Vec<Seg> {
    let base = if sel { Tok::Fg } else { Tok::Mute };
    let chars: Vec<char> = text.chars().collect();
    let low: Vec<char> = chars
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    let ql: Vec<char> = q.to_lowercase().chars().collect();
    let at = if ql.is_empty() {
        None
    } else {
        low.windows(ql.len()).position(|win| win == ql.as_slice())
    };
    let Some(i) = at else {
        return vec![seg(super::fit(text, w), base)];
    };
    let st = i.saturating_sub(w.saturating_sub(ql.len()) / 3);
    let pre: String = if st > 0 {
        format!("…{}", chars[st + 1..i].iter().collect::<String>())
    } else {
        chars[..i].iter().collect()
    };
    let m: String = chars[i..i + ql.len()].iter().collect();
    let mut post: String = chars[i + ql.len()..].iter().collect();
    let room = w.saturating_sub(len(&pre) + len(&m));
    if len(&post) > room {
        post = super::fit(&post, room);
    }
    vec![seg(pre, base), segb(m, Tok::Acc), seg(post, base)]
}

fn plan(pv: &PlanView, p: &mut Painter) {
    let w = p.w();
    p.segs(
        1,
        0,
        &[
            segb("Plan", Tok::Fg),
            seg(format!(" · from {}", pv.session), Tok::Mute),
        ],
    );
    p.rt(
        w - 1,
        0,
        &format!("{} of {} ticked", pv.picked, pv.total),
        Tok::Dim,
        false,
    );
    for (i, (title, on)) in pv.rows.iter().enumerate() {
        let y = 1 + i as i32;
        let sel = i == pv.sel;
        if sel {
            p.bg(0, y, w, Tok::Sel);
            p.t(1, y, "›", Tok::Acc, true);
        }
        let (mark, tok) = if *on {
            ("[x]", Tok::Acc)
        } else {
            ("[ ]", Tok::Dim)
        };
        p.t(3, y, mark, tok, *on);
        p.t(
            7,
            y,
            &super::fit(title, (w - 8).max(4) as usize),
            if *on { Tok::Fg } else { Tok::Mute },
            sel,
        );
    }
    if pv.more > 0 {
        p.t(
            7,
            1 + pv.rows.len() as i32,
            &format!("+ {} more", pv.more),
            Tok::Dim,
            false,
        );
    }
}

fn queue_rows(qv: &QueueView) -> usize {
    usize::from(qv.input.is_some())
        + qv.rows.len().max(1)
        + usize::from(qv.more > 0)
        + usize::from(qv.confirm)
}

fn queue(qv: &QueueView, p: &mut Painter) {
    let w = p.w();
    p.segs(
        1,
        0,
        &[
            segb("Queue", Tok::Fg),
            seg(format!(" · {}", qv.project), Tok::Mute),
        ],
    );
    p.rt(
        w - 1,
        0,
        &format!("runs {} at a time, each in its own worktree", qv.limit),
        Tok::Dim,
        false,
    );
    let mut y = 1;
    if let Some((text, attempts)) = &qv.input {
        let tag = match attempts {
            1 => "1 attempt".to_string(),
            n => format!("best of {n}"),
        };
        let room = (w - 3 - 9 - len(&tag) as i32 - 3).max(1) as usize;
        let e = p.segs(
            3,
            y,
            &[
                segb("new task ", Tok::Acc),
                seg(super::fit_tail(text, room), Tok::Fg),
            ],
        );
        p.caret(e, y);
        p.rt(
            w - 1,
            y,
            &tag,
            if *attempts > 1 { Tok::Acc } else { Tok::Dim },
            *attempts > 1,
        );
        y += 1;
    }
    if qv.rows.is_empty() {
        p.t(
            3,
            y,
            &super::fit(
                "No tasks yet. a adds one: pebl starts it in a fresh worktree as soon as a slot is free.",
                (w - 4).max(1) as usize,
            ),
            Tok::Mute,
            false,
        );
        return;
    }
    let title_w = if w >= 100 { 40 } else { 26 };
    for (i, r) in qv.rows.iter().enumerate() {
        let yy = y + i as i32;
        let sel = i == qv.sel;
        if sel {
            p.bg(0, yy, w, Tok::Sel);
            p.t(1, yy, "›", Tok::Acc, true);
        }
        let (g, tok, bold) = match r.state {
            TaskState::Pending => ("○", Tok::Mute, false),
            TaskState::Running => ("●", Tok::Ok, false),
            TaskState::Review => ("◆", Tok::Acc, true),
            TaskState::Done => ("✓", Tok::Dim, false),
            TaskState::Failed => ("✕", Tok::Err, false),
        };
        p.t(3, yy, g, tok, bold);
        let best = if r.attempts > 1 {
            format!(" ×{}", r.attempts)
        } else {
            String::new()
        };
        let e = p.t(
            5,
            yy,
            &super::fit(&r.title, (title_w - 1 - len(&best) as i32).max(4) as usize),
            if r.state == TaskState::Done {
                Tok::Mute
            } else {
                Tok::Fg
            },
            sel,
        );
        p.t(e, yy, &best, Tok::Dim, false);
        let dx = 5 + title_w;
        let room = (w - dx - len(&r.age) as i32 - 3).max(4) as usize;
        let dtok = match r.state {
            TaskState::Review => Tok::Acc,
            TaskState::Failed => Tok::Err,
            _ => Tok::Mute,
        };
        p.t(dx, yy, &super::fit(&r.detail, room), dtok, false);
        p.rt(w - 1, yy, &r.age, Tok::Dim, false);
    }
    let mut y = y + qv.rows.len() as i32;
    if qv.more > 0 {
        p.t(5, y, &format!("+ {} more", qv.more), Tok::Dim, false);
        y += 1;
    }
    if qv.confirm {
        p.t(
            3,
            y,
            "x again discards its sessions and their worktrees",
            Tok::Err,
            true,
        );
    }
}

fn compare(cv: &CompareView, p: &mut Painter) {
    let w = p.w();
    let room = (w - 30).max(4) as usize;
    p.segs(
        1,
        0,
        &[
            segb("Compare", Tok::Fg),
            seg(format!(" · {}", super::fit(&cv.title, room)), Tok::Mute),
        ],
    );
    let cols: [(&str, i32); 6] = [
        ("checks", 0),
        ("files", 8),
        ("added", 15),
        ("removed", 23),
        ("tokens", 33),
        ("time", 42),
    ];
    let x0 = (w - 48).max(28);
    p.t(3, 1, "attempt", Tok::Dim, false);
    for (label, dx) in cols {
        p.t(x0 + dx, 1, label, Tok::Dim, false);
    }
    for (i, r) in cv.rows.iter().enumerate() {
        let y = 2 + i as i32;
        let sel = i == cv.sel;
        if sel {
            p.bg(0, y, w, Tok::Sel);
            p.t(1, y, "›", Tok::Acc, true);
        }
        let (g, gt, gb) = super::glyph(r.status);
        p.t(3, y, g, gt, gb);
        p.t(
            5,
            y,
            &super::fit_tail(&r.name, (x0 - 7).max(4) as usize),
            Tok::Fg,
            sel,
        );
        let (c, ct) = match r.check {
            Some(CheckBadge::Passed) => ("✓", Tok::Ok),
            Some(CheckBadge::Failed) => ("✕", Tok::Err),
            Some(CheckBadge::Running) => ("…", Tok::Dim),
            None => ("–", Tok::Dim),
        };
        p.t(x0 + 2, y, c, ct, false);
        p.t(x0 + 8, y, &r.files.to_string(), Tok::Fg, false);
        p.t(x0 + 15, y, &format!("+{}", r.adds), Tok::Ok, false);
        p.t(x0 + 23, y, &format!("−{}", r.dels), Tok::Err, false);
        p.t(x0 + 33, y, &r.tokens, Tok::Mute, false);
        p.t(x0 + 42, y, &r.time, Tok::Mute, false);
    }
    if cv.confirm {
        let name = cv.rows.get(cv.sel).map(|r| r.name.as_str()).unwrap_or("");
        p.t(
            3,
            2 + cv.rows.len() as i32,
            &format!("w again keeps {name} and discards the other attempts"),
            Tok::Acc,
            true,
        );
    }
}

fn ask_shown(av: &AskView, short: bool) -> usize {
    av.rows.len().min(if short { 1 } else { 3 })
}

fn ask(av: &AskView, p: &mut Painter, short: bool) {
    let w = p.w();
    super::mascot::jel_head(p, 0, 1, 0);
    p.segs(9, 0, &[segb("Ask jel", Tok::Fg)]);
    if !short {
        p.t(
            9,
            1,
            "one line answers from your own Claude",
            Tok::Dim,
            false,
        );
        p.rt(
            w - 1,
            0,
            "answers can include a key to act on",
            Tok::Dim,
            false,
        );
    }
    let shown = ask_shown(av, short);
    let rows = &av.rows[av.rows.len() - shown..];
    for (i, r) in rows.iter().enumerate() {
        let y = 2 + 2 * i as i32;
        let last = i + 1 == rows.len();
        let room = (w - 7).max(1) as usize;
        if last {
            p.segs(
                3,
                y,
                &[
                    segb("? ", Tok::Acc),
                    seg(super::fit(&r.question, room), Tok::Fg),
                ],
            );
        } else {
            p.segs(
                3,
                y,
                &[
                    seg("? ", Tok::Dim),
                    seg(super::fit(&r.question, room), Tok::Mute),
                ],
            );
        }
        let mut line = if last {
            vec![seg("› ", Tok::Acc)]
        } else {
            Vec::new()
        };
        match (&r.answer, last) {
            (None, _) => line.push(seg("thinking…", Tok::Dim)),
            (Some(a), true) => {
                let tail: Vec<Seg> = match &r.act {
                    Some(act) => vec![
                        seg("  ·  ", Tok::Dim),
                        segb("enter", Tok::Acc),
                        seg(format!(" {act}"), Tok::Mute),
                    ],
                    None => Vec::new(),
                };
                let room = room.saturating_sub(seg_len(&tail)).max(8);
                line.push(seg(super::fit(a, room), Tok::Fg));
                line.extend(tail);
            }
            (Some(a), false) => line.push(seg(super::fit(a, room), Tok::Mute)),
        }
        p.segs(5, y + 1, &line);
    }
    let y = 2 + 2 * shown as i32;
    let x = p.segs(3, y, &[seg("> ", Tok::Fg)]);
    let e = p.t(
        x,
        y,
        &fit_left(&av.text, (w - x - 2).max(1) as usize),
        Tok::Fg,
        false,
    );
    p.caret(e, y);
    if av.text.is_empty() {
        let hint = if av.rows.is_empty() {
            "  how do I…? what is waiting? which chat…?"
        } else {
            "  ask another, or esc"
        };
        p.t(e + 1, y, hint, Tok::Dim, false);
    }
}

fn inbox_rows(iv: &InboxView) -> usize {
    iv.rows.len().max(1) + usize::from(iv.more > 0)
}

fn inbox(iv: &InboxView, p: &mut Painter) {
    let w = p.w();
    p.segs(1, 0, &[segb("Needs you", Tok::Fg)]);
    let summary = match (iv.total, iv.waiting) {
        (0, _) => String::new(),
        (t, 0) => format!("{t} to look at"),
        (t, wt) if t == wt => format!("{wt} waiting"),
        (t, wt) => format!("{wt} waiting · {t} in all"),
    };
    p.rt(w - 1, 0, &summary, Tok::Dim, false);
    if iv.rows.is_empty() {
        p.t(3, 1, "All clear. Nothing needs you.", Tok::Mute, false);
        return;
    }
    let (proj_w, sess_w) = if w >= 100 { (16, 26) } else { (12, 18) };
    for (i, r) in iv.rows.iter().enumerate() {
        let y = 1 + i as i32;
        let sel = i == iv.sel;
        if sel {
            p.bg(0, y, w, Tok::Sel);
            p.t(1, y, "›", Tok::Acc, true);
        }
        let (g, tok, bold) = match r.kind {
            NoticeKind::Waiting => ("◆", Tok::Acc, true),
            NoticeKind::Error => ("✕", Tok::Err, false),
            _ => ("✓", Tok::Ok, false),
        };
        p.t(3, y, g, tok, bold);
        p.t(
            5,
            y,
            &super::fit(&r.project, proj_w - 1),
            if sel { Tok::Fg } else { Tok::Mute },
            false,
        );
        let sx = 5 + proj_w as i32;
        p.t(sx, y, &super::fit(&r.session, sess_w - 1), Tok::Fg, sel);
        let dx = sx + sess_w as i32;
        let room = (w - dx - len(&r.age) as i32 - 3).max(4) as usize;
        let dtok = match r.kind {
            NoticeKind::Waiting => Tok::Acc,
            NoticeKind::Error => Tok::Err,
            _ => Tok::Mute,
        };
        p.t(dx, y, &super::fit(&r.detail, room), dtok, false);
        p.rt(w - 1, y, &r.age, Tok::Dim, false);
    }
    if iv.more > 0 {
        p.t(
            5,
            1 + iv.rows.len() as i32,
            &format!("+ {} more", iv.more),
            Tok::Dim,
            false,
        );
    }
}

fn prompts(pv: &PromptsView, p: &mut Painter, wide: bool) {
    let w = p.w();
    let target = vec![seg("→ ", Tok::Dim), seg(pv.target.clone(), Tok::Mute)];
    let tw = seg_len(&target) as i32;
    let count = format!("{} saved", pv.total);
    let mut y = 0;
    let (label, field) = match &pv.step {
        PromptStep::Name { text, from } => (
            segb(
                match from {
                    NameFrom::New => "new prompt name ",
                    NameFrom::Last => "save last prompt as ",
                    NameFrom::Typed => "save what you typed as ",
                },
                Tok::Acc,
            ),
            text.as_str(),
        ),
        PromptStep::Var { name, text, n, of } => (
            segb(format!("{name} ({n} of {of}) "), Tok::Acc),
            text.as_str(),
        ),
        _ => (seg("/ ", Tok::Acc), pv.query.as_str()),
    };
    if wide {
        p.segs(1, y, &[segb("Prompts and recipes", Tok::Fg)]);
        p.segs(w - 1 - tw, y, &target);
        y += 1;
    }
    let x = match (&pv.step, wide) {
        (_, true) => 3,
        (PromptStep::Name { .. } | PromptStep::Var { .. }, false) => 1,
        _ => p.segs(1, y, &[segb("prompts ", Tok::Fg)]),
    };
    let right = if wide { len(&count) as i32 } else { tw };
    let room = (w - 1 - right - 3 - x - len(&label.0) as i32).max(1) as usize;
    let e = p.segs(x, y, &[label, seg(super::fit_tail(field, room), Tok::Fg)]);
    if !matches!(pv.step, PromptStep::ConfirmDelete) {
        p.caret(e, y);
    }
    if wide {
        p.rt(w - 1, y, &count, Tok::Dim, false);
    } else {
        p.segs(w - 1 - tw, y, &target);
    }
    y += if wide { 2 } else { 1 };
    if pv.rows.is_empty() {
        let typed = !pv.query.trim().is_empty();
        let (first, second) = match (typed, pv.total) {
            (true, _) => (
                "Nothing matches. enter saves what you typed as a new prompt.",
                "For a longer prompt, ctrl+a writes it in your editor.",
            ),
            (false, 0) => (
                "No saved prompts yet. Type one here and press enter,",
                "or ctrl+a to write it in your editor.",
            ),
            (false, _) => ("", ""),
        };
        let room = (w - 4).max(1) as usize;
        p.t(3, y, &super::fit(first, room), Tok::Mute, false);
        p.t(3, y + 1, &super::fit(second, room), Tok::Dim, false);
        return;
    }
    let name_w: i32 = if wide { 24 } else { 18 };
    for (i, r) in pv.rows.iter().enumerate() {
        let yy = y + i as i32;
        let sel = i == pv.sel;
        if sel {
            p.bg(0, yy, w, Tok::Sel);
            p.t(1, yy, "›", Tok::Acc, true);
        }
        p.t(
            3,
            yy,
            &super::fit(&r.name, (name_w - 2) as usize),
            Tok::Fg,
            sel,
        );
        let tag = match (r.steps, r.clipboard) {
            (0, true) => "+ clipboard".to_string(),
            (0, false) => String::new(),
            (n, _) => format!("recipe · {n} steps"),
        };
        let tag = tag.as_str();
        let room = (w - 3 - name_w - len(tag) as i32 - 3).max(4) as usize;
        p.t(
            3 + name_w,
            yy,
            &super::fit(&r.preview, room),
            if sel { Tok::Mute } else { Tok::Dim },
            false,
        );
        if !tag.is_empty() {
            p.rt(w - 1, yy, tag, if sel { Tok::Acc } else { Tok::Dim }, false);
        }
    }
    let foot = y + pv.rows.len() as i32 + 1;
    if foot > p.h() - 3 {
        return;
    }
    match (&pv.step, &pv.clip) {
        (PromptStep::ConfirmDelete, _) => {
            let name = pv.rows.get(pv.sel).map(|r| r.name.as_str()).unwrap_or("");
            p.segs(
                3,
                foot,
                &[
                    seg("Delete ", Tok::Fg),
                    segb(name.to_string(), Tok::Fg),
                    seg("?  y deletes it, esc keeps it", Tok::Mute),
                ],
            );
        }
        (_, Clip::Empty) => {
            p.t(
                3,
                foot,
                "The clipboard is empty: copy the ticket or text first.",
                Tok::Acc,
                false,
            );
        }
        (_, Clip::Text { first, lines }) => {
            let more = match lines {
                1 => String::new(),
                n => format!(" · {n} lines"),
            };
            let room = (w - 3 - 11 - len(&more) as i32 - 1).max(4) as usize;
            p.segs(
                3,
                foot,
                &[
                    seg("clipboard  ", Tok::Dim),
                    seg(super::fit(first, room), Tok::Mute),
                    seg(more, Tok::Dim),
                ],
            );
        }
        (_, Clip::Unused) => {}
    }
}

fn search(sv: &SearchView, p: &mut Painter, wide: bool) {
    let w = p.w();
    let can_scope = !sv.project.is_empty();
    let scope = vec![
        (
            "this project".to_string(),
            if sv.all { Tok::Mute } else { Tok::Acc },
            !sv.all,
        ),
        seg("  ·  ", Tok::Dim),
        (
            if wide { "all projects" } else { "all" }.to_string(),
            if sv.all { Tok::Acc } else { Tok::Mute },
            sv.all,
        ),
    ];
    let q = vec![seg("/ ", Tok::Acc), seg(sv.query.clone(), Tok::Fg)];
    let summary = if sv.indexing && sv.searched == 0 {
        "indexing conversations…".to_string()
    } else if sv.query.trim().is_empty() {
        format!("{} conversations", sv.searched)
    } else {
        let m = if sv.matches == 1 { "match" } else { "matches" };
        let c = if sv.convs == 1 {
            "conversation"
        } else {
            "conversations"
        };
        format!("{} {m} in {} {c}", sv.matches, sv.convs)
    };
    let mut y = 0;
    if wide {
        p.segs(1, y, &[segb("Search conversations", Tok::Fg)]);
        if can_scope {
            p.segs(w - 1 - seg_len(&scope) as i32, y, &scope);
        }
        y += 1;
        let e = p.segs(3, y, &q);
        p.caret(e, y);
        p.rt(w - 1, y, &summary, Tok::Dim, false);
        y += 2;
    } else {
        let e = p.segs(1, y, &[segb("search ", Tok::Fg)]);
        let e = p.segs(e, y, &q);
        p.caret(e, y);
        if can_scope {
            p.segs(w - 1 - seg_len(&scope) as i32, y, &scope);
        }
        y += 1;
    }
    if sv.rows.is_empty() {
        if sv.query.trim().is_empty() {
            let where_ = if sv.all || sv.project.is_empty() {
                "every project".to_string()
            } else {
                sv.project.clone()
            };
            p.t(
                3,
                y,
                &format!("Type to search past conversations in {where_}."),
                Tok::Mute,
                false,
            );
            return;
        }
        let in_ = if sv.all || sv.project.is_empty() {
            String::new()
        } else {
            format!(" in {}", sv.project)
        };
        let gap = if wide { 0 } else { 1 };
        p.t(
            3,
            y + gap,
            &format!("No conversations{in_} mention “{}”.", sv.query.trim()),
            Tok::Fg,
            false,
        );
        p.t(
            3,
            y + gap + 1,
            &format!(
                "Searched {} conversations, {} of them started outside pebl.",
                sv.searched, sv.outside
            ),
            Tok::Dim,
            false,
        );
        if !sv.all && can_scope {
            p.segs(
                3,
                y + gap + 3,
                &[
                    seg("tab", Tok::Fg),
                    seg(
                        if sv.projects > 1 {
                            format!("  search all {} projects", sv.projects)
                        } else {
                            "  search every folder".to_string()
                        },
                        Tok::Mute,
                    ),
                ],
            );
        }
        return;
    }
    let (pc, tc, sc) = if wide {
        ((3, 12), (16, 30), 48)
    } else {
        ((3, 10), (14, 20), 35)
    };
    let snip_w = if wide {
        (w - 48 - 20).max(10)
    } else {
        (w - 35 - 12).max(8)
    } as usize;
    for (i, r) in sv.rows.iter().enumerate() {
        let yy = y + i as i32;
        let sel = i == sv.sel;
        if sel {
            p.bg(0, yy, w, Tok::Sel);
            p.t(1, yy, "›", Tok::Acc, true);
        }
        p.t(
            pc.0,
            yy,
            &super::fit(&r.project, pc.1),
            if sel { Tok::Fg } else { Tok::Mute },
            false,
        );
        p.t(tc.0, yy, &super::fit(&r.title, tc.1), Tok::Fg, sel);
        p.segs(sc, yy, &snippet(&r.snippet, sv.query.trim(), snip_w, sel));
        if wide && !r.src.is_empty() {
            let tok = if r.src == "live" { Tok::Ok } else { Tok::Dim };
            p.t(w - 18, yy, &r.src, tok, false);
        }
        p.rt(
            w - 1,
            yy,
            &r.when,
            if sel { Tok::Fg } else { Tok::Dim },
            false,
        );
    }
    let foot = y + sv.rows.len() as i32;
    let more = if sv.more > 0 {
        format!("↓ {} more", sv.more)
    } else {
        String::new()
    };
    let line = if wide {
        more
    } else if more.is_empty() {
        summary
    } else {
        format!("{more} · {summary}")
    };
    p.t(3, foot, &line, Tok::Dim, false);
}

fn peek(pk: &Peek, p: &mut Painter) {
    let w = p.w();
    let mut x = p.segs(0, 0, &[segb(" Peek  ", Tok::Fg)]);
    if let Some(st) = pk.status {
        let (g, tok, b) = super::glyph(st);
        x = p.t(x, 0, g, tok, b);
        x = p.t(x, 0, " ", Tok::Fg, false);
    }
    x = p.t(x, 0, &pk.project, Tok::Mute, false);
    x = p.t(x, 0, " / ", Tok::Dim, false);
    p.t(x, 0, &pk.session, Tok::Fg, true);
    let room = (w - 4).max(1) as usize;
    for (i, line) in pk.lines.iter().enumerate() {
        p.t(3, 1 + i as i32, &super::fit(line, room), Tok::Fg, false);
    }
    let y = pk.lines.len() as i32 + 2;
    let e = p.segs(
        0,
        y,
        &[
            seg("   reply  ", Tok::Mute),
            seg(fit_left(&pk.text, (w - 12).max(1) as usize), Tok::Fg),
        ],
    );
    p.caret(e, y);
    if pk.text.is_empty() {
        p.t(
            e + 2,
            y,
            "type to answer, or press a number",
            Tok::Dim,
            false,
        );
    }
}

fn status_row(v: &View, p: &mut Painter, y: i32) {
    let w = p.w();
    let (left, right) = status_layout(v, w.max(0) as usize);
    let x = p.segs(0, y, &left);
    if let Mode::Filter { .. } | Mode::Note { .. } = v.mode {
        p.caret(x, y);
    }
    p.segs(w - seg_len(&right) as i32 - 1, y, &right);
}

fn status_layout(v: &View, w: usize) -> (Vec<Seg>, Vec<Seg>) {
    let (mut left, mut right) = status(v);
    let over = (seg_len(&left) + seg_len(&right) + 3).saturating_sub(w);
    if over > 0 {
        if let Some(s) = right.iter_mut().find(|s| s.0 == v.path) {
            s.0 = fit_left(&s.0, len(&s.0).saturating_sub(over));
        }
    }
    let mut cut = left.len();
    for key in ["?", "alt+a"] {
        if cut >= 4 && left[cut - 2].0 == key {
            cut -= 3;
        }
    }
    let tail = left.split_off(cut);
    let room = w.saturating_sub(seg_len(&right) + seg_len(&tail) + 3);
    while seg_len(&left) > room && left.len() > 1 {
        while let Some(s) = left.pop() {
            if s.0 == " · " || left.len() <= 1 {
                break;
            }
        }
    }
    left.extend(tail);
    (left, right)
}

const SHELL_BUTTONS: [(&str, Tok, &str); 2] = [
    ("+ split", Tok::Acc, "shell-new"),
    ("× close", Tok::Mute, "shell-close"),
];

const CLICKS: [(&str, &str); 4] = [
    ("+ split", "shell-new"),
    ("× close", "shell-close"),
    ("alt+a", "ask"),
    (" ask jel", "ask"),
];

pub fn button_at(v: &View, w: u16, x: u16) -> Option<&'static str> {
    let (left, right) = status_layout(v, w as usize);
    let right_x = (w as usize).saturating_sub(seg_len(&right) + 1);
    let mut at = Vec::new();
    for (segs, mut start) in [(left, 0), (right, right_x)] {
        for s in segs {
            at.push((start, s.0.clone()));
            start += len(&s.0);
        }
    }
    let (_, label) = at
        .iter()
        .rev()
        .find(|(start, label)| (*start..start + len(label)).contains(&(x as usize)))?;
    CLICKS
        .iter()
        .find(|(l, _)| l == label)
        .map(|(_, action)| *action)
}

pub fn status(v: &View) -> (Vec<Seg>, Vec<Seg>) {
    let short = v.layout.short_keys();
    let k = |long: &'static str, sh: &'static str| if short { sh } else { long };

    if let Some((c, s)) = v.shell.as_ref().and_then(|s| s.resize) {
        let mut left = vec![
            seg(" ", Tok::Fg),
            segb("RESIZE", Tok::Acc),
            seg("  ", Tok::Fg),
        ];
        left.extend(
            keys(&[
                ("↑/↓", "1 row"),
                ("shift+↑/↓", "5 rows"),
                ("=", "half"),
                ("enter", "done"),
            ])
            .into_iter()
            .skip(1),
        );
        let right = vec![
            seg(format!("claude {c}"), Tok::Fg),
            seg(" ━ ", Tok::Dim),
            segb(format!("shell {s}"), Tok::Acc),
            seg("   min 6 · drag to the bottom to hide", Tok::Dim),
        ];
        return (left, right);
    }
    if v.focus == crate::view::Focus::Shell && matches!(v.mode, Mode::Normal) {
        let next = v.runnable.map(|(i, n)| format!("next line ({i} of {n})"));
        let mut list: Vec<(&str, &str)> = vec![("enter", "run")];
        if let Some(n) = &next {
            list.push(("alt+r", n.as_str()));
        }
        let many = v.shell.as_ref().is_some_and(|s| s.count > 1);
        if many {
            list.push(("alt+←/→", "switch"));
        }
        list.push(("ctrl+t", "back to Claude"));
        let left = keys(&list);
        let mut right = match &v.shell {
            Some(s) if many => vec![
                segb(format!("shell {} of {}", s.at, s.count), Tok::Fg),
                seg(format!(" · {}", s.shell), Tok::Mute),
            ],
            Some(s) => vec![
                segb("shell", Tok::Fg),
                seg(" · ", Tok::Dim),
                seg(v.path.clone(), Tok::Mute),
                seg(format!(" · {}", s.shell), Tok::Mute),
            ],
            None => Vec::new(),
        };
        for (label, tok, _) in SHELL_BUTTONS {
            right.push(seg("   ", Tok::Fg));
            right.push(segb(label, tok));
        }
        return (left, right);
    }
    if let Some(d) = v.resizing {
        let mut left = vec![
            seg(" ", Tok::Fg),
            segb("RESIZE", Tok::Acc),
            seg("  ", Tok::Fg),
        ];
        left.extend(
            keys(&[
                ("←/→", "1 col"),
                ("shift+←/→", "5 cols"),
                ("=", "equalize"),
                ("enter", "done"),
            ])
            .into_iter()
            .skip(1),
        );
        let mut right = Vec::new();
        for (i, c) in v.columns.iter().enumerate() {
            if i > 0 {
                right.push(seg(" │ ", Tok::Dim));
            }
            let lit = i == d || i == d + 1;
            if i == v.col_focus {
                right.push(segb(c.width.to_string(), Tok::Acc));
            } else {
                right.push(seg(
                    c.width.to_string(),
                    if lit { Tok::Fg } else { Tok::Mute },
                ));
            }
        }
        right.push(seg(format!("   min {}", crate::app::MIN_COL), Tok::Dim));
        return (left, right);
    }
    let split = !v.columns.is_empty();
    let left = match &v.mode {
        Mode::NewSession {
            editing_prompt,
            agent,
            ..
        } => {
            let field = if *editing_prompt {
                "back to name"
            } else {
                "first prompt"
            };
            let mut k = vec![("enter", "start"), ("tab", field)];
            match agent {
                Some(crate::model::Agent::Claude) => k.push(("shift+tab", "Codex")),
                Some(crate::model::Agent::Codex) => k.push(("shift+tab", "Claude")),
                None => {}
            }
            k.push(("esc", "cancel"));
            keys(&k)
        }
        Mode::NewProject(_) => keys(&[
            ("enter", "create"),
            ("tab", "complete"),
            ("↑/↓", "choose"),
            ("esc", "cancel"),
        ]),
        Mode::Rename { .. } => keys(&[("enter", "save"), ("esc", "cancel")]),
        Mode::Peek(pk) if pk.text.is_empty() => keys(&[
            ("1-9", "choose"),
            ("↑/↓", "move"),
            ("enter", "confirm"),
            ("tab", "next waiting"),
            ("shift+tab", "open"),
            ("esc", "close"),
        ]),
        Mode::Peek(_) => keys(&[("enter", "send"), ("esc", "close")]),
        Mode::Mark { .. } => keys(&[
            ("space", "mark"),
            ("j/k", "move"),
            ("a", "mark project"),
            ("enter", "write prompt"),
            ("p", "saved prompt"),
            ("esc", "cancel"),
        ]),
        Mode::Broadcast(b) => {
            let send = format!("send to {}", b.targets.len() + b.more);
            keys(&[
                ("enter", send.as_str()),
                ("esc", "back to marking"),
                ("ctrl+u", "clear"),
            ])
        }
        Mode::Plan(pv) => {
            let n = format!("queue {}", pv.picked);
            keys(&[
                ("space", "tick"),
                ("a", "all"),
                ("enter", n.as_str()),
                ("esc", "cancel"),
            ])
        }
        Mode::Queue(qv) if qv.input.is_some() => {
            keys(&[("enter", "add"), ("tab", "attempts"), ("esc", "cancel")])
        }
        Mode::Queue(_) if short => keys(&[("a", "add"), ("enter", "open"), ("esc", "close")]),
        Mode::Queue(_) => keys(&[
            ("a", "add"),
            ("enter", "open"),
            ("d", "diff"),
            ("D", "done"),
            ("r", "retry"),
            ("x", "remove"),
            ("esc", "close"),
        ]),
        Mode::Compare(_) => keys(&[
            ("enter", "open"),
            ("d", "diff"),
            ("w", "pick winner"),
            ("esc", "back"),
        ]),
        Mode::Ask(av) => {
            let act = av.text.is_empty() && av.rows.last().is_some_and(|r| r.act.is_some());
            let mut list = vec![("enter", if act { "do it" } else { "ask" })];
            if !av.rows.is_empty() {
                list.push(("↑", if short { "prev" } else { "previous" }));
            }
            list.push(("esc", "close"));
            keys(&list)
        }
        Mode::Inbox(iv) if iv.rows.is_empty() => keys(&[("esc", "close")]),
        Mode::Inbox(_) if short => keys(&[("enter", "open"), ("p", "peek"), ("esc", "close")]),
        Mode::Inbox(_) => keys(&[
            ("enter", "open"),
            ("p", "peek and answer"),
            ("x", "dismiss"),
            ("j/k", "move"),
            ("esc", "close"),
        ]),
        Mode::Prompts(pv) => match &pv.step {
            PromptStep::Name { .. } => keys(&[("enter", "save"), ("esc", "back")]),
            PromptStep::Var { .. } => keys(&[("enter", "next"), ("esc", "back")]),
            PromptStep::ConfirmDelete => keys(&[("y", "delete"), ("esc", "keep")]),
            PromptStep::List if pv.rows.is_empty() => keys(&[
                ("enter", "save as prompt"),
                (if short { "^a" } else { "ctrl+a" }, "write in editor"),
                ("esc", "close"),
            ]),
            PromptStep::List if short => keys(&[
                ("enter", "send"),
                ("tab", "type"),
                ("^a", "add"),
                ("esc", "close"),
            ]),
            PromptStep::List => keys(&[
                ("enter", "send"),
                ("tab", "type first"),
                ("ctrl+a", "add"),
                ("ctrl+e", "edit"),
                ("ctrl+s", "save last"),
                ("ctrl+d", "delete"),
                ("esc", "close"),
            ]),
        },
        Mode::Search(sv) if !sv.query.trim().is_empty() && sv.rows.is_empty() => {
            keys(&[("tab", "all projects"), ("esc", "close")])
        }
        Mode::Search(_) => keys(&[
            ("enter", "resume"),
            ("↑/↓", "choose"),
            ("tab", "scope"),
            ("esc", "close"),
        ]),
        Mode::Finish(f) if !f.conflicts.is_empty() => keys(&[
            ("c", "resolve"),
            ("m", "merge"),
            ("p", "pull request"),
            ("d", "discard"),
            ("esc", "cancel"),
        ]),
        Mode::Finish(_) => keys(&[
            ("a", "commit"),
            ("m", "merge"),
            ("p", "pull request"),
            ("d", "discard"),
            ("esc", "cancel"),
        ]),
        Mode::ConfirmKill { name, running } => {
            let (verb, tail) = match running {
                None => ("Kill ", "?".to_string()),
                Some(0) => ("Remove ", " from pebl? Files stay on disk.".to_string()),
                Some(1) => ("Remove ", " and stop its running session?".to_string()),
                Some(n) => ("Remove ", format!(" and stop its {n} running sessions?")),
            };
            let yes = if running.is_some() { "remove" } else { "kill" };
            let mut l = vec![
                seg(format!(" {verb}"), Tok::Fg),
                segb(name.clone(), Tok::Fg),
                seg(format!("{tail}   "), Tok::Fg),
            ];
            l.extend(keys(&[("y", yes), ("n", "keep")]).into_iter().skip(1));
            l
        }
        Mode::ConfirmClear { name, count } => {
            let what = if *count == 1 {
                "the exited session".to_string()
            } else {
                format!("all {count} exited sessions")
            };
            let mut l = vec![
                seg(format!(" Remove {what} in "), Tok::Fg),
                segb(name.clone(), Tok::Fg),
                seg("? ctrl+f can still resume them.   ", Tok::Fg),
            ];
            l.extend(keys(&[("y", "remove"), ("n", "keep")]).into_iter().skip(1));
            l
        }
        Mode::Filter { text } => vec![seg(" / ", Tok::Acc), seg(text.clone(), Tok::Fg)],
        Mode::Note { project, text } => vec![
            segb(format!(" note for {project}: "), Tok::Acc),
            seg(super::fit_tail(text, if short { 24 } else { 60 }), Tok::Fg),
        ],
        Mode::Normal if v.flash.is_some() => vec![seg(
            format!(" {}", v.flash.clone().unwrap_or_default()),
            Tok::Acc,
        )],
        Mode::Normal
            if shell_line(v) && v.shell.as_ref().is_some_and(|s| s.done.is_some()) && !short =>
        {
            keys(&[
                ("alt+c", "send output to Claude"),
                ("ctrl+t", "open shell"),
                ("ctrl+j/k", "switch"),
                ("ctrl+q", "quit"),
            ])
        }
        Mode::Normal
            if v.runnable.is_some() && v.focus == crate::view::Focus::Main && !split && !short =>
        {
            keys(&[
                ("alt+r", "run in shell"),
                ("ctrl+t", "shell"),
                ("ctrl+j/k", "switch"),
                ("ctrl+b", "sidebar"),
                ("ctrl+q", "quit"),
            ])
        }
        Mode::Normal if split && v.focus != crate::view::Focus::Sidebar && !short => keys(&[
            ("alt+1-4", "focus column"),
            ("ctrl+\\", "split"),
            ("ctrl+w", "close column"),
            ("alt+←/→", "resize"),
            ("ctrl+j/k", "switch"),
            ("ctrl+b", "sidebar"),
            ("ctrl+q", "quit"),
        ]),
        Mode::Normal if v.projects.is_empty() && v.filter.is_empty() => keys(&[
            ("enter", "add this directory"),
            (k("ctrl+o", "^o"), "new project"),
            ("i", "import"),
            (k("ctrl+q", "^q"), "quit"),
        ]),
        Mode::Normal if matches!(v.layout, Layout::Hidden { .. }) => keys(&[
            (k("ctrl+b", "^b"), "show sidebar"),
            (k("ctrl+j/k", "^j/k"), "switch"),
            (k("ctrl+g", "^g"), "go to waiting"),
            (k("ctrl+q", "^q"), "quit"),
        ]),
        Mode::Normal if !v.hints.is_empty() => {
            let list: Vec<(String, String)> = v
                .hints
                .iter()
                .enumerate()
                .filter(|(i, (k, _))| !short || *i < 3 || k == "?" || k == "alt+a")
                .map(|(_, (k, l))| {
                    let k = if short {
                        k.replace("ctrl+", "^")
                    } else {
                        k.clone()
                    };
                    let l = if short {
                        l.split([':', '(']).next().unwrap_or(l).trim().to_string()
                    } else {
                        l.clone()
                    };
                    (k, l)
                })
                .collect();
            let refs: Vec<(&str, &str)> =
                list.iter().map(|(k, l)| (k.as_str(), l.as_str())).collect();
            keys(&refs)
        }
        Mode::Normal if v.focus == crate::view::Focus::Sidebar && !short => keys(&[
            ("enter", "open"),
            ("p", "peek"),
            ("c", "column"),
            ("d", "review"),
            ("f", "finish"),
            ("r", "rename"),
            ("x", "kill"),
            ("w", "worktree"),
            ("e", "editor"),
            ("/", "filter"),
            ("?", "help"),
        ]),
        Mode::Normal if short => keys(&[
            ("^n", "new"),
            ("^j/k", "switch"),
            ("^b", "sidebar"),
            ("^q", "quit"),
        ]),
        Mode::Normal => keys(&[
            ("ctrl+n", "new session"),
            ("ctrl+t", "shell"),
            ("ctrl+j/k", "switch"),
            ("ctrl+b", "sidebar"),
            ("ctrl+q", "quit"),
        ]),
    };

    let mut right: Vec<Seg> = Vec::new();
    if let Mode::Filter { .. } = v.mode {
        right.extend(
            keys(&[("enter", "keep"), ("esc", "clear")])
                .into_iter()
                .skip(1),
        );
        return (left, right);
    }
    if let Mode::Note { .. } = v.mode {
        let list = if short {
            vec![("enter", "add"), ("esc", "cancel")]
        } else {
            vec![("enter", "add"), ("ctrl+e", "all notes"), ("esc", "cancel")]
        };
        right.extend(keys(&list).into_iter().skip(1));
        return (left, right);
    }
    if let Some(m) = v.marking {
        right.push(segb(format!("{m} marked"), Tok::Acc));
        right.push(seg("   ", Tok::Fg));
    }
    if let (Some(u), Mode::Normal) = (&v.update, &v.mode) {
        if short {
            right.push(segb(format!("↑ {u}"), Tok::Acc));
        } else {
            right.push(segb(format!("pebl {u} is out"), Tok::Acc));
            right.push(seg(" · pebl update", Tok::Mute));
        }
        right.push(seg("   ", Tok::Fg));
    }
    let waiting = v.counts.waiting;
    if short {
        if waiting > 0 {
            right.push(segb(format!("◆ {waiting}"), Tok::Acc));
            right.push(seg("  ", Tok::Fg));
        }
        right.push(seg(format!("{} active", v.counts.active()), Tok::Mute));
        return (left, right);
    }
    let hidden = matches!(v.layout, Layout::Hidden { .. });
    if waiting > 0 && !hidden && matches!(v.mode, Mode::Normal) {
        right.push(segb(format!("◆ {waiting} waiting"), Tok::Acc));
        right.push(seg(" ctrl+g", Tok::Fg));
        if waiting > 1 {
            right.push(seg(" · ", Tok::Dim));
            right.push(seg("ctrl+y", Tok::Fg));
            right.push(seg(" list", Tok::Mute));
        }
        right.push(seg("   ", Tok::Fg));
    }
    if hidden && !v.limits.is_empty() {
        for (i, l) in v.limits.iter().enumerate() {
            if i > 0 {
                right.push(seg(" · ", Tok::Dim));
            }
            right.push(seg(format!("{} ", l.label), Tok::Dim));
            right.push((format!("{}%", l.pct), super::ctx_tok(l.pct), l.pct > 95));
        }
        right.push(seg("   ", Tok::Fg));
    }
    right.push(seg(v.path.clone(), Tok::Mute));
    right.push(seg(" · ", Tok::Dim));
    if split {
        right.push(seg(format!("{} columns", v.columns.len()), Tok::Mute));
        right.push(seg(" · ", Tok::Dim));
    }
    right.push(seg(format!("{} active", v.counts.active()), Tok::Mute));
    (left, right)
}

fn fit_left(s: &str, n: usize) -> String {
    let l = len(s);
    if l <= n {
        return s.to_string();
    }
    if n == 0 {
        return String::new();
    }
    let tail: String = s.chars().skip(l - (n - 1)).collect();
    format!("…{tail}")
}

const MAX_CANDIDATES: usize = 4;

fn prompt_rows(np: &NewProject, width: usize) -> Vec<Vec<Seg>> {
    let mut rows = vec![vec![segb(" New project", Tok::Fg)], vec![]];
    let room = width.saturating_sub(12).max(10);
    rows.push(vec![
        seg("   path   ", Tok::Mute),
        seg(fit_left(&np.path, room), Tok::Fg),
    ]);
    let shown: Vec<_> = np.candidates.iter().take(MAX_CANDIDATES).collect();
    let info_w = shown.iter().map(|c| len(&c.info)).max().unwrap_or(0);
    let path_room = width.saturating_sub(14 + info_w).max(10);
    let pw = (shown
        .iter()
        .map(|c| len(&c.path))
        .max()
        .unwrap_or(0)
        .max(25)
        + 2)
    .min(path_room);
    let shown: Vec<_> = shown
        .into_iter()
        .map(|c| crate::view::Candidate {
            path: fit_left(&c.path, pw - 2),
            info: c.info.clone(),
        })
        .collect();
    if shown.is_empty() {
        rows.push(vec![seg(
            "            no matching folders · enter adds the path as typed",
            Tok::Dim,
        )]);
    }
    for (i, c) in shown.iter().enumerate() {
        let padded = format!("{:<pw$}", c.path);
        if i == np.sel {
            rows.push(vec![
                seg("          ", Tok::Fg),
                seg("❯ ", Tok::Acc),
                seg(padded, Tok::Acc),
                seg(c.info.clone(), Tok::Dim),
            ]);
        } else {
            rows.push(vec![
                seg(format!("            {padded}"), Tok::Mute),
                seg(c.info.clone(), Tok::Dim),
            ]);
        }
    }
    rows.push(vec![]);
    rows.push(vec![
        seg("   name   ", Tok::Mute),
        seg(np.name.clone(), Tok::Fg),
        seg("   from folder", Tok::Dim),
    ]);
    let then = if np.then_session {
        "start a session"
    } else {
        "just add it"
    };
    let hint = if np.then_session {
        "   space to skip"
    } else {
        "   space to start one"
    };
    rows.push(vec![
        seg("   then   ", Tok::Mute),
        seg(then, Tok::Fg),
        seg(hint, Tok::Dim),
    ]);
    rows
}
