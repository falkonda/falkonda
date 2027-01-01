//! The file as it lies on the disk: a zip archive with a contents page, streams of records and solids. Good for a quick
//! look at a file, and to check what the full reader says against the bytes. The layouts are explained in `docs/F3D.md`.
use ecad_say::{say, word};
use crate::{Bad, Res, bad};
use ruzstd::decoding::StreamingDecoder;
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::ops::Range;
use zip::{CompressionMethod, ZipArchive};

/// Nothing in a file may grow larger than this when it is unpacked.
const MOST: u64 = 256 << 20;
const PARAMETER: &str = "7A6A3D31-BE74-4E19-9115-20642944C2E4";
const PARAMETERS: &str = "B0556F58-EE09-46A7-B18F-E296F48E5B13";

impl From<zip::result::ZipError> for Bad { fn from(e: zip::result::ZipError) -> Self { Bad(String::from(say!("the archive is damaged: {e}"))) } }
impl From<std::io::Error> for Bad { fn from(e: std::io::Error) -> Self { Bad(String::from(say!("the file cannot be read: {e}"))) } }
fn need(ok: bool, why: &str) -> Res<()> { if ok { Ok(()) } else { Err(bad(why)) } }

/// A member of the archive.
#[derive(Clone, Debug)]
pub struct Member { pub path: String, pub bytes: u64 }

pub struct Archive { zip: ZipArchive<Cursor<Vec<u8>>>, pub cover: Cover, pub members: Vec<Member> }

impl Archive {
    pub fn open(bytes: impl Into<Vec<u8>>) -> Res<Self> {
        let mut zip = ZipArchive::new(Cursor::new(bytes.into()))?;
        need(zip.len() <= 100_000, word!("the archive has too many members"))?;
        if zip.index_for_name("Manifest.dat").is_none() { return Err(bad(word!("this is not a Fusion design"))); }
        let cover = Cover::read(&unpack(&mut zip, "Manifest.dat")?)?;
        let mut members = vec![];
        for i in 0..zip.len() { let e = zip.by_index_raw(i)?; if !e.is_dir() { members.push(Member { path: e.name()?.into_owned(), bytes: e.size() }); } }
        Ok(Self { zip, cover, members })
    }
    pub fn get(&mut self, path: &str) -> Res<Vec<u8>> { unpack(&mut self.zip, path) }
    /// The folders that hold a stream of records.
    pub fn streams(&self) -> Vec<String> { self.members.iter().filter_map(|m| m.path.strip_suffix("/MetaStream.dat").map(String::from)).collect() }
    pub fn stream(&mut self, folder: &str) -> Res<Stream> { let (m, b) = (self.get(&format!("{folder}/MetaStream.dat"))?, self.get(&format!("{folder}/BulkStream.dat"))?); Stream::read(&m, b) }
    /// Every parameter of the design, user parameters and those of the features alike.
    pub fn parameters(&mut self) -> Res<Vec<Parameter>> {
        let mut out = vec![];
        for f in self.streams().iter().filter(|f| f.contains("Design")) { out.extend(self.stream(f)?.parameters()?.0); }
        Ok(out)
    }
    /// The little picture that Fusion shows in its file list.
    pub fn picture(&mut self) -> Option<Vec<u8>> {
        let p = self.members.iter().filter(|m| m.path.ends_with(".png")).max_by_key(|m| (m.path.to_lowercase().contains("thumb"), m.bytes))?.path.clone();
        self.get(&p).ok().filter(|b| b.starts_with(b"\x89PNG"))
    }
}

/// The designs inside an archive of several, by the names of their files.
pub struct Linked { pub files: HashMap<String, Vec<u8>>, /** The one that the others stand in. */ pub root: Option<Vec<u8>> }

