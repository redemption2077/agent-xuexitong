//! Private, local-only spaced review. No platform calls from any review operation.
mod material;
mod store;
#[cfg(test)]
mod tests;

use crate::{
    auth::Client,
    catalog::{self, Answer},
    common::*,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) use material::Material;
use material::Source;
use store::Book;

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Filter {
    #[default]
    All,
    New,
    Due,
    Learning,
    Mastered,
    Trash,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Update {
    Annotate,
    Star,
    Unstar,
    Trash,
    Restore,
    Purge,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Rating {
    Again,
    Hard,
    Good,
    Easy,
}

fn empty_text(s: &str) -> bool {
    s.chars().all(|c| {
        c.is_whitespace() || matches!(c, '\u{200b}'..='\u{200d}' | '\u{feff}' | '\u{2060}')
    })
}
fn text(s: &str, limit: usize) -> Result<()> {
    require(
        s == clean(s, limit)
            && !s
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t')),
        "BAD_REVIEW",
        "内容过长，或含有敏感链接、控制字符。",
    )
}
fn valid_course(s: &str) -> Result<()> {
    require(
        s.is_empty() || s.split_once(':').is_some_and(|(a, b)| is_id(a) && is_id(b)),
        "BAD_COURSE",
        "关联课程需使用课程列表的完整编号。",
    )
}
fn annotation(category: &str, note: &str) -> Result<()> {
    text(category, 48)?;
    text(note, 6000)?;
    require(
        !category.contains(['\n', '\t']) && category.trim() == category,
        "BAD_REVIEW",
        "请填写单行分类名称。",
    )
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Attempt {
    at: i64,
    answer: Answer,
    correct: Option<bool>,
    rating: Option<Rating>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Card {
    id: String,
    revision: String,
    added: i64,
    updated: i64,
    category: String,
    note: String,
    starred: bool,
    trashed: bool,
    material: Material,
    attempts: u32,
    checked: u32,
    correct: u32,
    level: usize,
    due: i64,
    recent: Vec<Attempt>,
}
const INTERVALS: [i64; 7] = [
    600,
    86400,
    3 * 86400,
    7 * 86400,
    14 * 86400,
    30 * 86400,
    60 * 86400,
];
impl Card {
    fn matches(&self, course: &str, query: &str, category: &str, starred: bool) -> bool {
        let m = &self.material;
        (course.is_empty() || m.course == course)
            && (category.is_empty() || self.category == category)
            && (!starred || self.starred)
            && (query.is_empty()
                || [
                    &m.stem,
                    &m.title,
                    &self.category,
                    &self.note,
                    &m.course_name,
                ]
                .iter()
                .any(|s| s.to_lowercase().contains(query)))
    }
    fn pending(&self) -> bool {
        self.recent.last().is_some_and(|a| a.rating.is_none())
    }
    fn selected(&self, filter: Filter, time: i64) -> bool {
        if self.trashed {
            return filter == Filter::Trash;
        }
        match filter {
            Filter::Trash => false,
            Filter::All => true,
            Filter::New => self.attempts == 0,
            Filter::Due => self.due <= time,
            Filter::Learning => self.attempts > 0 && self.level < 3,
            Filter::Mastered => self.level >= 3,
        }
    }
    fn summary(&self, now: i64) -> Value {
        let m = &self.material;
        json!({"card_id":self.id,"revision":self.revision,"source":m.source,"course":m.course,
            "course_name":m.course_name,"title":m.title,"kind":m.kind,"starred":self.starred,
            "category":self.category,"trashed":self.trashed,"stem":m.stem.chars().take(160).collect::<String>(),
            "level":self.level,"mastered":self.level>=3,"due_at":self.due,"due":self.due<=now,
            "pending_rating":self.pending(),"attempts":self.attempts,"checked":self.checked,"correct":self.correct,
            "updated_at":self.updated,"added_at":self.added,"scope":"local"})
    }
    fn view(&self, reveal: bool) -> Value {
        let mut data = self.summary(now());
        data["prompt"] = self.material.prompt();
        if reveal {
            data["note"] = json!(self.note);
            data["reference"] = json!(self.material.reference);
            data["analysis"] = json!(self.material.analysis);
            data["previous"] = json!(self.material.previous);
            data["history"] = json!(self.recent.iter().rev().collect::<Vec<_>>());
        }
        data
    }
    fn schedule(&mut self, rating: Rating, time: i64) {
        self.level = match rating {
            Rating::Again => 0,
            Rating::Hard => 1,
            Rating::Good => self.level.saturating_add(1),
            Rating::Easy => self.level.saturating_add(2),
        }
        .min(INTERVALS.len() - 1);
        self.due = time + INTERVALS[self.level];
    }
    fn changed(&mut self) -> Result<()> {
        self.revision = random_id()?;
        self.updated = now();
        Ok(())
    }
}

impl Client<'_> {
    pub(crate) fn review_set(&self, q: catalog::ReviewSet) -> Result {
        valid_course(&q.course)?;
        annotation(&q.category, "")?;
        text(&q.query, 140)?;
        let query = q.query.trim().to_lowercase();
        let now = now();
        let book = Book::load(self)?;
        let mut categories = BTreeSet::new();
        let mut courses = BTreeMap::new();
        let mut cards = vec![];
        let (mut active, mut due, mut mastered, mut trash, mut star, mut new) = (0, 0, 0, 0, 0, 0);
        for c in &book.cards {
            if !c.material.course.is_empty() {
                courses.insert(&c.material.course, &c.material.course_name);
            }
            if !c.category.is_empty() {
                categories.insert(&c.category);
            }
            if !c.matches(&q.course, &query, &q.category, q.starred) {
                continue;
            }
            if c.trashed {
                trash += 1
            } else {
                active += 1;
                due += usize::from(c.due <= now);
                mastered += usize::from(c.level >= 3);
                star += usize::from(c.starred);
                new += usize::from(c.attempts == 0);
            }
            if c.selected(q.filter, now) {
                cards.push(c);
            }
        }
        cards.sort_by_key(|c| (c.due, !c.starred, std::cmp::Reverse(c.updated), &c.id));
        let rows = cards
            .iter()
            .skip(q.offset)
            .take(q.limit)
            .map(|c| c.summary(now))
            .collect::<Vec<_>>();
        let end = q.offset.saturating_add(q.limit);
        Ok(
            json!({"scope":"local","items":rows,"total":cards.len(),"due_in_selection":cards.iter().filter(|c|!c.trashed && c.due<=now).count(),"next_offset":(end<cards.len()).then_some(end),
            "counts":{"active":active,"due":due,"new":new,"mastered":mastered,"starred":star,"trash":trash},
            "categories":categories,"courses":courses.into_iter().map(|(key,name)|json!({"key":key,"name":name})).collect::<Vec<_>>()}),
        )
    }

    pub(crate) fn review_card(&self, q: catalog::ReviewCard) -> Result {
        let book = Book::load(self)?;
        Ok(book.get(&q.card_id)?.view(q.reveal))
    }
    pub(crate) fn review_practice(&self, q: catalog::ReviewPractice) -> Result {
        valid_course(&q.course)?;
        annotation(&q.category, "")?;
        text(&q.query, 140)?;
        let query = q.query.trim().to_lowercase();
        let time = now();
        let book = Book::load(self)?;
        let mut candidates = book
            .cards
            .iter()
            .filter(|c| {
                !c.trashed
                    && c.matches(&q.course, &query, &q.category, q.starred)
                    && c.selected(q.filter, time)
                    && (!q.due_only || c.due <= time)
            })
            .collect::<Vec<_>>();
        candidates.sort_by_key(|c| (c.due, !c.starred, c.level, &c.id));
        let questions = candidates
            .iter()
            .take(q.limit)
            .map(|c| c.view(false))
            .collect::<Vec<_>>();
        Ok(
            json!({"scope":"local","items":questions,"total":candidates.len(),"due_only":q.due_only,
            "message":"本机自练，不影响平台答卷、分数或进度。"}),
        )
    }
    pub(crate) fn review_add(&self, mut q: catalog::ReviewAdd) -> Result {
        q.material.verify_source(self)?;
        annotation(&q.category, &q.note)?;
        let origin = q.material.identity()?;
        let mut book = Book::load(self)?;
        for item in &mut book.cards {
            if item.material.identity()? != origin {
                continue;
            }
            require(!item.trashed, "IN_TRASH", "此题在回收站，可先恢复。")?;
            let mut updated = false;
            if q.material.source != Source::Personal
                && item.material.reference.is_none()
                && q.material.reference.is_some()
            {
                // A student may later receive a released solution. Preserve local annotations and history.
                item.material = q.material;
                item.changed()?;
                updated = true;
            }
            let value = item.summary(now());
            if updated {
                book.save(self)?;
            }
            return Ok(json!({"scope":"local","added":false,"updated":updated,"card":value}));
        }
        let time = now();
        let card = Card {
            id: random_id()?,
            revision: random_id()?,
            added: time,
            updated: time,
            category: q.category,
            note: q.note,
            starred: q.starred,
            trashed: false,
            material: q.material,
            attempts: 0,
            checked: 0,
            correct: 0,
            level: 0,
            due: time,
            recent: vec![],
        };
        let saved = card.summary(time);
        book.cards.push(card);
        book.save(self)?;
        Ok(json!({"scope":"local","added":true,"updated":false,"card":saved}))
    }
    pub(crate) fn review_update(&self, q: catalog::ReviewUpdate) -> Result {
        let mut book = Book::load(self)?;
        let card = book.edit(&q.card_id, &q.revision)?;
        require(
            (q.action == Update::Annotate) == (q.category.is_some() || q.note.is_some()),
            "BAD_REVIEW",
            "编辑备注和移动题目请分开进行。",
        )?;
        require(
            (q.action == Update::Purge) == q.permanent,
            "PERMANENT_REQUIRED",
            "只有明确确认永久删除才能清除回收站题目。",
        )?;
        match q.action {
            Update::Purge if card.trashed => {
                book.cards.retain(|c| c.id != q.card_id);
                book.save(self)?;
                return Ok(json!({"scope":"local","removed":true,"card_id":q.card_id}));
            }
            Update::Restore if card.trashed => card.trashed = false,
            Update::Trash if !card.trashed => card.trashed = true,
            Update::Star | Update::Unstar if !card.trashed => {
                card.starred = q.action == Update::Star
            }
            Update::Annotate if !card.trashed => {
                if let Some(category) = q.category {
                    card.category = category;
                }
                if let Some(note) = q.note {
                    card.note = note;
                }
                annotation(&card.category, &card.note)?;
            }
            _ => return Err(err("BAD_REVIEW_STATE", "请先核对题目是否在回收站。")),
        }
        card.changed()?;
        let out = card.summary(now());
        book.save(self)?;
        Ok(out)
    }
    pub(crate) fn review_attempt(&self, q: catalog::ReviewAttempt) -> Result {
        let mut book = Book::load(self)?;
        let card = book.edit(&q.card_id, &q.revision)?;
        require(!card.trashed, "IN_TRASH", "回收站中的题目不能练习。")?;
        let (answer, correct) = card.material.compare(&q.answer)?;
        let at = now();
        card.attempts = card.attempts.saturating_add(1);
        card.checked = card.checked.saturating_add(u32::from(correct.is_some()));
        card.correct = card
            .correct
            .saturating_add(u32::from(correct == Some(true)));
        let rating = if correct == Some(false) {
            card.schedule(Rating::Again, at);
            Some(Rating::Again)
        } else {
            card.due = at;
            None
        };
        if card.recent.len() == 10 {
            card.recent.remove(0);
        }
        card.recent.push(Attempt {
            at,
            answer,
            correct,
            rating,
        });
        card.changed()?;
        let mut result = card.view(true);
        result["correct_now"] = json!(correct);
        result["check"] = json!(match (correct, card.material.reference.is_some()) {
            (Some(_), _) => "exact",
            (None, true) => "compare",
            (None, false) => "self",
        });
        book.save(self)?;
        Ok(result)
    }
    pub(crate) fn review_rate(&self, q: catalog::ReviewRate) -> Result {
        let mut book = Book::load(self)?;
        let card = book.edit(&q.card_id, &q.revision)?;
        require(
            !card.trashed && card.pending(),
            "NOT_PENDING",
            "请先练习本题。上次结果已安排复习或尚未作答。",
        )?;
        card.recent.last_mut().ok_or_else(bad)?.rating = Some(q.rating);
        card.schedule(q.rating, now());
        card.changed()?;
        let result = card.summary(now());
        book.save(self)?;
        Ok(result)
    }
}
