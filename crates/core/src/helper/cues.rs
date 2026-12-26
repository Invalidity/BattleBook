//! Your class's skill at the moment it matters.

use super::look::*;
use super::strip::order_of;
use super::{Cue, CueView, Mood};

/// Seconds a move is known ahead before its cue says to get ready.
const HEADS_UP: f64 = 5.0;
/// HP above one of Gramiel's marks from which an untagged player shows.
const TAG_FROM: u64 = 800_000;
/// What Drakath's hits do from 8M HP down.
const DRAKATH_HIT: u64 = 3_500;
/// LoO's skill 5 can't land on a boss that still has this.
const STABILITY: &str = "Stability";

impl Look<'_> {
    /// The cue to show now, the most pressing one.
    pub(super) fn cue(&self) -> Option<CueView> {
        let class = self.my_class();
        let mut found: Vec<CueView> = self
            .h
            .boss
            .cues
            .iter()
            .filter_map(|c| {
                let key = *c
                    .keys
                    .iter()
                    .find(|(name, _)| class.is_some_and(|c| c.eq_ignore_ascii_case(name)))?
                    .1;
                self.one(c, key)
            })
            .collect();
        found.extend(self.not_tagged());
        found.extend(self.too_little_hp());
        found.into_iter().max_by_key(|c| match c.mood {
            Mood::Calm => 0,
            Mood::Soon | Mood::Wait => 1,
            Mood::Danger => 2,
            Mood::Now => 3,
        })
    }

    fn one(&self, cue: &Cue, key: u8) -> Option<CueView> {
        let now = self.i.now;
        if let Some(phase) = cue.phase {
            // It stays up a moment into the next phase, for a late press.
            let late = self.i.phase == phase + 1 && now - self.h.phase_at < 2.0;
            if self.i.phase != phase && !late {
                return None;
            }
        }
        let say = |mood: Mood, text: String, detail: String| Some(CueView { mood, text, detail });
        let press = if cue.avoid {
            format!("Don't press {key}")
        } else {
            format!("Skill {key} now")
        };
        // A skill that needs another one first says so ahead of time.
        let locked = cue.needs_key.filter(|need| {
            let used = self.h.pressed.get(&key);
            let reset = self.h.pressed.get(need);
            used.is_some_and(|u| reset.is_none_or(|r| r < u))
        });

        if let Some(line) = &cue.after_line {
            let said = self
                .h
                .lines
                .iter()
                .rev()
                .find(|(text, _)| text.to_lowercase().contains(&line.text.to_lowercase()))
                .map(|(_, at)| now - at)
                .filter(|age| *age < line.seconds);
            if let Some(age) = said {
                let left = line.seconds - age;
                if let Some(need) = locked {
                    return say(
                        Mood::Danger,
                        format!("Skill {need} first"),
                        cue.what.clone(),
                    );
                }
                // Up until the end already, so there's nothing to do.
                let up = line.aura.as_ref().and_then(|a| self.boss_aura(a));
                if let (Some(up), Some(name)) = (up, &line.aura) {
                    if up >= left {
                        return say(
                            Mood::Calm,
                            format!("{name} is on him"),
                            format!("{} s", secs(up.min(99.0))),
                        );
                    }
                    if up > 1.0 {
                        return say(
                            Mood::Soon,
                            format!("Skill {key} again"),
                            format!("{name} ends in {} s", secs(up)),
                        );
                    }
                } else if self.h.pressed.get(&key).is_some_and(|p| now - p < age) {
                    return None;
                }
                let detail = match &cue.why {
                    Some(why) => format!("{} s · {why}", secs(left)),
                    None => cue.what.clone(),
                };
                return say(Mood::Now, press, detail);
            }
            let order = order_of(self.h, self.i, "boss")?;
            let next = order.next(line.id.as_ref()?)?;
            let ahead = next.at - now;
            if !(0.0..HEADS_UP).contains(&ahead) {
                return None;
            }
            let when = format!("{}{} s", order.about(line.id.as_ref()?), secs(ahead));
            return match locked {
                Some(need) => say(Mood::Soon, format!("Skill {need} first"), when),
                None => say(Mood::Soon, format!("Skill {key} next"), when),
            };
        }

        if let Some(at) = &cue.at_hp {
            let (hp, _) = self.i.hp?;
            if hp == 0 || hp > at.warn_from {
                return None;
            }
            let warned = *self.h.crossed.get(&at.warn_from)?;
            let used = self.h.pressed.get(&key).filter(|p| **p >= warned);
            if used.is_some() && !cue.avoid {
                return None;
            }
            let crossed = self.h.crossed.get(&at.hp);
            if let (Some(until), Some(since)) = (at.until, crossed)
                && now - since > until
            {
                return None;
            }
            let mark = at.after_mark.unwrap_or(at.hp);
            let due = crossed.is_some()
                || self
                    .h
                    .until_hp(now, mark)
                    .is_some_and(|left| left <= at.lead);
            if due {
                let mood = if cue.avoid { Mood::Danger } else { Mood::Now };
                return say(mood, press, cue.what.clone());
            }
            let left = format!("{} HP to go", to_go(hp - at.hp));
            let stuck = (key == 5).then(|| self.boss_aura(STABILITY)).flatten();
            return match stuck {
                _ if cue.avoid => say(Mood::Soon, press, left),
                Some(s) if s.is_finite() => say(
                    Mood::Soon,
                    format!("Skill {key} next"),
                    format!("can't land for {} s", secs(s)),
                ),
                _ => say(Mood::Soon, format!("Hold skill {key}"), left),
            };
        }

        let before = cue.before_move.as_ref()?;
        let order = self.h.followers.iter().find_map(|f| {
            let order = Order::of(f, self.i)?;
            f.place(&before.id).map(|_| order)
        })?;
        let next = order.next(&before.id)?;
        let left = next.lands - now;
        if left < 0.0 || left > before.from + HEADS_UP {
            return None;
        }
        let when = format!("{}{} s", order.about(&before.id), secs(left));
        match self.boss_aura(&before.aura) {
            Some(up) if up >= left => say(Mood::Calm, cue.what.clone(), when),
            _ if left <= before.from => say(Mood::Now, press, when),
            _ => say(Mood::Soon, format!("Hold skill {key}"), when),
        }
    }

    /// Gramiel: who would die at the next mark for not having a tag.
    fn not_tagged(&self) -> Option<CueView> {
        if self.h.boss.id != "ultragramiel" || self.on_crystals() {
            return None;
        }
        let (hp, _) = self.i.hp?;
        let mark = self.gramiel_mark()?;
        if hp - mark > TAG_FROM || self.boss_aura("Invulnerable").is_some() {
            return None;
        }
        let missing = self.untagged();
        if missing.is_empty() {
            return None;
        }
        let me = missing.iter().any(|k| self.is_me(k));
        let names: Vec<String> = missing.iter().map(|k| self.name(k)).collect();
        Some(CueView {
            mood: Mood::Danger,
            text: if me {
                "You're not tagged".into()
            } else {
                "Stop hitting him".into()
            },
            detail: if me {
                "taunt before the hold".into()
            } else {
                format!("not tagged: {}", names.join(", "))
            },
        })
    }

    /// Drakath: from 8M his hits do 3,500, so the taunter needs more HP
    /// than that.
    fn too_little_hp(&self) -> Option<CueView> {
        if self.h.boss.id != "championdrakath" || !self.i_taunt() {
            return None;
        }
        let (hp, _) = self.i.hp?;
        let mine = self.i.my_max_hp.filter(|m| *m <= DRAKATH_HIT)?;
        (3_900_000..=10_000_000).contains(&hp).then(|| CueView {
            mood: Mood::Danger,
            text: "Don't take his next hit".into(),
            detail: format!("it does 3,500, you have {mine}"),
        })
    }
}
