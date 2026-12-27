//! Tickets pour imprimante thermique 80 mm (EPSON TM-T20III).
//!
//! Chaque ticket est dessiné comme une image (police Arial + logo, comme à
//! l'aperçu), puis envoyé en raster ESC/POS (GS v 0) sans ses zones blanches,
//! suivi d'une coupe.
//! Les polices sont chargées à la demande puis libérées : rien ne reste en
//! mémoire entre deux impressions.

use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};

use crate::util::DateTime;

const WIDTH: usize = 576; // largeur imprimable de la TM-T20III en 80 mm
const ROW_BYTES: usize = WIDTH / 8;
const BAND_ROWS: usize = 24; // hauteur d'une bande envoyée à l'imprimante (255 au plus)
const MARGIN: usize = 8;
const INIT: &[u8] = b"\x1b@";
const UNITS: &[u8] = b"\x1dP\xcb\xcb"; // unités de déplacement : 1/203 pouce = 1 point
const CUT: &[u8] = b"\x1dV\x42\x00"; // coupe partielle avec avance papier

pub struct TicketItem {
    pub product_id: Option<i64>,
    pub name: String,
    pub quantity: i64,
    pub unit: i64,
    pub line: i64,
}

/// Bas de ticket propre à l'événement.
#[derive(Default)]
pub struct TicketExtras {
    /// Lignes du message de bas de ticket (vide : « Merci pour votre soutien »).
    pub footer: Vec<String>,
    /// Images partenaires (fichiers image), imprimées en bas, 3 par ligne.
    pub partners: Vec<Vec<u8>>,
    /// Mention « ATTENTION - validité ticket/date en titre ».
    pub validity: bool,
}

pub struct SaleTicket {
    pub id: i64,
    pub created_at: DateTime,
    pub total: i64,
    pub items: Vec<TicketItem>,
}

struct Fonts {
    regular: FontVec,
    bold: FontVec,
}

#[derive(Clone, Copy)]
struct Style {
    bold: bool,
    size: f32,
}

const F_ORG: Style = Style { bold: true, size: 28.0 };
const F_SUB: Style = Style { bold: false, size: 20.0 };
const F_PROD: Style = Style { bold: true, size: 44.0 };
const F_ITEM: Style = Style { bold: true, size: 30.0 };
const F_DET: Style = Style { bold: false, size: 22.0 };
const F_TOTAL: Style = Style { bold: true, size: 32.0 };
const F_META: Style = Style { bold: false, size: 19.0 };
const F_ATT: Style = Style { bold: true, size: 19.0 };

fn load_font(names: &[&str]) -> Result<FontVec, String> {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:/Windows".into());
    for name in names {
        for path in [format!("{windir}/Fonts/{name}"), format!("C:/Windows/Fonts/{name}"), name.to_string()] {
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(f) = FontVec::try_from_vec(bytes) {
                    return Ok(f);
                }
            }
        }
    }
    Err(format!("police introuvable ({})", names.join(", ")))
}

impl Fonts {
    fn load() -> Result<Fonts, String> {
        Ok(Fonts {
            regular: load_font(&["arial.ttf", "Arial.ttf", "DejaVuSans.ttf"])?,
            bold: load_font(&["arialbd.ttf", "Arial Bold.ttf", "DejaVuSans-Bold.ttf"])?,
        })
    }
}

/// Image en niveaux de gris (255 = blanc) qu'on remplit de haut en bas.
struct Canvas<'f> {
    fonts: &'f Fonts,
    px: Vec<u8>,
    y: usize,
}

impl<'f> Canvas<'f> {
    fn new(fonts: &'f Fonts) -> Self {
        Canvas { fonts, px: vec![255u8; WIDTH * 2600], y: MARGIN }
    }

    fn height(&self) -> usize {
        self.px.len() / WIDTH
    }

    fn ensure_rows(&mut self, rows: usize) {
        if rows > self.height() {
            self.px.resize(rows * WIDTH, 255);
        }
    }

    /// Assombrit un pixel avec une couverture 0..1 (encre noire).
    fn ink(&mut self, x: i64, y: i64, coverage: f32) {
        if x < 0 || y < 0 || x >= WIDTH as i64 {
            return;
        }
        let (x, y) = (x as usize, y as usize);
        self.ensure_rows(y + 1);
        let p = &mut self.px[y * WIDTH + x];
        let a = coverage.clamp(0.0, 1.0);
        *p = (*p as f32 * (1.0 - a)).round() as u8;
    }

