// ============================================================================
// AMoonOS - Display Driver
// ============================================================================
// Supports two boot paths:
//   BIOS path  → VGA text mode at 0xB8000 (80×25)
//   UEFI path  → GOP linear framebuffer, info written by loader at 0x04E0
// ============================================================================

use font8x8::legacy::BASIC_LEGACY;

// ── BIOS / VGA text mode constants ──────────────────────────────────────────
const VGA_BUFFER_ADDR: usize = 0xB8000;
const VGA_WIDTH:  usize = 80;
const VGA_HEIGHT: usize = 25;

// ── UEFI GOP info layout (written by uefi_loader before ExitBootServices) ───
// 0x04E0  u64  framebuffer physical base  (0 = no GOP / BIOS path)
// 0x04E8  u32  horizontal_resolution
// 0x04EC  u32  vertical_resolution
// 0x04F0  u32  pixels_per_scan_line (stride)
// 0x04F4  u32  pixel_format  (0 = RGB, 1 = BGR)

// ── Character cell for GOP mode ─────────────────────────────────────────────
// 16×16: each 8×8 font glyph drawn 2×2 pixels per font pixel.
// 80 cols × 16 px = 1280 px wide; 25 rows × 16 px = 400 px tall.
const CHAR_W: usize = 16;
const CHAR_H: usize = 16;

// ── EGA/VGA 16-colour palette (R, G, B) ─────────────────────────────────────
const VGA_PALETTE: [(u8, u8, u8); 16] = [
    (0x00, 0x00, 0x00), // 0  Black
    (0x00, 0x00, 0xAA), // 1  Blue
    (0x00, 0xAA, 0x00), // 2  Green
    (0x00, 0xAA, 0xAA), // 3  Cyan
    (0xAA, 0x00, 0x00), // 4  Red
    (0xAA, 0x00, 0xAA), // 5  Magenta
    (0xAA, 0x55, 0x00), // 6  Brown
    (0xAA, 0xAA, 0xAA), // 7  LightGray
    (0x55, 0x55, 0x55), // 8  DarkGray
    (0x55, 0x55, 0xFF), // 9  LightBlue
    (0x55, 0xFF, 0x55), // 10 LightGreen
    (0x55, 0xFF, 0xFF), // 11 LightCyan
    (0xFF, 0x55, 0x55), // 12 LightRed
    (0xFF, 0x55, 0xFF), // 13 Pink
    (0xFF, 0xFF, 0x55), // 14 Yellow
    (0xFF, 0xFF, 0xFF), // 15 White
];

// ── Color types (public API unchanged) ──────────────────────────────────────

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
#[repr(u8)]
pub enum Color {
    Black        = 0,
    Blue         = 1,
    Green        = 2,
    Cyan         = 3,
    Red          = 4,
    Magenta      = 5,
    Brown        = 6,
    LightGray    = 7,
    DarkGray     = 8,
    LightBlue    = 9,
    LightGreen   = 10,
    LightCyan    = 11,
    LightRed     = 12,
    Pink         = 13,
    Yellow       = 14,
    White        = 15,
}

#[derive(Debug, Clone, Copy)]
pub struct ColorCode(pub u8);

impl ColorCode {
    pub const fn new(foreground: Color, background: Color) -> ColorCode {
        ColorCode((background as u8) << 4 | (foreground as u8))
    }
}

// ── Vga struct ───────────────────────────────────────────────────────────────

pub struct Vga {
    col:   usize,
    row:   usize,
    cols:  usize,
    rows:  usize,
    color: ColorCode,

    // UEFI GOP mode (fb != null)
    fb:        *mut u32, // linear framebuffer (u32 pixels)
    fb_stride: usize,    // pixels per scan line
    fb_width:  usize,    // total pixel width  (for bounds check)
    fb_height: usize,    // total pixel height (for bounds check)
    fb_bgr:    bool,     // true → BGR byte order, false → RGB

    // BIOS VGA text mode (fb == null)
    vga_buf: *mut u8,
}

