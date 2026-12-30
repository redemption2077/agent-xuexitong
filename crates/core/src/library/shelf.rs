//! Account-local reading records only. No writes to a library, a course or an OPAC.
use super::*;
use crate::{
    auth::Client,
    catalog::{BookUpdate, LibraryLoan},
    schedule::beijing,
};
use time::{Date, Month};

const FILE: &str = "library.json";

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BookChange {
    Progress,
    Bookmark,
    Unbookmark,
    Remove,
}
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LoanChange {
    Add,
    Adjust,
    Returned,
    Remove,
}

#[derive(Deserialize, Serialize, Default, PartialEq)]
#[serde(deny_unknown_fields)]
struct Shelf {
    owner: String,
    books: Vec<Book>,
    history: Vec<Reading>,
    loans: Vec<Loan>,
}
#[derive(Deserialize, Serialize, PartialEq)]
struct Book {
    book_id: String,
    title: String,
    author: String,
    publisher: String,
    published: String,
    pages: Option<u32>,
    page: Option<u32>,
    bookmarks: Vec<Bookmark>,
    revision: String,
}
#[derive(Deserialize, Serialize, PartialEq)]
struct Bookmark {
    page: u32,
    note: String,
}
#[derive(Deserialize, Serialize, PartialEq)]
struct Reading {
    book_id: String,
    page: u32,
    recorded_at: i64,
}
#[derive(Deserialize, Serialize, PartialEq)]
struct Loan {
    loan_id: String,
    title: String,
    library: String,
    due_date: String,
    returned_at: Option<i64>,
    revision: String,
}

