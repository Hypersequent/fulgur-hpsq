//! border-color, border-radius, border-style extraction.
//!
//! border_radii basis is CSS px (Stylo length-percentage operates in CSS px),
//! converted to pt via `.as_px().in_pt()` before storage. See coordinate-system.md.

use super::{StyleContext, absolute_to_rgba};
use crate::draw_primitives::{BlockStyle, BorderStyleValue};
use crate::units::F32Units;

pub(super) fn apply_to(style: &mut BlockStyle, ctx: &StyleContext<'_>) {
    // Border colors: one per side. `border_color` keeps the top color for
    // callers that only know a single color.
    let bc = ctx.styles.clone_border_top_color();
    style.border_color = absolute_to_rgba(bc.resolve_to_absolute(ctx.current_color));
    style.border_side_colors = Some([
        style.border_color,
        absolute_to_rgba(
            ctx.styles
                .clone_border_right_color()
                .resolve_to_absolute(ctx.current_color),
        ),
        absolute_to_rgba(
            ctx.styles
                .clone_border_bottom_color()
                .resolve_to_absolute(ctx.current_color),
        ),
        absolute_to_rgba(
            ctx.styles
                .clone_border_left_color()
                .resolve_to_absolute(ctx.current_color),
        ),
    ]);

    // Border radii. Stylo evaluates length-percentage values in CSS px
    // space, so we feed it the CSS-px border-box basis and convert the
    // returned radius to pt. border_radii is consumed downstream alongside
    // pt-space widths/heights (see `compute_padding_box_inner_radii`).
    let width = ctx.layout.size.width;
    let height = ctx.layout.size.height;

    let tl = ctx.styles.clone_border_top_left_radius();
    let tr = ctx.styles.clone_border_top_right_radius();
    let br = ctx.styles.clone_border_bottom_right_radius();
    let bl = ctx.styles.clone_border_bottom_left_radius();

    style.border_radii = [
        [
            resolve_radius(&tl.0.width, width),
            resolve_radius(&tl.0.height, height),
        ],
        [
            resolve_radius(&tr.0.width, width),
            resolve_radius(&tr.0.height, height),
        ],
        [
            resolve_radius(&br.0.width, width),
            resolve_radius(&br.0.height, height),
        ],
        [
            resolve_radius(&bl.0.width, width),
            resolve_radius(&bl.0.height, height),
        ],
    ];

    clamp_radii(&mut style.border_radii, width, height);

    style.border_styles = [
        map_border_style(ctx.styles.clone_border_top_style()),
        map_border_style(ctx.styles.clone_border_right_style()),
        map_border_style(ctx.styles.clone_border_bottom_style()),
        map_border_style(ctx.styles.clone_border_left_style()),
    ];
}

/// Make radii finite and apply the overlap rule of CSS Backgrounds 3 §5.5:
/// when adjacent radii exceed the box, all of them are scaled down together.
/// Without this `border-radius: calc(infinity * 1px)` (Tailwind's
/// `rounded-full`) and `9999px` on a small box produce no usable curve.
/// `width` / `height` are the border box in CSS px; radii are in pt.
fn clamp_radii(radii: &mut [[crate::units::Pt; 2]; 4], width: f32, height: f32) {
    let w = width.as_px().in_pt().to_f32().max(0.0);
    let h = height.as_px().in_pt().to_f32().max(0.0);
    let mut r = radii.map(|[rx, ry]| [rx.to_f32(), ry.to_f32()]);
    // One cap for both axes: the overlap rule below then scales a huge
    // radius to half the shorter side on both axes (a pill, not an ellipse).
    let cap = w.max(h) * 2.0;
    for corner in r.iter_mut() {
        for value in corner.iter_mut() {
            if value.is_nan() || *value < 0.0 {
                *value = 0.0;
            } else if !value.is_finite() || *value > cap {
                *value = cap;
            }
        }
    }
    // Order: top-left, top-right, bottom-right, bottom-left.
    let sums = [
        (r[0][0] + r[1][0], w), // top
        (r[3][0] + r[2][0], w), // bottom
        (r[0][1] + r[3][1], h), // left
        (r[1][1] + r[2][1], h), // right
    ];
    let mut factor = 1.0_f32;
    for (sum, side) in sums {
        if sum > side && sum > 0.0 {
            factor = factor.min(side / sum);
        }
    }
    *radii = r.map(|[rx, ry]| [(rx * factor).as_pt(), (ry * factor).as_pt()]);
}