/// Whether this is an archive of several designs, as Fusion writes them with the ending `.f3z`.
pub fn is_linked(bytes: &[u8]) -> bool {
    ZipArchive::new(Cursor::new(bytes)).is_ok_and(|z| z.index_for_name("Manifest.dat").is_none() && z.file_names().any(|n| n.is_ok_and(|n| n.to_ascii_lowercase().ends_with(".f3d"))))
}
/// Whether this is a document of FreeCAD: an archive with this file at its top. A broken archive is told by its first member.
pub fn is_freecad(bytes: &[u8]) -> bool {
    const TOP: &str = "Document.xml";
    match ZipArchive::new(Cursor::new(bytes)) { Ok(z) => z.index_for_name(TOP).is_some(), Err(_) => bytes.get(30..30 + TOP.len()) == Some(TOP.as_bytes()) }
}
/// What is broken in the archive, if something is.
pub fn hurt(bytes: &[u8]) -> Option<String> {
    let mut z = match ZipArchive::new(Cursor::new(bytes.to_vec())) { Ok(z) => z, Err(e) => return Some(e.to_string()) };
    let names: Vec<(String, u64)> = (0..z.len()).filter_map(|i| { let e = z.by_index_raw(i).ok()?; (e.is_file() && !e.encrypted()).then(|| Some((e.name().ok()?.into_owned(), e.size())))? }).collect();
    names.iter().filter(|n| n.1 <= MOST).find_map(|(n, _)| unpack(&mut z, n).err().map(|e| if e.0.starts_with(n.as_str()) { e.0 } else { format!("{n}: {e}") }))
}
/// How many bytes the solids of a design take, with those of earlier steps.
pub fn solid_bytes(bytes: &[u8]) -> u64 {
    let Ok(mut z) = ZipArchive::new(Cursor::new(bytes)) else { return 0 };
    (0..z.len()).filter_map(|i| { let e = z.by_index_raw(i).ok()?; let solid = e.name().is_ok_and(|n| n.contains("/Breps.BlobParts/")); solid.then(|| e.size()) }).sum()
}
pub fn linked(bytes: &[u8]) -> Res<Linked> {
    let mut zip = ZipArchive::new(Cursor::new(bytes.to_vec()))?;
    need(zip.len() <= 10_000, word!("the archive has too many members"))?;
    let mut names = vec![];
    for i in 0..zip.len() { let n = zip.by_index_raw(i)?.name()?.into_owned(); if n.to_ascii_lowercase().ends_with(".f3d") { names.push(n); } }
    let cover = unpack(&mut zip, "Manifest.json").unwrap_or_default();
    let cover = String::from_utf8_lossy(&cover).into_owned();
    let (mut files, mut root) = (HashMap::new(), None);
    for n in names {
        let b = unpack(&mut zip, &n)?;
        let short = crate::whole::last(&n).to_string();
        // {"root":"name.f3d"}
        if cover.split_once("\"root\"").is_some_and(|c| c.1.contains(&format!("\"{n}\""))) { root = Some(b); } else { files.insert(short, b); }
    }
    Ok(Linked { files, root })
}

fn unpack(zip: &mut ZipArchive<Cursor<Vec<u8>>>, path: &str) -> Res<Vec<u8>> {
    let i = zip.index_for_name(path).ok_or_else(|| Bad(String::from(say!("{path} is missing"))))?;
    let e = zip.by_index_raw(i)?;
    need(!e.encrypted() && e.is_file(), word!("a member of the archive is locked"))?;
    let (size, crc) = (e.size(), e.crc32());
    need(size <= MOST, word!("a member of the archive is too large"))?;
    let mut out = vec![];
    if e.compression() == CompressionMethod::ZSTD {
        StreamingDecoder::new_with_max_window_size(e, MOST).map_err(|e| Bad(String::from(say!("{path} is damaged: {e}"))))?.take(size + 1).read_to_end(&mut out)?;
    } else { drop(e); zip.by_index(i)?.take(size + 1).read_to_end(&mut out)?; }
    if out.len() as u64 != size || crc32fast::hash(&out) != crc { return Err(bad(String::from(say!("{path} is damaged")))); }
    Ok(out)
}

struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Res<&'a [u8]> { let (a, b) = self.0.split_at_checked(n).ok_or_else(|| Bad(word!("a record ends too early").into()))?; self.0 = b; Ok(a) }
    fn fixed<const N: usize>(&mut self) -> Res<[u8; N]> { let mut a = [0; N]; a.copy_from_slice(self.take(N)?); Ok(a) }
    fn byte(&mut self) -> Res<u8> { Ok(self.fixed::<1>()?[0]) }
    fn int(&mut self) -> Res<u32> { self.fixed().map(u32::from_le_bytes) }
    fn long(&mut self) -> Res<u64> { self.fixed().map(u64::from_le_bytes) }
    /// How many things of at least `width` bytes follow.
    fn count(&mut self, width: usize) -> Res<usize> { let n = self.int()? as usize; need(n <= 1_000_000 && n <= self.0.len() / width, word!("a record names more than there is"))?; Ok(n) }
    fn text(&mut self) -> Res<String> { let n = self.count(1)?; String::from_utf8(self.take(n)?.to_vec()).map_err(|_| Bad(word!("a word is damaged").into())) }
    fn wide(&mut self) -> Res<String> { let n = self.count(2)?; String::from_utf16(&self.take(2 * n)?.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>()).map_err(|_| Bad(word!("a word is damaged").into())) }
    fn made_by(&mut self) -> Res<Vec<u32>> { let mut v = vec![self.int()?, self.int()?]; if v[0] == 1234 { v.extend([self.int()?, self.int()?]); } Ok(v) }
    fn ids(&mut self) -> Res<Vec<u64>> { (0..self.count(8)?).map(|_| self.long()).collect() }
}

/// The contents page.
#[derive(Clone, Debug, PartialEq)]
pub struct Cover { pub format: String, pub label: String, pub about: String, pub document: String, pub asset: String, pub made_by: Vec<u32> }
impl Cover {
    pub fn read(data: &[u8]) -> Res<Self> {
        let mut r = Bytes(data);
        let (format, kind, end) = (r.text()?, r.text()?, r.wide()?);
        need(kind == "FusionDocType" && end.eq_ignore_ascii_case(".f3d"), word!("this is not a Fusion design"))?;
        Ok(Self { format, label: r.wide()?, about: r.wide()?, document: r.wide()?, asset: r.wide()?, made_by: r.made_by()? })
    }
}

/// A kind of record, by the number that never changes between versions of Fusion.
#[derive(Clone, Debug)]
pub struct Kind { pub guid: String, pub base: String, pub version: u32, pub ids: Vec<u64> }

/// Records and where each one begins.
pub struct Stream { pub name: String, pub kinds: Vec<Kind>, pub records: Vec<(u64, u64)>, pub bytes: Vec<u8> }

fn places(r: &mut Bytes, len: usize) -> Res<Vec<(u64, u64)>> {
    let mut out: Vec<(u64, u64)> = vec![];
    for _ in 0..r.count(16)? { let (id, at) = (r.long()?, r.long()?); need(out.last().is_none_or(|l| at > l.1) && at < len as u64, word!("a record lies outside of its stream"))?; out.push((id, at)); }
    Ok(out)
}

impl Stream {
    pub fn read(meta: &[u8], bytes: Vec<u8>) -> Res<Self> {
        let mut r = Bytes(meta);
        let name = r.text()?;
        (r.int()?, r.wide()?, r.made_by()?, r.text()?, r.text()?, r.int()?, r.int()?);
        let mut kinds = vec![];
        for _ in 0..r.count(20)? { let (guid, base, version) = (r.text()?, r.text()?, r.int()?); r.text()?; kinds.push(Kind { guid, base, version, ids: r.ids()? }); }
        r.ids()?;
        let records = places(&mut r, bytes.len())?;
        places(&mut r, bytes.len())?;
        Ok(Self { name, kinds, records, bytes })
    }
    fn spans(&self) -> HashMap<u64, Range<usize>> { self.records.iter().enumerate().map(|(i, r)| (r.0, r.1 as usize..self.records.get(i + 1).map_or(self.bytes.len(), |n| n.1 as usize))).collect() }
    fn of<'a>(&'a self, guid: &'a str) -> impl Iterator<Item = (u32, u64)> + 'a { self.kinds.iter().filter(move |k| k.guid.eq_ignore_ascii_case(guid)).flat_map(|k| k.ids.iter().map(|i| (k.version, *i))) }
    /// The parameters, and how many could not be read because their layout is another one.
    pub fn parameters(&self) -> Res<(Vec<Parameter>, usize)> {
        let (lists, spans): (HashSet<u64>, _) = (self.of(PARAMETERS).map(|p| p.1).collect(), self.spans());
        let (mut out, mut left) = (vec![], 0);
        for (v, id) in self.of(PARAMETER) {
            let one = spans.get(&id).filter(|_| matches!(v, 8 | 10)).and_then(|s| Parameter::read(v, id, s.start, &self.bytes[s.clone()]).ok()).filter(|p| lists.contains(&p.1));
            match one { Some((p, _)) => out.push(p), None => left += 1 }
        }
        Ok((out, left))
    }
}

