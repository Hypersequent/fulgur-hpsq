//! pdfmadness: paint of table rows and row groups, carried by the cells.
//!
//! Blitz lays a table out as a grid of cells; `<tr>`, `<thead>`, `<tbody>`
//! and `<tfoot>` get no box, so a background or a border set on them was
//! never drawn. This copies that paint onto each cell: the background when
//! the cell has none of its own, and, in the collapsed border model (the
//! only one where rows have borders), the row's and group's borders onto
//! the cell sides that lie on the row's edge.

use super::absolute_to_rgba;
use crate::blitz_adapter::Node;
use crate::draw_primitives::{BlockStyle, BorderStyleValue};
use crate::units::{F32Units, Pt};
use style::properties::ComputedValues;
use style::values::specified::box_::DisplayInside;

const TOP: usize = 0;
const RIGHT: usize = 1;
const BOTTOM: usize = 2;
const LEFT: usize = 3;

fn inside(node: &Node) -> Option<DisplayInside> {
    node.primary_styles().map(|s| s.clone_display().inside())
}

fn is_row(node: &Node) -> bool {
    inside(node) == Some(DisplayInside::TableRow)
}

fn is_group(node: &Node) -> bool {
    matches!(
        inside(node),
        Some(
            DisplayInside::TableRowGroup
                | DisplayInside::TableHeaderGroup
                | DisplayInside::TableFooterGroup
        )
    )
}

/// One border side of a row or group: width in pt, style, colour.
fn side(styles: &ComputedValues, which: usize) -> Option<(Pt, BorderStyleValue, [u8; 4])> {
    let current = styles.clone_color();
    let (width, line, color) = match which {
        TOP => (
            styles.clone_border_top_width(),
            styles.clone_border_top_style(),
            styles.clone_border_top_color(),
        ),
        RIGHT => (
            styles.clone_border_right_width(),
            styles.clone_border_right_style(),
            styles.clone_border_right_color(),
        ),
        BOTTOM => (
            styles.clone_border_bottom_width(),
            styles.clone_border_bottom_style(),
            styles.clone_border_bottom_color(),
        ),
        _ => (
            styles.clone_border_left_width(),
            styles.clone_border_left_style(),
            styles.clone_border_left_color(),
        ),
    };
    let line = super::border::map_border_style(line);
    let width = width.to_f32_px();
    if width <= 0.0 || line == BorderStyleValue::None {
        return None;
    }
    Some((
        width.as_px().in_pt(),
        line,
        absolute_to_rgba(color.resolve_to_absolute(&current)),
    ))
}

fn node_side(node: &Node, which: usize) -> Option<(Pt, BorderStyleValue, [u8; 4])> {
    node.primary_styles().and_then(|s| side(&s, which))
}

/// Element children of `parent` for which `keep` holds, in order.
fn children_where<'a>(parent: &'a Node, keep: fn(&Node) -> bool) -> Vec<&'a Node> {
    parent
        .children
        .iter()
        .map(|&id| parent.with(id))
        .filter(|n| keep(n))
        .collect()
}

/// The border a row shows on `which` (TOP or BOTTOM), its own or, at the
/// edge of its group, the group's.
fn row_edge(row: &Node, which: usize) -> Option<(Pt, BorderStyleValue, [u8; 4])> {
    if let Some(found) = node_side(row, which) {
        return Some(found);
    }
    let group = row.parent.map(|id| row.with(id)).filter(|g| is_group(g))?;
    let rows = children_where(group, is_row);
    let at_edge = match which {
        TOP => rows.first().map(|r| r.id) == Some(row.id),
        _ => rows.last().map(|r| r.id) == Some(row.id),
    };
    if at_edge { node_side(group, which) } else { None }
}

/// The row painted directly above `row`, across group boundaries.
fn row_above<'a>(row: &'a Node) -> Option<&'a Node> {
    let parent = row.with(row.parent?);
    let rows = children_where(parent, is_row);
    let index = rows.iter().position(|r| r.id == row.id)?;
    if index > 0 {
        return Some(rows[index - 1]);
    }
    if !is_group(parent) {
        return None;
    }
    let table = parent.with(parent.parent?);
    let groups = children_where(table, is_group);
    let at = groups.iter().position(|g| g.id == parent.id)?;
    groups[..at]
        .iter()
        .rev()
        .find_map(|g| children_where(g, is_row).last().copied())
}

fn set_side(style: &mut BlockStyle, which: usize, found: (Pt, BorderStyleValue, [u8; 4])) {
    let mut colors = style.border_side_colors.unwrap_or([style.border_color; 4]);
    colors[which] = found.2;
    style.border_side_colors = Some(colors);
    style.border_widths[which] = found.0;
    style.border_styles[which] = found.1;
}

pub(super) fn apply_to(style: &mut BlockStyle, cell: &Node) {
    if inside(cell) != Some(DisplayInside::TableCell) {
        return;
    }
    let Some(row) = cell.parent.map(|id| cell.with(id)).filter(|r| is_row(r)) else {
        return;
    };
    let group = row.parent.map(|id| row.with(id)).filter(|g| is_group(g));

    // Background: the cell's own wins, then the row's, then the group's.
    if style.background_color.is_none() && style.background_layers.is_empty() {
        for source in [Some(row), group].into_iter().flatten() {
            let Some(styles) = source.primary_styles() else {
                continue;
            };
            let rgba = absolute_to_rgba(
                styles
                    .clone_background_color()
                    .resolve_to_absolute(&styles.clone_color()),
            );
            if rgba[3] > 0 {
                style.background_color = Some(rgba);
                break;
            }
        }
    }

    // Rows and groups only have borders in the collapsed model.
    let collapsed = cell.primary_styles().is_some_and(|s| {
        s.clone_border_collapse() == style::computed_values::border_collapse::T::Collapse
    });
    if !collapsed {
        return;
    }
    let has = |style: &BlockStyle, which: usize| {
        style.border_widths[which] > Pt::ZERO && style.border_styles[which] != BorderStyleValue::None
    };

    if !has(style, BOTTOM) {
        if let Some(found) = row_edge(row, BOTTOM) {
            set_side(style, BOTTOM, found);
        }
    }
    // A top border that meets the bottom border of the row above is one
    // line in the collapsed model: the row above draws it.
    if !has(style, TOP) {
        let above_draws = row_above(row).is_some_and(|above| row_edge(above, BOTTOM).is_some());
        if !above_draws {
            if let Some(found) = row_edge(row, TOP) {
                set_side(style, TOP, found);
            }
        }
    }

    let cells = children_where(row, |n| inside(n) == Some(DisplayInside::TableCell));
    for (which, at_edge) in [
        (LEFT, cells.first().map(|c| c.id) == Some(cell.id)),
        (RIGHT, cells.last().map(|c| c.id) == Some(cell.id)),
    ] {
        if at_edge && !has(style, which) {
            let found = node_side(row, which).or_else(|| group.and_then(|g| node_side(g, which)));
            if let Some(found) = found {
                set_side(style, which, found);
            }
        }
    }
}