impl Vga {
    pub fn new() -> Self {
        let fb_base = unsafe { *(0x04E0 as *const u64) };

        if fb_base > 0x0010_0000 {
            // UEFI GOP path
            let fb_width  = unsafe { *(0x04E8 as *const u32) } as usize;
            let fb_height = unsafe { *(0x04EC as *const u32) } as usize;
            let fb_stride = unsafe { *(0x04F0 as *const u32) } as usize;
            let pf        = unsafe { *(0x04F4 as *const u32) };
            Vga {
                col: 0, row: 0,
                cols: (fb_width / CHAR_W).max(1),
                rows: (fb_height / CHAR_H).max(1),
                color: ColorCode::new(Color::LightGray, Color::Black),
                fb:        fb_base as *mut u32,
                fb_stride, fb_width, fb_height,
                fb_bgr:    pf == 1,
                vga_buf:   core::ptr::null_mut(),
            }
        } else {
            // BIOS VGA text mode path
            Vga {
                col: 0, row: 0,
                cols: VGA_WIDTH,
                rows: VGA_HEIGHT,
                color: ColorCode::new(Color::LightGray, Color::Black),
                fb:        core::ptr::null_mut(),
                fb_stride: 0, fb_width: 0, fb_height: 0, fb_bgr: false,
                vga_buf:   VGA_BUFFER_ADDR as *mut u8,
            }
        }
    }

    pub fn set_color(&mut self, color: ColorCode) { self.color = color; }

    pub fn get_pos(&self) -> (usize, usize) { (self.col, self.row) }

    pub fn text_size(&self) -> (usize, usize) { (self.cols, self.rows) }

    pub fn pixel_size(&self) -> (usize, usize) {
        if self.fb.is_null() {
            (VGA_WIDTH * 8, VGA_HEIGHT * 16)
        } else {
            (self.fb_width, self.fb_height)
        }
    }

    pub fn is_gop(&self) -> bool { !self.fb.is_null() }

    pub fn set_pos(&mut self, col: usize, row: usize) {
        self.col = col.min(self.cols - 1);
        self.row = row.min(self.rows - 1);
    }

    pub fn clear(&mut self) {
        if self.fb.is_null() {
            let blank = ColorCode::new(Color::LightGray, Color::Black);
            for row in 0..VGA_HEIGHT {
                for col in 0..VGA_WIDTH {
                    let off = (row * VGA_WIDTH + col) * 2;
                    unsafe {
                        *self.vga_buf.add(off)     = b' ';
                        *self.vga_buf.add(off + 1) = blank.0;
                    }
                }
            }
        } else {
            let bg = self.palette_pixel(0); // always clear to black
            for y in 0..self.fb_height {
                for x in 0..self.fb_width {
                    unsafe { *self.fb.add(y * self.fb_stride + x) = bg; }
                }
            }
        }
        self.col = 0;
        self.row = 0;
    }

    pub fn write_at(&mut self, col: usize, row: usize, ch: u8) {
        if col >= self.cols || row >= self.rows { return; }
        if self.fb.is_null() {
            let off = (row * VGA_WIDTH + col) * 2;
            unsafe {
                *self.vga_buf.add(off)     = ch;
                *self.vga_buf.add(off + 1) = self.color.0;
            }
        } else {
            let sc = self.col; let sr = self.row;
            self.col = col; self.row = row;
            self.render_gop_char(ch);
            self.col = sc; self.row = sr;
        }
    }

    pub fn write_string_at(&mut self, col: usize, row: usize, s: &str) {
        let sc = self.col; let sr = self.row;
        self.col = col; self.row = row;
        self.write_string(s);
        self.col = sc; self.row = sr;
    }