    /// Texte centré ; le haut de l'encre est posé sur `self.y`.
    fn text(&mut self, text: &str, style: Style, gap_after: usize) {
        let font = if style.bold { &self.fonts.bold } else { &self.fonts.regular };
        let units = font.units_per_em().unwrap_or(2048.0);
        let unscaled_height = font.height_unscaled();
        // Même taille qu'avec Pillow : `size` = taille du cadratin en pixels.
        let scale = PxScale::from(style.size * unscaled_height / units);
        let sf = font.as_scaled(scale);

        let mut glyphs = Vec::new();
        let mut caret = 0.0f32;
        let mut prev = None;
        for ch in text.chars() {
            let id = sf.glyph_id(ch);
            if let Some(p) = prev {
                caret += sf.kern(p, id);
            }
            glyphs.push(id.with_scale_and_position(scale, point(caret, sf.ascent())));
            caret += sf.h_advance(id);
            prev = Some(id);
        }
        // Rendu dans un repère local (origine = haut de la ligne).
        let mut pixels: Vec<(i64, i64, f32)> = Vec::new();
        for g in glyphs.into_iter().filter_map(|g| font.outline_glyph(g)) {
            let b = g.px_bounds();
            let (ox, oy) = (b.min.x as i64, b.min.y as i64);
            g.draw(|gx, gy, c| {
                if c > 0.0 {
                    pixels.push((ox + gx as i64, oy + gy as i64, c));
                }
            });
        }
        // Hauteur = encre réellement noire après seuillage (comme Pillow).
        let dark = pixels.iter().filter(|p| p.2 > 0.4).map(|p| p.1);
        let (Some(top), Some(bottom)) = (dark.clone().min(), dark.max()) else {
            // Ligne vide : seulement l'espacement demandé.
            self.y += gap_after;
            return;
        };
        // Centrage sur la largeur d'avance du texte (comme Pillow).
        let dx = ((WIDTH as f32 - caret) / 2.0).floor() as i64;
        let dy = self.y as i64 - top;
        for (x, y, c) in pixels {
            self.ink(x + dx, y + dy, c);
        }
        self.y += (bottom - top + 1) as usize + gap_after;
    }

    fn logo(&mut self, bytes: &[u8]) {
        let Some(gray) = to_gray(bytes) else { return };
        let small = fit(&gray, 110, 220); // logo discret
        let left = (WIDTH - small.width() as usize) / 2;
        self.blit(&small, left, self.y);
        self.y += small.height() as usize + 14;
    }

    /// Images partenaires : 3 par ligne, centrées, même hauteur maximale.
    fn partners(&mut self, images: &[Vec<u8>]) {
        let grays: Vec<_> = images.iter().filter_map(|b| to_gray(b)).collect();
        for row in grays.chunks(3) {
            let cell = (WIDTH - 2 * MARGIN) / row.len();
            let max_w = (cell - 20).min(200) as u32;
            let smalls: Vec<_> = row.iter().map(|g| fit(g, max_w, 90)).collect();
            let row_h = smalls.iter().map(|s| s.height() as usize).max().unwrap_or(0);
            for (i, s) in smalls.iter().enumerate() {
                let x = MARGIN + i * cell + (cell - s.width() as usize) / 2;
                let y = self.y + (row_h - s.height() as usize) / 2;
                self.blit(s, x, y);
            }
            self.y += row_h + 12;
        }
    }

    fn blit(&mut self, img: &image::GrayImage, left: usize, top: usize) {
        self.ensure_rows(top + img.height() as usize);
        for (x, y, p) in img.enumerate_pixels() {
            let xx = left + x as usize;
            if xx < WIDTH {
                self.px[(top + y as usize) * WIDTH + xx] = p[0];
            }
        }
    }

    fn separator(&mut self) {
        let y = self.y + 12;
        self.ensure_rows(y + 2);
        let mut x = MARGIN;
        while x < WIDTH - MARGIN {
            for xx in x..=(x + 6).min(WIDTH - 1) {
                for yy in [y - 1, y] {
                    self.px[yy * WIDTH + xx] = 0;
                }
            }
            x += 12;
        }
        self.y = y + 22;
    }

