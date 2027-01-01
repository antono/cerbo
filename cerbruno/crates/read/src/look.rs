//! The look of a rendered text: that of the old app's preview, in the colours
//! of the theme.

use cerbruno_shell::Colors;
use rune::{Color, TextStyle};
use rune_kit::syntax::Syntax;
use rune_kit::{Kit, MarkdownStyle};

/// The size of the letters of an open page, and of a text inside something
/// else, such as an answer of the agent.
pub const PAGE: f32 = 16.8;
pub const SMALL: f32 = 15.0;

pub struct Look {
    pub style: MarkdownStyle,
    pub broken: Color,
    pub muted: Color,
    pub link: Color,
    pub text: Color,
}

/// Behind code: the old app has its own colour for it in the dark theme.
fn code_fill(k: &Kit) -> Color {
    match k.dark {
        true => Color::srgb(0x2d3748),
        false => k.ext::<Colors>().accent,
    }
}

pub fn look(k: &Kit, body: f32) -> Look {
    let c = k.ext::<Colors>();
    // The old app gives all sizes in units of 16 for a body of 16.8.
    let rem = |n: f32| n * body / 1.05;
    let font = |size: f32, weight: f32, line: f32| TextStyle {
        size: rem(size),
        line_height: rem(size) * line,
        weight,
        ..k.ty.body
    };
    let code = TextStyle {
        size: rem(0.875),
        line_height: rem(0.875) * 1.6,
        ..k.ty.mono
    };
    let fill = code_fill(k);
    let code_text = match k.dark {
        true => Color::srgb(0x93c5fd),
        false => c.link,
    };
    let box_size = 1.1 * body;
    let mut style = MarkdownStyle::from_kit(k)
        .body_font(font(1.05, 400.0, 1.7))
        .heading_font(1, font(2.25, 800.0, 1.2))
        .heading_font(2, font(1.75, 700.0, 1.3))
        .heading_font(3, font(1.375, 600.0, 1.4))
        .heading_font(4, font(1.15, 600.0, 1.4))
        .heading_font(5, font(1.05, 600.0, 1.4))
        .heading_font(6, font(1.05, 600.0, 1.4))
        .heading_margin(1, rem(1.5), rem(1.5))
        .heading_margin(2, rem(2.5), rem(1.25))
        .heading_margin(3, rem(2.0), rem(1.0))
        .heading_rule(1, k.c.border_base, rem(0.5))
        .paragraph_margin(0.0, rem(1.25))
        .code_margin(0.0, rem(1.25))
        .list(rem(1.5), rem(0.5))
        .link(c.link)
        .link_underline(Color::TRANSPARENT)
        .quote(c.link, 4.0, rem(1.5), k.c.text_base)
        .rule(k.c.border_base)
        .inline_code_bg(fill)
        .inline_code_text(code_text)
        .inline_code_font(0.9, 400.0)
        .code_block(fill, k.c.border_base)
        .code_block_font(code)
        .code_block_padding(rem(1.25), rem(1.25))
        .task_checkbox(
            box_size,
            3.0,
            0.0,
            None,
            k.c.bg_contrast,
            k.c.text_contrast,
            Color::TRANSPARENT,
            k.c.text_faint,
        )
        .table(k.c.border_base, c.sidebar)
        .table_outline(Some(k.c.border_base))
        .table_column_rules(Some(k.c.border_base))
        .table_font(font(0.9375, 400.0, 1.6))
        .table_header_text(k.c.text_muted)
        .table_header_weight(700.0)
        .table_cell_padding(rem(1.0), rem(0.75))
        .table_margin(0.0, rem(1.25))
        .table_fade(rem(1.25))
        .diagram(c.accent, k.c.border_base, k.c.text_muted)
        .diagram_surface(c.editor, k.c.border_base, c.sidebar);
    for (syntax, light, dark) in SYNTAX {
        let color = if k.dark { dark } else { light };
        style = style.syntax(syntax, Color::srgb(color));
    }
    Look {
        style,
        broken: match k.dark {
            true => Color::srgb(0xf87171),
            false => Color::srgb(0xdc2626),
        },
        muted: k.c.text_muted,
        link: c.link,
        text: k.c.text_base,
    }
}

/// The colours of code, those of Write mode: in the light and the dark theme.
const SYNTAX: [(Syntax, u32, u32); 7] = [
    (Syntax::Keyword, 0x7c4dff, 0xc792ea),
    (Syntax::String, 0x91b859, 0xc3e88d),
    (Syntax::Number, 0xf76d47, 0xf78c6c),
    (Syntax::Function, 0x6182b8, 0x82aaff),
    (Syntax::Type, 0xb17d00, 0xffcb6b),
    (Syntax::Property, 0xe53935, 0xf07178),
    (Syntax::Operator, 0x39adb5, 0x89ddff),
];