/// A parameter with its sum. Lengths are in cm and angles in radians, as Fusion keeps them.
#[derive(Clone, Debug, PartialEq)]
pub struct Parameter { pub id: u64, pub user: bool, pub name: String, pub note: String, pub role: String, pub sum: String, pub unit: String, pub value: f64, pub at: usize }
impl Parameter {
    fn read(version: u32, id: u64, start: usize, bytes: &[u8]) -> Res<(Self, u64)> {
        let (mut r, new) = (Bytes(bytes), version == 10);
        let tag = r.text()?;
        need(tag.len() == 3 && tag.bytes().all(|b| b.is_ascii_digit()) && u64::from(r.int()?) == id, word!("not a parameter"))?;
        need(r.fixed::<10>()? == [0; 10] && r.byte()? <= 1 && (!new || r.fixed::<4>()? == [0; 4]) && r.int()? <= 6 && r.byte()? == 0, word!("a parameter begins in an unknown way"))?;
        let note = r.wide()?;
        r.int()?;
        let owned = r.byte()?;
        need(owned == 0 || owned == 1 && { r.int()?; r.fixed::<6>()? == [0; 6] }, word!("a parameter has an unknown owner"))?;
        let sum = r.wide()?;
        let f = r.take(if new { 11 } else { 10 })?;
        need(f.iter().all(|b| *b <= 1) && f[1..5] == [0; 4] && (!new || f[7] == 0), word!("a parameter has unknown marks"))?;
        let user = f[f.len() - 1] == 1;
        need(!user || owned == 0, word!("a user parameter belongs to a feature"))?;
        let (role, _, unit, name) = (r.wide()?, r.wide()?, r.wide()?, r.wide()?);
        let at = start + bytes.len() - r.0.len();
        let value = f64::from_bits(r.long()?);
        need(value.is_finite() && r.fixed::<2>()? == [0, 1], word!("a parameter has no value"))?;
        let list = u64::from(r.int()?);
        need(r.fixed::<6>()? == [0; 6] && r.0.is_empty(), word!("a parameter ends in an unknown way"))?;
        Ok((Self { id, user, name, note, role, sum, unit, value, at }, list))
    }
}

/// The first lines of a stored solid.
#[derive(Clone, Debug)]
pub struct Head { pub wide: bool, pub version: u32, pub history: bool, pub product: String, pub saved: String, pub scale: f64, pub fine: f64 }
impl Head {
    pub fn read(data: &[u8]) -> Res<Self> {
        let mut r = Bytes(data);
        need(r.take(14)? == b"ASM BinaryFile", word!("this is not a stored solid"))?;
        let wide = match r.byte()? { b'4' => false, b'8' => true, _ => return Err(bad(word!("this kind of stored solid is unknown"))) };
        let version = r.int()?;
        let marks = if wide { r.take(12)?; r.long()?; r.long()? } else { r.take(4)?; r.int()?; r.int()?.into() };
        let word = |r: &mut Bytes| -> Res<String> { need(r.byte()? == 7, word!("a stored solid has no name"))?; let n = r.byte()?.into(); Ok(String::from_utf8_lossy(r.take(n)?).into_owned()) };
        let real = |r: &mut Bytes| -> Res<f64> { need(r.byte()? == 6, word!("a stored solid has no size"))?; Ok(f64::from_bits(r.long()?)) };
        let product = word(&mut r)?;
        word(&mut r)?;
        Ok(Self { wide, version, history: marks & 1 != 0, product, saved: word(&mut r)?, scale: real(&mut r)?, fine: real(&mut r)? })
    }
}
