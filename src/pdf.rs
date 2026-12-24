//! PDF files opened to write on them. Windows draws the pages, and the marks are added to a copy of the file.
use crate::draw;
use base64::{Engine, engine::general_purpose::STANDARD};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use serde::Deserialize;
use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
};
use windows::{
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream},
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
    core::Result,
};

/// Larger files would not fit in the messages between the page and the app.
pub const MAX_SIZE: usize = 80 << 20;

/// Something drawn on a page. Positions and sizes are parts of the width of the page, from its top left corner.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Mark {
    pub page: usize,
    pub marker: bool,
    /// Written `#rrggbb`.
    pub color: String,
    pub width: f32,
    pub points: Vec<f32>,
    /// PNG file in base64, in place of a line.
    pub picture: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub enum Job {
    /// Asks for the size of the pages, or why the file did not open.
    Sizes,
    /// Number of a page and width of its picture, in pixels.
    Draw(u32, u32),
    Save(Vec<Mark>, PathBuf),
}
pub enum Answer {
    /// Width and height of each page.
    Opened(Vec<[f32; 2]>),
    /// End of the name of the text that says why.
    Refused(&'static str),
    /// Number of a page and its PNG picture in base64.
    Drawn(u32, String),
    Saved(Option<PathBuf>),
}

/// Opens a file on a thread of its own, which ends when the sender is dropped.
pub fn open(bytes: Vec<u8>, answer: impl Fn(Answer) + Send + 'static) -> Sender<Job> {
    let (sender, jobs) = channel();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        match read(&bytes) {
            Ok((doc, sizes)) => {
                work(&doc, &sizes, &bytes, &jobs, &answer);
            }
            Err(_) => jobs.iter().for_each(|_| answer(Answer::Refused("unreadable"))),
        }
    });
    sender
}
fn read(bytes: &[u8]) -> Result<(PdfDocument, Vec<[f32; 2]>)> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    let doc = PdfDocument::LoadFromStreamAsync(&stream)?.join()?;
    let size = |i| {
        let s = doc.GetPage(i)?.Size()?;
        Ok([s.Width, s.Height])
    };
    let sizes = (0..doc.PageCount()?).map(size).collect::<Result<_>>()?;
    Ok((doc, sizes))
}
fn work(doc: &PdfDocument, sizes: &[[f32; 2]], bytes: &[u8], jobs: &Receiver<Job>, answer: &impl Fn(Answer)) {
    for job in jobs {
        match job {
            Job::Sizes => answer(Answer::Opened(sizes.to_vec())),
            Job::Draw(page, width) => {
                if let Ok(v) = picture(doc, page, width) {
                    answer(Answer::Drawn(page, STANDARD.encode(v)));
                }
            }
            Job::Save(marks, path) => {
                let ok = with_marks(bytes, &marks).is_some_and(|v| std::fs::write(&path, v).is_ok());
                answer(Answer::Saved(ok.then_some(path)));
            }
        }
    }
}
fn picture(doc: &PdfDocument, page: u32, width: u32) -> Result<Vec<u8>> {
    let (stream, options) = (InMemoryRandomAccessStream::new()?, PdfPageRenderOptions::new()?);
    options.SetDestinationWidth(width.clamp(100, 4000))?;
    doc.GetPage(page)?.RenderWithOptionsToStreamAsync(&stream, &options)?.join()?;
    let n = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(n)?.join()?;
    let mut v = vec![0; n as usize];
    reader.ReadBytes(&mut v)?;
    Ok(v)
}