    pub fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, ch: u8) {
        for row in y..y + h {
            for col in x..x + w {
                self.write_at(col, row, ch);
            }
        }
    }

    pub fn hline(&mut self, x: usize, y: usize, len: usize, ch: u8) {
        for i in 0..len {
            self.write_at(x + i, y, ch);
        }
    }

    pub fn write_byte(&mut self, byte: u8) {
        match byte {
            b'\n'  => self.newline(),
            b'\r'  => { self.col = 0; }
            0x08   => { if self.col > 0 { self.col -= 1; } }
            b'\t'  => {
                let target = (self.col + 4) & !3;
                while self.col < target && self.col < self.cols {
                    self.put_char(b' ');
                }
            }
            byte   => self.put_char(byte),
        }
    }

    pub fn write_string(&mut self, s: &str) {
        for byte in s.bytes() {
            match byte {
                0x20..=0x7E | b'\n' | b'\r' | b'\t' => self.write_byte(byte),
                _ => self.write_byte(0xFE),
            }
        }
    }

    // ── Private helpers ──────────────────────────────────────────────────────

    fn put_char(&mut self, byte: u8) {
        if self.col >= self.cols { self.newline(); }
        if self.fb.is_null() {
            let off = (self.row * VGA_WIDTH + self.col) * 2;
            unsafe {
                *self.vga_buf.add(off)     = byte;
                *self.vga_buf.add(off + 1) = self.color.0;
            }
        } else {
            self.render_gop_char(byte);
        }
        self.col += 1;
    }

    fn newline(&mut self) {
        self.col = 0;
        self.row += 1;
        if self.row >= self.rows {
            self.scroll();
            self.row = self.rows - 1;
        }
    }

    fn scroll(&mut self) {
        if self.fb.is_null() {
            for row in 1..VGA_HEIGHT {
                for col in 0..VGA_WIDTH {
                    let src = (row * VGA_WIDTH + col) * 2;
                    let dst = ((row - 1) * VGA_WIDTH + col) * 2;
                    unsafe {
                        *self.vga_buf.add(dst)     = *self.vga_buf.add(src);
                        *self.vga_buf.add(dst + 1) = *self.vga_buf.add(src + 1);
                    }
                }
            }
            let blank = ColorCode::new(Color::LightGray, Color::Black);
            let last = VGA_HEIGHT - 1;
            for col in 0..VGA_WIDTH {
                let off = (last * VGA_WIDTH + col) * 2;
                unsafe {
                    *self.vga_buf.add(off)     = b' ';
                    *self.vga_buf.add(off + 1) = blank.0;
                }
            }
        } else {
            // Move pixel rows up by one character height
            let row_px = CHAR_H * self.fb_stride;
            let total  = self.rows * row_px;
            unsafe {
                core::ptr::copy(
                    self.fb.add(row_px) as *const u32,
                    self.fb,
                    total - row_px,
                );
            }
            // Clear last text row
            let bg    = self.palette_pixel(0);
            let start = (self.rows - 1) * row_px;
            for i in 0..row_px {
                unsafe { *self.fb.add(start + i) = bg; }
            }
        }
    }

    /// Render one glyph at (self.col, self.row) using GOP framebuffer.
    /// Each font pixel is drawn as a 2×2 block → 16×16 px per character cell.
    /// Does NOT advance the cursor.
    fn render_gop_char(&mut self, byte: u8) {
        let idx   = (byte as usize).min(127);
        let glyph = BASIC_LEGACY[idx];
        let fg    = self.palette_pixel(self.color.0 & 0x0F);
        let bg    = self.palette_pixel((self.color.0 >> 4) & 0x0F);
        let px    = self.col * CHAR_W;  // 16 px per col
        let py    = self.row * CHAR_H;  // 16 px per row

        for font_row in 0..8usize {
            let bits = glyph[font_row];
            for font_col in 0..8usize {
                // font8x8 legacy stores the leftmost pixel in bit 0.
                let pixel = if bits & (1 << font_col) != 0 { fg } else { bg };
                // Draw as 2×2 block
                for dy in 0..2usize {
                    let y = py + font_row * 2 + dy;
                    if y >= self.fb_height { continue; }
                    for dx in 0..2usize {
                        let x = px + font_col * 2 + dx;
                        if x >= self.fb_width { continue; }
                        unsafe { *self.fb.add(y * self.fb_stride + x) = pixel; }
                    }
                }
            }
        }
    }

    /// Convert a 4-bit VGA palette index to a 32-bit pixel value.
    fn palette_pixel(&self, idx: u8) -> u32 {
        let (r, g, b) = VGA_PALETTE[idx as usize & 0xF];
        if self.fb_bgr {
            // BGR (pixel_format=1): memory bytes are B,G,R,0
            // As LE u32: 0x00RRGGBB
            ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
        } else {
            // RGB (pixel_format=0): memory bytes are R,G,B,0
            // As LE u32: 0x00BBGGRR
            ((b as u32) << 16) | ((g as u32) << 8) | (r as u32)
        }
    }
}

impl core::fmt::Write for Vga {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.write_string(s);
        Ok(())
    }
}
