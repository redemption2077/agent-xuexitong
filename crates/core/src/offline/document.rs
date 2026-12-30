//! Plain text views of bounded, unencrypted EPUB and Office Open XML containers.
//! The archive never becomes a directory. No embedded URL is visited or interpreted as code.
use super::*;
use percent_encoding::percent_decode_str;
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::{BTreeMap, BTreeSet};
use zip::{CompressionMethod, ZipArchive};

pub(super) const MAX_PACKAGE: u64 = 48 * MIB;
const MAX_PART: u64 = 4 * MIB;
const MAX_EXTRACT: u64 = 16 * MIB;
const MAX_ENTRIES: usize = 4096;
const MAX_SECTIONS: usize = 600;
const MAX_PAGES: usize = 1800;

fn unsupported() -> Problem {
    err(
        "DOCUMENT_FORMAT",
        "无法安全重排此文档。可导出后使用原阅读器打开。",
    )
}
fn protected() -> Problem {
    err(
        "PROTECTED_DOCUMENT",
        "文档含加密、版权保护或受限资源，已停止预览。请使用获授权的阅读器。",
    )
}
fn limit() -> Problem {
    err(
        "DOCUMENT_LIMIT",
        "文档解包大小、结构或页数超出安全预览限制。请导出原件阅读。",
    )
}
fn check(flag: bool) -> Result<()> {
    if flag { Ok(()) } else { Err(unsupported()) }
}
fn bounded(flag: bool) -> Result<()> {
    if flag { Ok(()) } else { Err(limit()) }
}

// Reject multi-disk, ZIP64 and oversized central directories before allocating the ZIP index.
// Office and EPUB documents accepted here are small enough for ordinary single-volume ZIPs.
fn preflight(file: &mut File) -> Result<()> {
    let len = file.metadata()?.len();
    bounded((22..=MAX_PACKAGE).contains(&len))?;
    file.rewind()?;
    let mut header = [0u8; 4];
    file.read_exact(&mut header)?;
    if header == [0xd0, 0xcf, 0x11, 0xe0] {
        return Err(protected());
    }
    check(header == *b"PK\x03\x04")?;
    let tail_start = len.saturating_sub(65557);
    file.seek(SeekFrom::Start(tail_start))?;
    let mut tail = Vec::new();
    file.take(65557).read_to_end(&mut tail)?;
    let offset = tail
        .windows(4)
        .rposition(|s| s == b"PK\x05\x06")
        .ok_or_else(unsupported)?;
    let data = &tail[offset..];
    check(data.len() >= 22)?;
    let short = |p: usize| u16::from_le_bytes([data[p], data[p + 1]]) as usize;
    let long =
        |p: usize| u32::from_le_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]) as u64;
    check(short(4) == 0 && short(6) == 0 && short(8) == short(10) && 22 + short(20) == data.len())?;
    bounded((1..=MAX_ENTRIES).contains(&short(10)) && long(12) <= 2 * MIB)?;
    check(long(16) + long(12) == tail_start + offset as u64)?;
    file.rewind()?;
    Ok(())
}

struct Package {
    entries: ZipArchive<std::io::BufReader<File>>,
    budget: u64,
}
impl Package {
    fn open(mut file: File) -> Result<Self> {
        preflight(&mut file)?;
        let mut entries =
            ZipArchive::new(std::io::BufReader::new(file)).map_err(|_| unsupported())?;
        bounded(entries.len() <= MAX_ENTRIES)?;
        check(entries.offset() == 0 && !entries.has_duplicate_names())?;
        let mut total = 0;
        let mut names = BTreeSet::new();
        for i in 0..entries.len() {
            let item = entries.by_index_data(i).map_err(|_| unsupported())?;
            let name = std::str::from_utf8(item.name_raw()).map_err(|_| unsupported())?;
            if item.encrypted()
                || matches!(
                    name.to_ascii_lowercase().as_str(),
                    "meta-inf/encryption.xml"
                        | "meta-inf/rights.xml"
                        | "encryptedpackage"
                        | "encryptioninfo"
                )
            {
                return Err(protected());
            }
            check(
                !item.is_symlink()
                    && safe_name(name.trim_end_matches('/'))
                    && names.insert(name.to_lowercase()),
            )?;
            check(matches!(
                item.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            ))?;
            total = u64::checked_add(total, item.size()).ok_or_else(limit)?;
            bounded(total <= 256 * MIB)?;
        }
        check(
            !entries
                .has_overlapping_entries()
                .map_err(|_| unsupported())?,
        )?;
        Ok(Self {
            entries,
            budget: MAX_EXTRACT,
        })
    }
    fn part(&mut self, name: &str) -> Result<String> {
        check(safe_name(name))?;
        let input = self
            .entries
            .get_by_raw_name(name.as_bytes())
            .map_err(|_| unsupported())?;
        let len = input.size();
        bounded(
            len > 0
                && len <= MAX_PART
                && len <= self.budget
                && len
                    <= input
                        .compressed_size()
                        .saturating_mul(300)
                        .saturating_add(65536),
        )?;
        self.budget -= len;
        let mut text = String::new();
        input
            .take(len + 1)
            .read_to_string(&mut text)
            .map_err(|_| unsupported())?;
        check(text.len() as u64 == len)?;
        Ok(text)
    }
}
fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 768
        && !s.contains(['\\', ':', '?', '#'])
        && !s.chars().any(char::is_control)
        && !s.split('/').any(|v| matches!(v, "" | "." | ".."))
}