/// The file with the marks on top of its pages. Nothing when it cannot be changed, such as a protected file.
fn with_marks(bytes: &[u8], marks: &[Mark]) -> Option<Vec<u8>> {
    let mut doc = Document::load_mem(bytes).ok()?;
    if doc.is_encrypted() {
        return None;
    }
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for (i, id) in pages.into_iter().enumerate() {
        let mine: Vec<_> = marks.iter().filter(|m| m.page == i).collect();
        if !mine.is_empty() {
            draw_on_page(&mut doc, id, &mine)?;
        }
    }
    let mut out = vec![];
    doc.save_to(&mut out).ok()?;
    Some(out)
}
/// A value of a page, which can come from the groups of pages above it.
fn inherited(doc: &Document, page: ObjectId, key: &[u8]) -> Option<Object> {
    let mut id = page;
    // A damaged file can turn in circles.
    for _ in 0..50 {
        let d = doc.get_dictionary(id).ok()?;
        if let Ok(v) = d.get(key) {
            return Some(resolve(doc, v));
        }
        id = d.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}
fn resolve(doc: &Document, v: &Object) -> Object {
    doc.dereference(v).map_or(Object::Null, |(_, v)| v.clone())
}
fn corners(doc: &Document, page: ObjectId, key: &[u8]) -> Option<[f32; 4]> {
    let v = inherited(doc, page, key)?;
    let n: Vec<f32> = v.as_array().ok()?.iter().filter_map(|x| resolve(doc, x).as_float().ok()).collect();
    let [a, b, c, d] = n[..] else { return None };
    Some([a.min(c), b.min(d), a.max(c), b.max(d)])
}
/// How to go from the page as it is seen, with its top left corner at zero, to its own space.
fn placement([x0, y0, x1, y1]: [f32; 4], turn: i64) -> ([f32; 6], f32) {
    match turn.rem_euclid(360) {
        90 => ([0.0, 1.0, 1.0, 0.0, x0, y0], y1 - y0),
        180 => ([-1.0, 0.0, 0.0, 1.0, x1, y0], x1 - x0),
        270 => ([0.0, -1.0, -1.0, 0.0, x1, y1], y1 - y0),
        _ => ([1.0, 0.0, 0.0, -1.0, x0, y1], x1 - x0),
    }
}
fn draw_on_page(doc: &mut Document, page: ObjectId, marks: &[&Mark]) -> Option<()> {
    let paper = corners(doc, page, b"MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
    let seen = corners(doc, page, b"CropBox").unwrap_or(paper);
    let seen = [seen[0].max(paper[0]), seen[1].max(paper[1]), seen[2].min(paper[2]), seen[3].min(paper[3])];
    let turn = inherited(doc, page, b"Rotate").and_then(|v| v.as_i64().ok()).unwrap_or(0);
    let (m, width) = placement(seen, turn);

    let (mut text, mut pictures) = (String::new(), Dictionary::new());
    for x in marks {
        if x.picture.is_empty() {
            text += &line(x, width);
        } else if let Some(id) = add_picture(doc, &x.picture) {
            let name = format!("P{}", id.0);
            let (w, h) = (x.w * width, x.h * width);
            text += &format!("q {w:.3} 0 0 {:.3} {:.3} {:.3} cm /{name} Do Q\n", -h, x.x * width, x.y * width + h);
            pictures.set(name, id);
        }
    }
    // The marks keep their own resources, so nothing can clash with the names of the page.
    let height = if turn.rem_euclid(180) == 90 { seen[2] - seen[0] } else { seen[3] - seen[1] };
    let form = dictionary! {
        "Type" => "XObject", "Subtype" => "Form",
        "BBox" => vec![0.into(), 0.into(), width.into(), height.into()],
        "Resources" => dictionary! {
            "XObject" => pictures,
            "ExtGState" => dictionary! { "Marker" => dictionary! { "BM" => "Multiply" } },
        },
    };
    let form = doc.add_object(Stream::new(form, text.into_bytes()));

    let mut resources = inherited(doc, page, b"Resources").and_then(|v| v.as_dict().cloned().ok()).unwrap_or_default();
    let known = resources.get(b"XObject").map(|v| resolve(doc, v)).ok();
    let mut objects = known.and_then(|v| v.as_dict().cloned().ok()).unwrap_or_default();
    let name = format!("Lys{}", form.0);
    objects.set(name.clone(), form);
    resources.set("XObject", objects);

    let before = doc.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
    let place = m.map(|v| format!("{v:.3}")).join(" ");
    let after = format!("\nQ\nq {place} cm /{name} Do Q\n");
    let after = doc.add_object(Stream::new(Dictionary::new(), after.into_bytes()));
    let old = doc.get_dictionary(page).ok()?.get(b"Contents").cloned().ok();
    let mut contents: Vec<Object> = vec![before.into()];
    match old.as_ref().map(|v| (v, resolve(doc, v))) {
        Some((_, Object::Array(v))) => contents.extend(v),
        Some((v, Object::Stream(_))) => contents.push(v.clone()),
        _ => {}
    }
    contents.push(after.into());
    let d = doc.get_object_mut(page).ok()?.as_dict_mut().ok()?;
    d.set("Contents", contents);
    d.set("Resources", resources);
    Some(())
}
fn line(m: &Mark, width: f32) -> String {
    let part =
        |i: usize| m.color.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0) as f32 / 255.0;
    let mut points = m.points.as_chunks::<2>().0.iter().map(|p| format!("{:.2} {:.2}", p[0] * width, p[1] * width));
    let Some(first) = points.next() else { return String::new() };
    let mut s = format!("q {}1 J 1 j ", if m.marker { "/Marker gs " } else { "" });
    s += &format!("{:.3} {:.3} {:.3} RG {:.3} w {first} m ", part(1), part(3), part(5), m.width * width);
    let rest: Vec<_> = points.collect();
    // A single point is a dot.
    if rest.is_empty() {
        s += &format!("{first} l ");
    }
    rest.iter().for_each(|p| s += &format!("{p} l "));
    s + "S Q\n"
}
fn add_picture(doc: &mut Document, png: &str) -> Option<ObjectId> {
    let (w, h, pixels) = draw::pixels(&STANDARD.decode(png).ok()?).ok()?;
    let pack = |v: Vec<u8>| miniz_oxide::deflate::compress_to_vec_zlib(&v, 6);
    let colors = pixels.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect();
    let opacity = pixels.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
    let entry = |space: &str| {
        dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => w as i64, "Height" => h as i64,
            "ColorSpace" => space, "BitsPerComponent" => 8, "Filter" => "FlateDecode",
        }
    };
    let mask = doc.add_object(Stream::new(entry("DeviceGray"), pack(opacity)));
    let mut picture = entry("DeviceRGB");
    picture.set("SMask", mask);
    Some(doc.add_object(Stream::new(picture, pack(colors))))
}