    fn space(&mut self, px: usize) {
        self.y += px;
    }

    /// Image noir et blanc (seuil 128) en ESC/POS + coupe.
    fn to_escpos(&mut self) -> Vec<u8> {
        let h = self.y + MARGIN;
        self.ensure_rows(h);
        let mut raster = vec![0u8; ROW_BYTES * h];
        for (i, _) in self.px[..WIDTH * h].iter().enumerate().filter(|(_, p)| **p < 128) {
            let (x, y) = (i % WIDTH, i / WIDTH);
            raster[y * ROW_BYTES + x / 8] |= 0x80 >> (x % 8);
        }
        let mut out = Vec::new();
        out.extend_from_slice(INIT);
        encode_raster(&raster, &mut out);
        out.extend_from_slice(CUT);
        out
    }

    /// Image du ticket (pour les tests visuels).
    #[allow(dead_code)]
    fn snapshot(&self) -> (usize, Vec<u8>) {
        let h = (self.y + MARGIN).min(self.height());
        (h, self.px[..h * WIDTH].iter().map(|p| if *p < 128 { 0 } else { 255 }).collect())
    }
}

/// Envoie l'image par bandes, sans les blancs : chaque bande est réduite à sa
/// partie imprimée (marge de gauche GS L) et les bandes vides deviennent une
/// simple avance du papier (ESC J). Certaines imprimantes (TM-T20II Ethernet)
/// reçoivent les données lentement : le même ticket sort 3 à 4 fois plus vite.
fn encode_raster(raster: &[u8], out: &mut Vec<u8>) {
    out.extend_from_slice(UNITS);
    for band in raster.chunks(ROW_BYTES * BAND_ROWS) {
        let rows = (band.len() / ROW_BYTES) as u8;
        let inked = |col: &usize| band.iter().skip(*col).step_by(ROW_BYTES).any(|b| *b != 0);
        let Some(first) = (0..ROW_BYTES).find(inked) else {
            out.extend_from_slice(&[0x1b, b'J', rows]);
            continue;
        };
        let last = (0..ROW_BYTES).rev().find(inked).unwrap_or(first);
        let left = (first * 8) as u16;
        out.extend_from_slice(&[0x1d, b'L', left as u8, (left >> 8) as u8]);
        out.extend_from_slice(&[0x1d, b'v', b'0', 0, (last - first + 1) as u8, 0, rows, 0]);
        for row in band.chunks(ROW_BYTES) {
            out.extend_from_slice(&row[first..=last]);
        }
    }
}

/// Image en niveaux de gris, fond blanc sous la transparence (luminance ITU-R 601).
fn to_gray(bytes: &[u8]) -> Option<image::GrayImage> {
    let rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let mut gray = image::GrayImage::new(w, h);
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = p[3] as f32 / 255.0;
        let blend = |c: u8| c as f32 * a + 255.0 * (1.0 - a);
        let l = (blend(p[0]) * 299.0 + blend(p[1]) * 587.0 + blend(p[2]) * 114.0) / 1000.0;
        gray.put_pixel(x, y, image::Luma([l.round().clamp(0.0, 255.0) as u8]));
    }
    Some(gray)
}

/// Réduit l'image pour tenir dans max_w × max_h (proportions gardées).
fn fit(img: &image::GrayImage, max_w: u32, max_h: u32) -> image::GrayImage {
    let (w, h) = img.dimensions();
    let scale = (max_w as f64 / w as f64).min(max_h as f64 / h as f64);
    let nw = ((w as f64 * scale) as u32).max(1);
    let nh = ((h as f64 * scale) as u32).max(1);
    image::imageops::resize(img, nw, nh, image::imageops::FilterType::CatmullRom)
}

fn money(cents: i64) -> String {
    format!("{} €", crate::util::money_str(cents).replace('.', ","))
}

fn date_str(d: &DateTime) -> String {
    let p = d.to_paris();
    format!("{:02}/{:02}/{:04} {:02}:{:02}", p.day, p.month, p.year, p.hour, p.minute)
}

fn header(c: &mut Canvas, lines: &[String], logo: Option<&[u8]>) {
    if let Some(l) = logo {
        c.logo(l);
    }
    for (i, line) in lines.iter().enumerate() {
        if !line.trim().is_empty() {
            if i == 0 {
                c.text(line, F_ORG, 6);
            } else {
                c.text(line, F_SUB, 10);
            }
        }
    }
}