// Resolve only package-internal paths. Never give a package string to an OS file opener.
fn target(parent: &str, href: &str) -> Result<String> {
    let raw = href.split('#').next().ok_or_else(unsupported)?;
    let raw = percent_decode_str(raw)
        .decode_utf8()
        .map_err(|_| unsupported())?;
    check(!raw.starts_with("//") && !raw.is_empty() && raw.len() <= 768)?;
    let mut parts: Vec<&str> = if raw.starts_with('/') || parent.is_empty() {
        vec![]
    } else {
        parent.split('/').collect()
    };
    for s in raw.trim_start_matches('/').split('/') {
        match s {
            "." => {}
            ".." => {
                parts.pop().ok_or_else(unsupported)?;
            }
            v => parts.push(v),
        }
    }
    let path = parts.join("/");
    check(safe_name(&path))?;
    Ok(path)
}
fn xml(raw: &str) -> Result<Document<'_>> {
    let doc = Document::parse_with_options(
        raw,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 100_000,
            entity_resolver: None,
        },
    )
    .map_err(|_| unsupported())?;
    bounded(!doc.descendants().any(|n| n.ancestors().nth(80).is_some()))?;
    Ok(doc)
}
fn tag<'a, 'b>(n: Node<'a, 'b>) -> &'a str
where
    'b: 'a,
{
    n.tag_name().name()
}
fn plain(node: Node<'_, '_>) -> String {
    node.descendants()
        .filter_map(|n| n.is_text().then(|| n.text()).flatten())
        .collect()
}
fn xhtml(doc: &Document<'_>) -> Result<(String, String)> {
    let body = doc
        .descendants()
        .find(|n| tag(*n) == "body")
        .ok_or_else(unsupported)?;
    let mut output = String::new();
    let mut title = String::new();
    for n in body.descendants() {
        if n.ancestors().any(|x| {
            matches!(
                tag(x),
                "script"
                    | "style"
                    | "iframe"
                    | "object"
                    | "svg"
                    | "audio"
                    | "video"
                    | "form"
                    | "template"
                    | "noscript"
            ) || x.has_attribute("hidden")
                || x.attribute("aria-hidden") == Some("true")
        }) {
            continue;
        }
        if n.is_element() {
            if matches!(
                tag(n),
                "h1" | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
                    | "p"
                    | "li"
                    | "tr"
                    | "br"
                    | "div"
                    | "aside"
                    | "section"
                    | "blockquote"
                    | "pre"
                    | "hr"
            ) {
                output.push('\n');
            }
            if title.is_empty() && matches!(tag(n), "h1" | "h2" | "h3") {
                title = clean(plain(n).trim(), 80);
            }
        } else if n.is_text() {
            output.push_str(n.text().unwrap_or(""));
        }
    }
    let output = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    Ok((title, output))
}
#[derive(Default)]
struct Book {
    pages: Vec<(String, String)>,
    outline: Vec<Value>,
    text_size: usize,
    omitted: usize,
}
impl Book {
    fn append(&mut self, title: String, text: String) -> Result<()> {
        bounded(self.outline.len() < MAX_SECTIONS)?;
        if text.trim().is_empty() {
            self.omitted += 1;
            return Ok(());
        }
        self.text_size += text.len();
        bounded(self.text_size <= MAX_EXTRACT as usize)?;
        let title = clean(title.trim(), 80);
        self.outline
            .push(json!({"title":title,"page":self.pages.len()}));
        let mut rest = text.as_str();
        while !rest.is_empty() {
            let mut n = rest.len().min(PAGE_BYTES as usize);
            while !rest.is_char_boundary(n) {
                n -= 1;
            }
            if n < rest.len()
                && let Some(cut) = rest[..n].rfind('\n')
                && cut > n / 2
            {
                n = cut + 1;
            }
            bounded(self.pages.len() < MAX_PAGES)?;
            self.pages.push((title.clone(), rest[..n].to_string()));
            rest = &rest[n..];
        }
        Ok(())
    }
}

