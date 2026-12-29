use embedded_graphics::mono_font::MonoFont;
use embedded_graphics_unicodefonts::*;

#[derive(Clone, Copy)]
pub struct FontFamily {
    pub width: usize,
    pub height: usize,
    pub regular: &'static MonoFont<'static>,
    pub bold: Option<&'static MonoFont<'static>>,
    pub italic: Option<&'static MonoFont<'static>>,
}

const FONTS: &[FontFamily] = &[
    FontFamily {
        width: 10,
        height: 20,
        regular: &MONO_10X20,
        bold: None,
        italic: None,
    },
    FontFamily {
        width: 9,
        height: 18,
        regular: &MONO_9X18,
        bold: Some(&MONO_9X18_BOLD),
        italic: None,
    },
    FontFamily {
        width: 9,
        height: 15,
        regular: &MONO_9X15,
        bold: Some(&MONO_9X15_BOLD),
        italic: None,
    },
    FontFamily {
        width: 8,
        height: 13,
        regular: &MONO_8X13,
        bold: Some(&MONO_8X13_BOLD),
        italic: Some(&MONO_8X13_ITALIC),
    },
    FontFamily {
        width: 7,
        height: 14,
        regular: &MONO_7X14,
        bold: Some(&MONO_7X14_BOLD),
        italic: None,
    },
    FontFamily {
        width: 7,
        height: 13,
        regular: &MONO_7X13,
        bold: Some(&MONO_7X13_BOLD),
        italic: Some(&MONO_7X13_ITALIC),
    },
    FontFamily {
        width: 6,
        height: 13,
        regular: &MONO_6X13,
        bold: Some(&MONO_6X13_BOLD),
        italic: Some(&MONO_6X13_ITALIC),
    },
    FontFamily {
        width: 6,
        height: 12,
        regular: &MONO_6X12,
        bold: None,
        italic: None,
    },
    FontFamily {
        width: 6,
        height: 10,
        regular: &MONO_6X10,
        bold: None,
        italic: None,
    },
    FontFamily {
        width: 6,
        height: 9,
        regular: &MONO_6X9,
        bold: None,
        italic: None,
    },
    FontFamily {
        width: 5,
        height: 8,
        regular: &MONO_5X8,
        bold: None,
        italic: None,
    },
    FontFamily {
        width: 5,
        height: 7,
        regular: &MONO_5X7,
        bold: None,
        italic: None,
    },
    FontFamily {
        width: 4,
        height: 6,
        regular: &MONO_4X6,
        bold: None,
        italic: None,
    },
];

pub const fn font_lookup(w: usize, h: usize) -> Option<FontFamily> {
    let mut i = 0;
    while i < FONTS.len() {
        if FONTS[i].width <= w && FONTS[i].height <= h {
            return Some(FONTS[i]);
        }
        i += 1;
    }
    None
}