fn footer(c: &mut Canvas, sale_id: i64, date: &str, qty: i64, x: &TicketExtras) {
    c.separator();
    c.text(&format!("N° {sale_id:0>5} du {date}"), F_META, 8);
    let mut lines = x.footer.iter().filter(|l| !l.trim().is_empty());
    let first = lines.next().map(String::as_str).unwrap_or("Merci pour votre soutien");
    c.text(&format!("{qty}    {first}"), F_META, 8);
    for l in lines {
        c.text(l, F_META, 8);
    }
    if x.validity {
        c.text("ATTENTION - validité ticket/date en titre", F_ATT, 4);
    }
    if !x.partners.is_empty() {
        c.space(14);
        c.partners(&x.partners);
    }
}

#[allow(clippy::too_many_arguments)]
fn ticket_one_product(fonts: &Fonts, name: &str, qty: i64, unit: i64, line: i64, sale_id: i64, date: &str, lines: &[String], logo: Option<&[u8]>, x: &TicketExtras) -> Vec<u8> {
    let mut c = Canvas::new(fonts);
    header(&mut c, lines, logo);
    c.separator();
    c.space(8);
    c.text(&format!("{qty} {name}"), F_PROD, 10);
    c.text(&format!("{qty} x {} = {}", money(unit), money(line)), F_DET, 6);
    c.space(6);
    footer(&mut c, sale_id, date, qty, x);
    c.to_escpos()
}

fn ticket_global(fonts: &Fonts, t: &SaleTicket, date: &str, lines: &[String], logo: Option<&[u8]>, x: &TicketExtras) -> Vec<u8> {
    let mut c = Canvas::new(fonts);
    header(&mut c, lines, logo);
    c.separator();
    c.space(6);
    for it in &t.items {
        c.text(&format!("{} {}", it.quantity, it.name), F_ITEM, 4);
        c.text(&format!("{} x {} = {}", it.quantity, money(it.unit), money(it.line)), F_DET, 12);
    }
    c.separator();
    c.space(6);
    c.text(&format!("TOTAL : {}", money(t.total)), F_TOTAL, 6);
    c.space(6);
    let total_qty: i64 = t.items.iter().map(|i| i.quantity).sum();
    footer(&mut c, t.id, date, total_qty, x);
    c.to_escpos()
}

fn test_canvas<'f>(fonts: &'f Fonts, lines: &[String]) -> Canvas<'f> {
    let mut c = Canvas::new(fonts);
    for (i, line) in lines.iter().enumerate() {
        if i == 0 {
            c.text(line, F_ORG, 6);
        } else {
            c.text(line, F_SUB, 10);
        }
    }
    c.separator();
    c.space(8);
    c.text("Impression OK", F_PROD, 10);
    c.text(&date_str(&DateTime::now_utc()), F_DET, 6);
    c.space(6);
    c.separator();
    c.text("Imprimante prête à l'emploi", F_META, 6);
    c
}

/// Ticket de test (sans logo).
pub fn build_test_ticket(lines: &[String]) -> Result<Vec<u8>, String> {
    let fonts = Fonts::load()?;
    Ok(test_canvas(&fonts, lines).to_escpos())
}

/// "per-product" : un ticket par unité ; "item" : un ticket pour `product_id` ;
/// sinon un ticket simple (1 produit) ou un récapitulatif avec TOTAL.
pub fn build_sale_tickets(t: &SaleTicket, lines: &[String], mode: &str, logo: Option<&[u8]>, product_id: Option<i64>, x: &TicketExtras) -> Result<Vec<u8>, String> {
    let fonts = Fonts::load()?;
    let date = date_str(&t.created_at);
    let mut out = Vec::new();
    if mode == "item" && product_id.is_some() {
        if let Some(it) = t.items.iter().find(|i| i.product_id == product_id) {
            out.extend(ticket_one_product(&fonts, &it.name, 1, it.unit, it.unit, t.id, &date, lines, logo, x));
        }
    } else if mode == "per-product" {
        for it in &t.items {
            for _ in 0..it.quantity.max(0) {
                out.extend(ticket_one_product(&fonts, &it.name, 1, it.unit, it.unit, t.id, &date, lines, logo, x));
            }
        }
    } else if t.items.len() == 1 {
        let it = &t.items[0];
        out.extend(ticket_one_product(&fonts, &it.name, it.quantity, it.unit, it.line, t.id, &date, lines, logo, x));
    } else {
        out.extend(ticket_global(&fonts, t, &date, lines, logo, x));
    }
    Ok(out)
}

