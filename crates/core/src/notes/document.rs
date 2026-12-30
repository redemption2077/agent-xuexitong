//! Single new plain-text Chaoxing document, encoded as a Yjs update V1.
//! Never apply this format to an existing document (it cannot preserve rich text).
//! Byte fixtures were generated independently with Yjs 13.6.27.
use crate::common::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};

fn varint(out: &mut Vec<u8>, mut value: u32) {
    while value >= 128 {
        out.push((value as u8 & 127) | 128);
        value >>= 7;
    }
    out.push(value as u8);
}
fn text(out: &mut Vec<u8>, s: &str) {
    varint(out, s.len() as u32);
    out.extend_from_slice(s.as_bytes());
}

// Four structures. A map entry in docInfo, an XML paragraph in the editor's
// fragment, its XML text node, and the UTF-8 string at that node.
fn encode(client: u32, title: &str, body: &str) -> String {
    let mut out = Vec::with_capacity(80 + title.len() + body.len());
    out.extend([1, 4]);
    varint(&mut out, client);
    out.extend([0, 0x28, 1]);
    text(&mut out, "docInfo");
    text(&mut out, "title");
    out.extend([1, 119]);
    text(&mut out, title);
    out.extend([7, 1]);
    text(&mut out, "prosemirror");
    out.push(3);
    text(&mut out, "paragraph");
    out.extend([7, 0]);
    varint(&mut out, client);
    out.extend([1, 6, 4, 0]);
    varint(&mut out, client);
    out.push(2);
    text(&mut out, body);
    out.push(0); // No deletions.
    STANDARD.encode(out)
}

pub(super) fn snapshot(title: &str, body: &str) -> Result<String> {
    let mut bytes = [0; 4];
    getrandom::fill(&mut bytes).map_err(|_| err("ENTROPY", "无法分配文档编号。"))?;
    Ok(encode(u32::from_le_bytes(bytes).max(1), title, body))
}

// The offline fixture accepts only this narrow structure. No platform-supplied
// or user-supplied data is passed to this test transport.
pub(crate) fn demo_document(encoded: &str) -> Result<(String, String)> {
    fn integer(bytes: &mut &[u8]) -> Option<usize> {
        let mut out = 0;
        for i in 0..5 {
            let (&v, tail) = bytes.split_first()?;
            *bytes = tail;
            out |= usize::from(v & 127) << (7 * i);
            if v < 128 {
                return Some(out);
            }
        }
        None
    }
    fn string(bytes: &mut &[u8]) -> Option<String> {
        let len = integer(bytes)?;
        let (v, tail) = bytes.split_at_checked(len)?;
        *bytes = tail;
        Some(std::str::from_utf8(v).ok()?.to_owned())
    }
    fn parse(mut bytes: &[u8]) -> Option<(u32, String, String)> {
        bytes = bytes.strip_prefix(&[1, 4])?;
        let client = integer(&mut bytes)?.try_into().ok()?;
        bytes = bytes.strip_prefix(&[0, 0x28, 1])?;
        string(&mut bytes)?;
        string(&mut bytes)?;
        bytes = bytes.strip_prefix(&[1, 119])?;
        let title = string(&mut bytes)?;
        bytes = bytes.strip_prefix(&[7, 1])?;
        string(&mut bytes)?;
        bytes = bytes.strip_prefix(&[3])?;
        string(&mut bytes)?;
        bytes = bytes.strip_prefix(&[7, 0])?;
        integer(&mut bytes)?;
        bytes = bytes.strip_prefix(&[1, 6, 4, 0])?;
        integer(&mut bytes)?;
        bytes = bytes.strip_prefix(&[2])?;
        let body = string(&mut bytes)?;
        Some((client, title, body))
    }
    let bytes = STANDARD.decode(encoded).map_err(|_| bad())?;
    let (id, title, body) = parse(&bytes).ok_or_else(bad)?;
    require(
        encoded == encode(id, &title, &body),
        "BAD_DOCUMENT",
        "演示文档结构不完整。",
    )?;
    Ok((title, body))
}

#[cfg(test)]
#[test]
fn notes_yjs_reference_vectors() {
    for (id, title, body, expected) in [
        (
            37,
            "x",
            "Z",
            "AQQlACgBB2RvY0luZm8FdGl0bGUBdwF4BwELcHJvc2VtaXJyb3IDCXBhcmFncmFwaAcAJQEGBAAlAgFaAA==",
        ),
        (
            16838,
            "周记",
            "展示 📑\n换行",
            "AQTGgwEAKAEHZG9jSW5mbwV0aXRsZQF3BuWRqOiusAcBC3Byb3NlbWlycm9yAwlwYXJhZ3JhcGgHAMaDAQEGBADGgwECEuWxleekuiDwn5ORCuaNouihjAA=",
        ),
    ] {
        assert_eq!(encode(id, title, body), expected);
        assert_eq!(
            demo_document(expected).unwrap(),
            (title.to_string(), body.to_string())
        );
    }
    let long = "任选".repeat(601);
    assert_eq!(
        demo_document(&snapshot(&long, &long).unwrap()).unwrap().0,
        long
    );
}