fn epub(package: &mut Package) -> Result<Book> {
    check(package.part("mimetype")?.trim() == "application/epub+zip")?;
    let container = package.part("META-INF/container.xml")?;
    let root = xml(&container)?;
    let opf = root
        .descendants()
        .find(|n| tag(*n) == "rootfile")
        .and_then(|n| n.attribute("full-path"))
        .ok_or_else(unsupported)?;
    check(safe_name(opf))?;
    let parent = opf.rsplit_once('/').map_or("", |v| v.0);
    let data = package.part(opf)?;
    let manifest = xml(&data)?;
    let pkg = manifest.root_element();
    check(tag(pkg) == "package")?;
    let items = pkg
        .children()
        .find(|n| tag(*n) == "manifest")
        .ok_or_else(unsupported)?;
    let spine = pkg
        .children()
        .find(|n| tag(*n) == "spine")
        .ok_or_else(unsupported)?;
    let mut by_id = BTreeMap::new();
    for item in items.children().filter(|n| tag(*n) == "item") {
        let id = item.attribute("id").ok_or_else(unsupported)?;
        check(by_id.insert(id, item).is_none())?;
    }
    let mut out = Book::default();
    for (i, n) in spine
        .children()
        .filter(|n| tag(*n) == "itemref")
        .enumerate()
    {
        bounded(i < MAX_SECTIONS)?;
        if n.attribute("linear") == Some("no") {
            out.omitted += 1;
            continue;
        }
        let item = by_id
            .get(n.attribute("idref").ok_or_else(unsupported)?)
            .ok_or_else(unsupported)?;
        if !matches!(
            item.attribute("media-type"),
            Some("application/xhtml+xml" | "text/html")
        ) {
            out.omitted += 1;
            continue;
        }
        let key = target(parent, item.attribute("href").ok_or_else(unsupported)?)?;
        let data = package.part(&key)?;
        let chapter = xml(&data)?;
        let (title, text) = xhtml(&chapter)?;
        let label = if title.is_empty() {
            format!("第 {} 节", i + 1)
        } else {
            title
        };
        out.append(label, text)?;
    }
    Ok(out)
}

fn office_text(root: Node<'_, '_>) -> String {
    let mut output = String::new();
    for n in root.descendants().filter(Node::is_element) {
        if n.ancestors().any(|a| {
            matches!(
                tag(a),
                "del" | "moveFrom" | "instrText" | "txbxContent" | "fldSimple"
            )
        }) {
            continue;
        }
        match tag(n) {
            "p" | "br" | "cr" => output.push('\n'),
            "tab" => output.push('\t'),
            "t" => output.push_str(n.text().unwrap_or("")),
            _ => {}
        }
    }
    output.trim().to_owned()
}
fn docx(package: &mut Package) -> Result<Book> {
    let data = package.part("word/document.xml")?;
    let document = xml(&data)?;
    let body = document
        .descendants()
        .find(|n| tag(*n) == "body")
        .ok_or_else(unsupported)?;
    let mut out = Book::default();
    out.append("文档正文".into(), office_text(body))?;
    Ok(out)
}

fn relations(data: &str, folder: &str, kind: &str) -> Result<BTreeMap<String, String>> {
    let doc = xml(data)?;
    let mut links = BTreeMap::new();
    for n in doc.descendants().filter(|n| tag(*n) == "Relationship") {
        if !n
            .attribute("Type")
            .is_some_and(|v| v.rsplit('/').next() == Some(kind))
        {
            continue;
        }
        check(n.attribute("TargetMode").is_none_or(|s| s == "Internal"))?;
        let path = target(folder, n.attribute("Target").ok_or_else(unsupported)?)?;
        check(path.starts_with(&format!("{folder}/")) && extension(&path) == "xml")?;
        let key = n.attribute("Id").ok_or_else(unsupported)?;
        check(links.insert(key.to_owned(), path).is_none())?;
    }
    Ok(links)
}
fn relation_id(n: Node<'_, '_>) -> Result<String> {
    n.attributes()
        .find(|a| {
            a.name() == "id"
                && a.namespace()
                    .is_some_and(|uri| uri.ends_with("/relationships"))
        })
        .map(|a| a.value().to_string())
        .ok_or_else(unsupported)
}
fn pptx(package: &mut Package) -> Result<Book> {
    let data = package.part("ppt/presentation.xml")?;
    let document = xml(&data)?;
    let ids = document
        .descendants()
        .find(|n| tag(*n) == "sldIdLst")
        .ok_or_else(unsupported)?;
    let links = relations(
        &package.part("ppt/_rels/presentation.xml.rels")?,
        "ppt",
        "slide",
    )?;
    let mut out = Book::default();
    for (i, item) in ids.children().filter(|n| tag(*n) == "sldId").enumerate() {
        bounded(i < MAX_SECTIONS)?;
        let key = links.get(&relation_id(item)?).ok_or_else(unsupported)?;
        check(key.starts_with("ppt/slides/"))?;
        let data = package.part(key)?;
        let slide = xml(&data)?;
        if matches!(slide.root_element().attribute("show"), Some("0" | "false")) {
            out.omitted += 1;
            continue;
        }
        let text = office_text(slide.root_element());
        out.append(format!("幻灯片 {}", i + 1), text)?;
    }
    Ok(out)
}

