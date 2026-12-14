//! Tickets pour imprimante thermique 80 mm (EPSON TM-T20III).
//!
//! Chaque ticket est dessiné comme une image (police Arial + logo, comme à
//! l'aperçu), puis envoyé en raster ESC/POS (GS v 0), suivi d'une coupe.
//! Les polices sont chargées à la demande puis libérées : rien ne reste en
//! mémoire entre deux impressions.

use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};

use crate::util::DateTime;

const WIDTH: usize = 576; // largeur imprimable de la TM-T20III en 80 mm
const MARGIN: usize = 8;
const INIT: &[u8] = b"\x1b@";
const CUT: &[u8] = b"\x1dV\x42\x00"; // coupe partielle avec avance papier

pub struct TicketItem {
    pub product_id: Option<i64>,
    pub name: String,
    pub quantity: i64,
    pub unit: i64,
    pub line: i64,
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
        let Ok(img) = image::load_from_memory(bytes) else { return };
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        if w == 0 || h == 0 {
            return;
        }
        // Fond blanc sous la transparence, puis niveaux de gris (luminance ITU-R 601).
        let mut gray = image::GrayImage::new(w, h);
        for (x, y, p) in rgba.enumerate_pixels() {
            let a = p[3] as f32 / 255.0;
            let blend = |c: u8| c as f32 * a + 255.0 * (1.0 - a);
            let l = (blend(p[0]) * 299.0 + blend(p[1]) * 587.0 + blend(p[2]) * 114.0) / 1000.0;
            gray.put_pixel(x, y, image::Luma([l.round().clamp(0.0, 255.0) as u8]));
        }
        let target = 110u32; // logo discret
        let th = ((h as f64 * target as f64 / w as f64) as u32).max(1);
        let small = image::imageops::resize(&gray, target, th, image::imageops::FilterType::CatmullRom);
        let left = (WIDTH - target as usize) / 2;
        self.ensure_rows(self.y + th as usize);
        for (x, y, p) in small.enumerate_pixels() {
            let idx = (self.y + y as usize) * WIDTH + left + x as usize;
            self.px[idx] = p[0];
        }
        self.y += th as usize + 14;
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

    /// Image noir et blanc (seuil 128) en raster ESC/POS + coupe.
    fn to_escpos(&mut self) -> Vec<u8> {
        let h = self.y + MARGIN;
        self.ensure_rows(h);
        let bytes_per_row = WIDTH.div_ceil(8);
        let mut out = Vec::with_capacity(16 + bytes_per_row * h);
        out.extend_from_slice(INIT);
        out.extend_from_slice(b"\x1dv0");
        out.extend_from_slice(&[0, (bytes_per_row & 0xff) as u8, (bytes_per_row >> 8) as u8, (h & 0xff) as u8, (h >> 8) as u8]);
        for yy in 0..h {
            let row = &self.px[yy * WIDTH..(yy + 1) * WIDTH];
            for bx in 0..bytes_per_row {
                let mut byte = 0u8;
                for bit in 0..8 {
                    let xx = bx * 8 + bit;
                    if xx < WIDTH && row[xx] < 128 {
                        byte |= 0x80 >> bit;
                    }
                }
                out.push(byte);
            }
        }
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

fn footer(c: &mut Canvas, sale_id: i64, date: &str, qty: i64) {
    c.separator();
    c.text(&format!("N° {sale_id:0>5} du {date}"), F_META, 8);
    c.text(&format!("{qty}    Merci pour votre soutien"), F_META, 8);
    c.text("ATTENTION - validité ticket/date en titre", F_ATT, 4);
}

#[allow(clippy::too_many_arguments)]
fn ticket_one_product(fonts: &Fonts, name: &str, qty: i64, unit: i64, line: i64, sale_id: i64, date: &str, lines: &[String], logo: Option<&[u8]>) -> Vec<u8> {
    let mut c = Canvas::new(fonts);
    header(&mut c, lines, logo);
    c.separator();
    c.space(8);
    c.text(&format!("{qty} {name}"), F_PROD, 10);
    c.text(&format!("{qty} x {} = {}", money(unit), money(line)), F_DET, 6);
    c.space(6);
    footer(&mut c, sale_id, date, qty);
    c.to_escpos()
}

fn ticket_global(fonts: &Fonts, t: &SaleTicket, date: &str, lines: &[String], logo: Option<&[u8]>) -> Vec<u8> {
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
    footer(&mut c, t.id, date, total_qty);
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
pub fn build_sale_tickets(t: &SaleTicket, lines: &[String], mode: &str, logo: Option<&[u8]>, product_id: Option<i64>) -> Result<Vec<u8>, String> {
    let fonts = Fonts::load()?;
    let date = date_str(&t.created_at);
    let mut out = Vec::new();
    if mode == "item" && product_id.is_some() {
        if let Some(it) = t.items.iter().find(|i| i.product_id == product_id) {
            out.extend(ticket_one_product(&fonts, &it.name, 1, it.unit, it.unit, t.id, &date, lines, logo));
        }
    } else if mode == "per-product" {
        for it in &t.items {
            for _ in 0..it.quantity.max(0) {
                out.extend(ticket_one_product(&fonts, &it.name, 1, it.unit, it.unit, t.id, &date, lines, logo));
            }
        }
    } else if t.items.len() == 1 {
        let it = &t.items[0];
        out.extend(ticket_one_product(&fonts, &it.name, it.quantity, it.unit, it.line, t.id, &date, lines, logo));
    } else {
        out.extend(ticket_global(&fonts, t, &date, lines, logo));
    }
    Ok(out)
}

/// Rendu PNG d'un ticket (contrôle visuel : `TicketTwirling --render-test out.png`).
pub fn render_sample_png(path: &str, logo: Option<&[u8]>) -> Result<(), String> {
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
    footer(&mut c, 42, "12/12/2026 17:16", 3);
    let (h, px) = c.snapshot();
    image::save_buffer(path, &px, WIDTH as u32, h as u32, image::ExtendedColorType::L8).map_err(|e| e.to_string())
}
