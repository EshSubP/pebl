use super::{App, CurRef};
use crate::backend::{SessionBackend, UiBackend};
use crate::voice;

impl<B: SessionBackend + UiBackend> App<B> {
    pub(super) fn read_aloud(&mut self, sid: Option<String>) {
        if let Some((_, p)) = self.speaking.take() {
            p.stop();
            self.flash("stopped reading");
            return;
        }
        let sid = sid
            .or_else(|| self.active.clone())
            .or_else(|| match &self.cursor {
                Some(CurRef::Session(s)) => Some(s.clone()),
                _ => None,
            });
        let Some(sid) = sid else {
            self.flash("open a session first, then alt+v reads its last reply");
            return;
        };
        let name = self
            .st
            .session(&sid)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        if self.env.voice.api_key().is_none() {
            self.flash("reading aloud needs an ElevenLabs key: run pebl voice key");
            return;
        }
        let text = self
            .tokens
            .get(&sid)
            .map(|(_, _, t)| voice::speakable(&t.last_text, self.env.voice.max_chars))
            .unwrap_or_default();
        if text.is_empty() {
            self.flash(format!("{name} has no reply to read yet"));
            return;
        }
        let playback = (self.env.speak)(self.env.voice.clone(), text);
        self.speaking = Some((sid, playback));
        self.flash(format!("reading {name}'s last reply · alt+v stops"));
    }

    pub(super) fn reading_tick(&mut self) {
        let Some(r) = self.speaking.as_ref().and_then(|(_, p)| p.finished()) else {
            return;
        };
        self.speaking = None;
        if let Err(e) = r {
            self.flash(e);
        }
    }
}