fn worksheet(doc: &Document<'_>, shared: &[String]) -> Result<String> {
    let mut text = String::new();
    for row in doc.descendants().filter(|n| tag(*n) == "row") {
        if matches!(row.attribute("hidden"), Some("1" | "true")) {
            continue;
        }
        for cell in row.children().filter(|n| tag(*n) == "c") {
            let reference = cell.attribute("r").unwrap_or("");
            bounded(reference.len() <= 24)?;
            let value = cell
                .children()
                .find(|n| tag(*n) == "v")
                .and_then(|n| n.text())
                .unwrap_or("");
            let content = match cell.attribute("t") {
                Some("s") => shared
                    .get(value.parse::<usize>().map_err(|_| unsupported())?)
                    .ok_or_else(unsupported)?
                    .as_str()
                    .to_string(),
                Some("inlineStr") => office_text(cell),
                Some("b") => if value == "1" { "TRUE" } else { "FALSE" }.to_string(),
                _ => value.to_string(),
            };
            if content.is_empty() {
                continue;
            }
            bounded(text.len() + content.len() < MAX_PART as usize)?;
            if !reference.is_empty() {
                text.push_str(reference);
                text.push(' ');
            }
            text.push_str(&content);
            text.push('\t');
        }
        text.push('\n');
    }
    Ok(text)
}
fn xlsx(package: &mut Package) -> Result<Book> {
    let mut shared = vec![];
    if package
        .entries
        .index_for_name_raw(b"xl/sharedStrings.xml")
        .is_some()
    {
        let data = package.part("xl/sharedStrings.xml")?;
        let strings = xml(&data)?;
        for child in strings
            .root_element()
            .children()
            .filter(|n| tag(*n) == "si")
        {
            shared.push(office_text(child));
        }
    }
    let data = package.part("xl/workbook.xml")?;
    let workbook = xml(&data)?;
    let ids = workbook
        .descendants()
        .find(|n| tag(*n) == "sheets")
        .ok_or_else(unsupported)?;
    let links = relations(
        &package.part("xl/_rels/workbook.xml.rels")?,
        "xl",
        "worksheet",
    )?;
    let mut out = Book::default();
    for (i, item) in ids.children().filter(|n| tag(*n) == "sheet").enumerate() {
        bounded(i < MAX_SECTIONS)?;
        if !item.attribute("state").is_none_or(|v| v == "visible") {
            out.omitted += 1;
            continue;
        }
        let key = links.get(&relation_id(item)?).ok_or_else(unsupported)?;
        check(key.starts_with("xl/worksheets/"))?;
        let data = package.part(key)?;
        let sheet = xml(&data)?;
        out.append(
            item.attribute("name").unwrap_or("工作表").to_string(),
            worksheet(&sheet, &shared)?,
        )?;
    }
    Ok(out)
}

pub(super) fn read(file: File, name: &str, page: usize, out: &mut Value) -> Result<()> {
    let mut archive = Package::open(file)?;
    let text = match extension(name).as_str() {
        "epub" => epub(&mut archive)?,
        "docx" => docx(&mut archive)?,
        "pptx" => pptx(&mut archive)?,
        "xlsx" => xlsx(&mut archive)?,
        _ => return Err(unsupported()),
    };
    require(
        !text.pages.is_empty(),
        "NO_TEXT",
        "没有可安全重排的正文，请导出原件查看。",
    )?;
    let (chapter, body) = text
        .pages
        .get(page)
        .ok_or_else(|| err("BAD_PAGE", "阅读页码超出范围。"))?;
    out["text"] = json!(body);
    out["page"] = json!(page);
    out["pages"] = json!(text.pages.len());
    out["chapter"] = json!(chapter);
    out["outline"] = json!(text.outline);
    out["omitted_sections"] = json!(text.omitted);
    out["layout"] = json!("plain_text");
    Ok(())
}
