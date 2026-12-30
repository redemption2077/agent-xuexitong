use super::*;
use crate::storage::{self, MIB};
const FILE: &str = "review-set-v1.json";
const MAX_BYTES: u64 = 24 * MIB;
const MAX_CARDS: usize = 5000;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Book {
    version: u32,
    profile: String,
    owner: String,
    pub cards: Vec<Card>,
}
fn invalid() -> Problem {
    err(
        "REVIEW_DATA",
        "本机错题本无法核对，请保留原文件并检查数据目录。",
    )
}
fn missing() -> Problem {
    err("NO_REVIEW_CARD", "当前账号的错题本没有此题。")
}
impl Book {
    pub fn load(c: &Client<'_>) -> Result<Self> {
        let path = c.app.paths.root().join(FILE);
        require(!path.is_symlink(), "UNSAFE_FILE", "错题本文件不能是链接。")?;
        if !path.try_exists()? {
            return Ok(Self {
                version: 1,
                owner: c.owner.clone(),
                profile: c.app.account_id().into(),
                cards: vec![],
            });
        }
        let bytes = storage::read_private(&path, MAX_BYTES)?;
        let book: Self = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
        require(
            book.owner == c.owner && book.profile == c.app.account_id(),
            "ACCOUNT_CHANGED",
            "错题本所属账号不匹配。",
        )?;
        if book.version != 1 || book.cards.len() > MAX_CARDS {
            return Err(invalid());
        }
        let mut known = BTreeSet::new();
        for card in &book.cards {
            if card.id.len() != 32
                || card.revision.len() != 32
                || !known.insert(&card.id)
                || card.correct > card.checked
                || card.checked > card.attempts
                || card.level >= INTERVALS.len()
                || card.recent.len() > 10
                || card.material.validate().is_err()
                || annotation(&card.category, &card.note).is_err()
            {
                return Err(invalid());
            }
        }
        Ok(book)
    }
    pub fn get(&self, id: &str) -> Result<&Card> {
        self.cards.iter().find(|c| c.id == id).ok_or_else(missing)
    }
    pub fn edit(&mut self, id: &str, revision: &str) -> Result<&mut Card> {
        let card = self
            .cards
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(missing)?;
        require(
            card.revision == revision,
            "STALE",
            "该题已更新，请重新读取。",
        )?;
        Ok(card)
    }
    /// The existing profile writer lock covers read, revision check, atomic replace and readback.
    pub fn save(&self, c: &Client<'_>) -> Result<()> {
        c.verify_generation()?;
        if self.cards.is_empty() {
            return c.app.paths.remove(FILE);
        }
        let bytes = serde_json::to_vec(self).map_err(|_| invalid())?;
        require(
            self.cards.len() <= MAX_CARDS && bytes.len() <= MAX_BYTES as usize,
            "REVIEW_FULL",
            "本机错题本已满，请核对并清理不再需要的题目。",
        )?;
        c.app.paths.write(FILE, &bytes)?;
        let fresh = storage::read_private(&c.app.paths.root().join(FILE), MAX_BYTES)?;
        require(
            bytes == fresh,
            "REVIEW_DATA",
            "无法核实本机错题本的保存结果，请重新读取。",
        )
    }
}