/// Path of a local file from its address.
pub fn local_path(url: &str) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::PathCreateFromUrlW;
    if !url.starts_with("file:") {
        return None;
    }
    let (mut v, mut n) = (vec![0u16; 4096], 4096);
    let url = windows::core::HSTRING::from(url.split('#').next()?);
    unsafe { PathCreateFromUrlW(&url, windows::core::PWSTR(v.as_mut_ptr()), &mut n, 0).ok()? };
    Some(String::from_utf16_lossy(&v[..n as usize]).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A page turned by a quarter, whose box does not start at zero.
    fn sample() -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages = doc.new_object_id();
        let content = doc.add_object(Stream::new(Dictionary::new(), b"0 0 10 10 re f".to_vec()));
        let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages, "Contents" => content });
        let tree = dictionary! {
            "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1, "Rotate" => 90,
            "MediaBox" => vec![10.into(), 20.into(), 210.into(), 420.into()],
        };
        doc.objects.insert(pages, Object::Dictionary(tree));
        let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        doc.trailer.set("Root", root);
        let mut v = vec![];
        doc.save_to(&mut v).unwrap();
        v
    }
    #[test]
    fn adds_marks_over_the_page() {
        let mark =
            Mark { color: "#ff0000".into(), width: 0.01, points: vec![0.0, 0.0, 0.5, 0.25], ..Default::default() };
        let v = with_marks(&sample(), &[mark]).unwrap();
        let doc = Document::load_mem(&v).unwrap();
        let page = doc.get_pages()[&1];
        let text = String::from_utf8_lossy(&doc.get_page_content(page)).to_string();
        assert!(text.contains("0 0 10 10 re f") && text.contains("0.000 1.000 1.000 0.000 10.000 20.000 cm"), "{text}");
        let all = String::from_utf8_lossy(&v).to_string();
        // Seen from its side, the page is 400 wide.
        assert!(all.contains("4.000 w 0.00 0.00 m 200.00 100.00 l S Q"), "{all}");
        assert!(with_marks(b"not a file", &[]).is_none());
    }
    #[test]
    fn finds_local_files() {
        assert_eq!(local_path("file:///C:/My%20files/a.pdf#page=2").unwrap(), PathBuf::from(r"C:\My files\a.pdf"));
        assert!(local_path("https://a.fr/a.pdf").is_none());
    }
}