fn due(value: &str) -> Result<Date> {
    let invalid = || err("BAD_DATE", "请用 YYYY-MM-DD 填写有效的应还日期。");
    let parts = value.split('-').collect::<Vec<_>>();
    let [year, month, day] = parts.as_slice() else {
        return Err(invalid());
    };
    let month =
        Month::try_from(month.parse::<u8>().map_err(|_| invalid())?).map_err(|_| invalid())?;
    let date = Date::from_calendar_date(
        year.parse::<i32>().map_err(|_| invalid())?,
        month,
        day.parse::<u8>().map_err(|_| invalid())?,
    )
    .map_err(|_| invalid())?;
    require(
        date.year() > 0 && date.to_string() == value,
        "BAD_DATE",
        "应还日期须为 YYYY-MM-DD。",
    )?;
    Ok(date)
}
fn local_text(s: &str, max: usize) -> Result<()> {
    require(
        s.trim() == s
            && clean(s, max) == s
            && !s.chars().any(char::is_control)
            && !s.contains(['<', '>']),
        "INVALID_TEXT",
        "请填写合适长度的单行文字，不含标签或敏感凭据。",
    )
}
fn current(expected: &str, actual: &str) -> Result<()> {
    require(
        !expected.is_empty() && expected == actual,
        "STALE",
        "本机记录已改变，请重新查看书架。",
    )
}
impl Client<'_> {
    fn shelf(&self) -> Result<Shelf> {
        let shelf = self.app.paths.get::<Shelf>(FILE)?.unwrap_or_else(|| Shelf {
            owner: self.owner.clone(),
            ..Default::default()
        });
        require(
            shelf.owner == self.owner,
            "ACCOUNT_CHANGED",
            "本机书架与当前账号不符。",
        )?;
        Ok(shelf)
    }
    fn store_shelf(&self, shelf: &Shelf) -> Result<()> {
        self.verify_generation()?;
        if shelf.books.is_empty() && shelf.loans.is_empty() && shelf.history.is_empty() {
            self.app.paths.remove(FILE)?;
        } else {
            self.app.paths.put(FILE, shelf)?;
        }
        require(
            self.shelf()? == *shelf,
            "LOCAL_WRITE",
            "无法回查本机书架，请刷新后核对。",
        )
    }
    pub(crate) fn bookshelf(&self, query: &str) -> Result {
        let shelf = self.shelf()?;
        let needle = query.trim().to_lowercase();
        let matches = |s: &str| s.to_lowercase().contains(&needle);
        let books = shelf
            .books
            .iter()
            .filter(|b| {
                matches(&b.title)
                    || matches(&b.author)
                    || b.bookmarks.iter().any(|mark| matches(&mark.note))
            })
            .collect::<Vec<_>>();
        let ids = books.iter().map(|b| &b.book_id).collect::<HashSet<_>>();
        let history = shelf
            .history
            .iter()
            .filter(|r| ids.contains(&r.book_id))
            .collect::<Vec<_>>();
        let today = beijing().date();
        let mut loans = vec![];
        for loan in shelf
            .loans
            .iter()
            .filter(|loan| matches(&loan.title) || matches(&loan.library))
        {
            let mut row = json!(loan);
            let remaining = (due(&loan.due_date)? - today).whole_days();
            row["days_left"] = json!(loan.returned_at.is_none().then_some(remaining));
            loans.push(row);
        }
        loans.sort_by_key(|v| v["days_left"].as_i64().unwrap_or(i64::MAX));
        Ok(
            json!({"local_only":true,"account_id":self.app.account_id(),"items":books,
            "history":history,"loans":loans,"today":today.to_string()}),
        )
    }
    pub(crate) fn save_book(&self, id: &str, revision: &str) -> Result {
        let mut shelf = self.shelf()?;
        require(shelf.books.len() < 200, "LIMIT", "书架最多保存 200 本书。")?;
        require(
            !shelf.books.iter().any(|b| b.book_id == id),
            "DUPLICATE",
            "这本书已在本机书架中。",
        )?;
        let info = self.app.current_book(id, revision)?;
        let book = Book {
            book_id: id.into(),
            title: string(&info["title"]),
            author: string(&info["author"]),
            publisher: string(&info["publisher"]),
            published: string(&info["published"]),
            pages: info["pages"].as_u64().and_then(|n| u32::try_from(n).ok()),
            page: None,
            bookmarks: vec![],
            revision: random_id()?,
        };
        shelf.books.insert(0, book);
        self.store_shelf(&shelf)?;
        Ok(json!({"local_only":true,"saved":true,"book":shelf.books[0]}))
    }
    pub(crate) fn book_update(&self, q: BookUpdate) -> Result {
        let mut shelf = self.shelf()?;
        let index = shelf
            .books
            .iter()
            .position(|b| b.book_id == q.book_id)
            .ok_or_else(|| err("NOT_FOUND", "书架中找不到这本书。"))?;
        let book = &mut shelf.books[index];
        current(&book.revision, &q.revision)?;
        if matches!(q.action, BookChange::Remove) {
            require(
                q.page == 0 && q.note.is_empty(),
                "INVALID_INPUT",
                "移除书目时不应填写页码或书签。",
            )?;
            shelf.books.remove(index);
            shelf.history.retain(|r| r.book_id != q.book_id);
            self.store_shelf(&shelf)?;
            return Ok(json!({"local_only":true,"removed":true,"book_id":q.book_id}));
        }
        require(
            q.page > 0 && q.page <= book.pages.unwrap_or(100_000),
            "BAD_PAGE",
            "请填写书目范围内的页码。",
        )?;
        require(
            q.note.is_empty() || matches!(q.action, BookChange::Bookmark),
            "INVALID_INPUT",
            "只有添加或修改书签时可以填写备注。",
        )?;
        match q.action {
            BookChange::Progress => {
                book.page = Some(q.page);
                shelf.history.insert(
                    0,
                    Reading {
                        book_id: q.book_id,
                        page: q.page,
                        recorded_at: now(),
                    },
                );
                shelf.history.truncate(100);
            }
            BookChange::Bookmark => {
                local_text(&q.note, 300)?;
                if let Some(mark) = book.bookmarks.iter_mut().find(|b| b.page == q.page) {
                    mark.note = q.note;
                } else {
                    require(
                        book.bookmarks.len() < 100,
                        "LIMIT",
                        "每本书最多保存 100 个书签。",
                    )?;
                    book.bookmarks.push(Bookmark {
                        page: q.page,
                        note: q.note,
                    });
                    book.bookmarks.sort_by_key(|b| b.page);
                }
            }
            BookChange::Unbookmark => {
                let pos = book
                    .bookmarks
                    .iter()
                    .position(|b| b.page == q.page)
                    .ok_or_else(|| err("NOT_FOUND", "本页没有书签。"))?;
                book.bookmarks.remove(pos);
            }
            BookChange::Remove => return Err(bad()),
        }
        book.revision = random_id()?;
        self.store_shelf(&shelf)?;
        Ok(json!({"local_only":true,"saved":true,"book":shelf.books[index]}))
    }
    pub(crate) fn library_loan(&self, q: LibraryLoan) -> Result {
        let mut shelf = self.shelf()?;
        let idx = if matches!(q.action, LoanChange::Add) {
            require(
                q.loan_id.is_empty() && q.revision.is_empty() && !q.title.is_empty(),
                "INVALID_INPUT",
                "登记本机借阅时需填写书名和应还日期。",
            )?;
            local_text(&q.title, 220)?;
            local_text(&q.library, 80)?;
            due(&q.due_date)?;
            require(
                shelf.loans.len() < 300,
                "LIMIT",
                "本机最多保存 300 条借阅记录。",
            )?;
            require(
                !shelf.loans.iter().any(|v| {
                    v.title == q.title
                        && v.library == q.library
                        && v.due_date == q.due_date
                        && v.returned_at.is_none()
                }),
                "DUPLICATE",
                "相同书名、馆名和日期的借阅已经登记。",
            )?;
            shelf.loans.push(Loan {
                loan_id: random_id()?,
                title: q.title,
                library: q.library,
                due_date: q.due_date,
                returned_at: None,
                revision: random_id()?,
            });
            shelf.loans.len() - 1
        } else {
            require(
                q.title.is_empty()
                    && q.library.is_empty()
                    && (q.due_date.is_empty() || matches!(q.action, LoanChange::Adjust)),
                "INVALID_INPUT",
                "请只填写借阅编号、修订号和本次修改所需的字段。",
            )?;
            let i = shelf
                .loans
                .iter()
                .position(|v| v.loan_id == q.loan_id)
                .ok_or_else(|| err("NOT_FOUND", "没有该条本机借阅记录。"))?;
            let loan = &mut shelf.loans[i];
            current(&loan.revision, &q.revision)?;
            if matches!(q.action, LoanChange::Remove) {
                shelf.loans.remove(i);
                self.store_shelf(&shelf)?;
                return Ok(json!({"local_only":true,"removed":true,"loan_id":q.loan_id}));
            }
            require(
                loan.returned_at.is_none(),
                "ALREADY_RETURNED",
                "本机已标记归还。",
            )?;
            if matches!(q.action, LoanChange::Adjust) {
                due(&q.due_date)?;
                loan.due_date = q.due_date;
            } else {
                loan.returned_at = Some(now());
            }
            loan.revision = random_id()?;
            i
        };
        self.store_shelf(&shelf)?;
        Ok(
            json!({"local_only":true,"loan":shelf.loans[idx],"message":"已更新本机还书清单。没有向学校图书馆借书、还书或续借。"}),
        )
    }
}