/// Rendu PNG d'un ticket (contrôle visuel : `TicketTwirling --render-test out.png`).
pub fn render_sample_png(path: &str, logo: Option<&[u8]>, partners: Vec<Vec<u8>>) -> Result<(), String> {
    let fonts = Fonts::load()?;
    let mut c = Canvas::new(&fonts);
    header(&mut c, &["Twirling Club Belfortain".into(), "Gala de Noël".into()], logo);
    c.separator();
    c.space(6);
    for (q, n, u) in [(2, "Crêpe sucre", 250), (1, "Café", 120)] {
        c.text(&format!("{q} {n}"), F_ITEM, 4);
        c.text(&format!("{q} x {} = {}", money(u), money(u * q)), F_DET, 12);
    }
    c.separator();
    c.space(6);
    c.text(&format!("TOTAL : {}", money(620)), F_TOTAL, 6);
    c.space(6);
    let x = TicketExtras { footer: vec!["Merci et à l'année prochaine !".into(), "Retrouvez-nous sur twirling-belfort.fr".into()], partners, validity: true };
    footer(&mut c, 42, "12/12/2026 17:16", 3, &x);
    let (h, px) = c.snapshot();
    image::save_buffer(path, &px, WIDTH as u32, h as u32, image::ExtendedColorType::L8).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Relit les commandes comme l'imprimante et reconstitue l'image du papier.
    fn decode(data: &[u8]) -> Vec<u8> {
        let (mut paper, mut left, mut i) = (Vec::new(), 0usize, 0usize);
        while i < data.len() {
            match (data[i], data[i + 1]) {
                (0x1b, b'@') => { left = 0; i += 2 }
                (0x1d, b'P') => { assert_eq!(&data[i + 2..i + 4], &[203, 203]); i += 4 }
                (0x1d, b'L') => { left = data[i + 2] as usize + 256 * data[i + 3] as usize; i += 4 }
                (0x1b, b'J') => { paper.resize(paper.len() + data[i + 2] as usize * ROW_BYTES, 0); i += 3 }
                (0x1d, b'V') => i += 4,
                (0x1d, b'v') => {
                    let w = data[i + 4] as usize + 256 * data[i + 5] as usize;
                    let h = data[i + 6] as usize + 256 * data[i + 7] as usize;
                    i += 8;
                    assert!(left % 8 == 0 && left / 8 + w <= ROW_BYTES, "bande hors du papier");
                    for _ in 0..h {
                        let start = paper.len() + left / 8;
                        paper.resize(paper.len() + ROW_BYTES, 0);
                        paper[start..start + w].copy_from_slice(&data[i..i + w]);
                        i += w;
                    }
                }
                other => panic!("commande inconnue : {other:?}"),
            }
        }
        paper
    }

    #[test]
    fn sans_les_blancs_le_ticket_reste_identique() {
        let fonts = Fonts::load().unwrap();
        let mut c = test_canvas(&fonts, &["Twirling Club Belfortain".into(), "Gala".into()]);
        c.space(300); // grand blanc
        c.text("Fin", F_TOTAL, 5);
        for x in [0, WIDTH as i64 - 1] {
            c.ink(x, 3, 1.0); // bords du papier
        }
        let data = c.to_escpos();
        let (h, px) = c.snapshot();
        let paper = decode(&data);
        assert_eq!(paper.len(), h * ROW_BYTES);
        for (i, p) in px.iter().enumerate() {
            let (x, y) = (i % WIDTH, i / WIDTH);
            assert_eq!(paper[y * ROW_BYTES + x / 8] & (0x80 >> (x % 8)) != 0, *p == 0, "point ({x}, {y})");
        }
        assert!(data.len() * 2 < h * ROW_BYTES, "{} octets", data.len());
    }

    #[test]
    fn image_vide_ou_pleine() {
        for fill in [0u8, 0xff] {
            let raster = vec![fill; ROW_BYTES * (BAND_ROWS * 2 + 5)];
            let mut out = Vec::new();
            encode_raster(&raster, &mut out);
            assert_eq!(decode(&out), raster);
        }
    }
}
