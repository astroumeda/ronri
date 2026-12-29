//! The pages of a PDF as pictures, drawn by Windows itself.
use ronri_core::desk::native;
use windows::core::{Result, HSTRING};
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};

pub fn pages(pdf: &str, stem: &str, scale: f64, first: usize, last: usize) -> std::result::Result<Vec<(f64, f64)>, String> {
    draw(pdf, stem, scale, first, last).map_err(|e| format!("the PDF could not be drawn: {}", e.message()))
}
fn draw(pdf: &str, stem: &str, scale: f64, first: usize, last: usize) -> Result<Vec<(f64, f64)>> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(native(pdf).as_os_str()))?.join()?;
    let doc = PdfDocument::LoadFromFileAsync(&file)?.join()?;
    let mut out = vec![];
    for k in first as u32 - 1..doc.PageCount()?.min(last as u32) {
        let page = doc.GetPage(k)?;
        // Windows measures a page in 96 to the inch; everything else here counts 72
        let size = page.Size()?;
        let (w, h) = (size.Width as f64 * 0.75, size.Height as f64 * 0.75);
        let how = PdfPageRenderOptions::new()?;
        how.SetDestinationWidth((w * scale).round() as u32)?;
        how.SetDestinationHeight((h * scale).round() as u32)?;
        let to = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&to, &how)?.join()?;
        let size = to.Size()? as u32;
        let from = DataReader::CreateDataReader(&to.GetInputStreamAt(0)?)?;
        from.LoadAsync(size)?.join()?;
        let mut data = vec![0u8; size as usize];
        from.ReadBytes(&mut data)?;
        std::fs::write(native(&format!("{stem}-{}.png", k + 1)), data)?;
        out.push((w, h));
    }
    Ok(out)
}