/// Resolve one border-radius corner component to PDF pt. Stylo resolves the
/// length-percentage in CSS px (`Length::px()` -> f32 CSS px); `F32Units`
/// (`f32 -> Px`) then `.in_pt()` converts to `Pt`. Byte-neutral.
fn resolve_radius(
    r: &style::values::computed::length_percentage::NonNegativeLengthPercentage,
    basis: f32,
) -> crate::units::Pt {
    let radius_css_px: f32 =
        r.0.resolve(style::values::computed::Length::new(basis))
            .px();
    radius_css_px.as_px().in_pt()
}

pub(super) fn map_border_style(bs: style::values::specified::BorderStyle) -> BorderStyleValue {
    use style::values::specified::BorderStyle as BS;
    match bs {
        BS::None | BS::Hidden => BorderStyleValue::None,
        BS::Dashed => BorderStyleValue::Dashed,
        BS::Dotted => BorderStyleValue::Dotted,
        BS::Double => BorderStyleValue::Double,
        BS::Groove => BorderStyleValue::Groove,
        BS::Ridge => BorderStyleValue::Ridge,
        BS::Inset => BorderStyleValue::Inset,
        BS::Outset => BorderStyleValue::Outset,
        BS::Solid => BorderStyleValue::Solid,
    }
}

#[cfg(test)]
mod tests {
    use super::{map_border_style, resolve_radius};
    use crate::draw_primitives::BorderStyleValue;
    use style::values::computed::{Length, LengthPercentage, Percentage};
    use style::values::generics::NonNegative;
    use style::values::specified::BorderStyle as BS;

    #[test]
    fn resolve_radius_absolute_via_in_pt() {
        // An absolute 8 CSS px radius converts to 8 * 0.75 = 6 pt, and the
        // basis is irrelevant for an absolute length (pass a nonzero basis to
        // prove it is ignored).
        let r = NonNegative(LengthPercentage::new_length(Length::new(8.0)));
        assert_eq!(resolve_radius(&r, 200.0).to_f32(), 6.0);
    }

    #[test]
    fn resolve_radius_percentage_of_basis_to_pt() {
        // 50% of a 100 CSS px basis is 50 CSS px, which converts to
        // 50 * 0.75 = 37.5 pt.
        let r = NonNegative(LengthPercentage::new_percent(Percentage(0.5)));
        assert_eq!(resolve_radius(&r, 100.0).to_f32(), 37.5);
    }

    #[test]
    fn none_and_hidden_collapse_to_none() {
        assert_eq!(map_border_style(BS::None), BorderStyleValue::None);
        assert_eq!(map_border_style(BS::Hidden), BorderStyleValue::None);
    }

    #[test]
    fn dashed_dotted_double() {
        assert_eq!(map_border_style(BS::Dashed), BorderStyleValue::Dashed);
        assert_eq!(map_border_style(BS::Dotted), BorderStyleValue::Dotted);
        assert_eq!(map_border_style(BS::Double), BorderStyleValue::Double);
    }

    #[test]
    fn groove_ridge_inset_outset() {
        assert_eq!(map_border_style(BS::Groove), BorderStyleValue::Groove);
        assert_eq!(map_border_style(BS::Ridge), BorderStyleValue::Ridge);
        assert_eq!(map_border_style(BS::Inset), BorderStyleValue::Inset);
        assert_eq!(map_border_style(BS::Outset), BorderStyleValue::Outset);
    }

    #[test]
    fn solid() {
        assert_eq!(map_border_style(BS::Solid), BorderStyleValue::Solid);
    }
}
