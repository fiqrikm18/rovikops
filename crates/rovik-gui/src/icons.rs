//! Painter-drawn line icons on a 16 px reference grid.
//!
//! Icons are vector primitives drawn with [`egui::Painter`] at a 1.5 px
//! stroke width. No icon font, emoji glyph, or external image is used, so
//! every icon inherits the caller's color and stays crisp at 16, 20, and
//! 24 px.

use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke};

use crate::design::dim;

/// Reference coordinate space for all icon geometry.
pub(crate) const REFERENCE_SIZE: f32 = 16.0;

/// A line icon available in the Rovik chrome.
///
/// The catalog is the full icon set from the design spec; tests cover every
/// variant even when the current chrome does not construct a given glyph yet.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Icon {
    /// Project / folder.
    Project,
    /// Terminal prompt.
    Terminal,
    /// Remote host or server.
    Host,
    /// Expand / navigate forward chevron.
    ChevronRight,
    /// Expanded chevron.
    ChevronDown,
    /// Add tab or item.
    Plus,
    /// Dismiss or close.
    Close,
    /// Settings gear.
    Settings,
    /// Vault or credentials.
    Lock,
    /// Search field.
    Search,
    /// Split panes.
    Split,
    /// Copy to clipboard.
    Copy,
    /// Reload configuration.
    Reload,
    /// Toggle left tool window.
    PanelLeft,
    /// Toggle right tool window.
    PanelRight,
    /// Hide a tool window.
    Hide,
    /// Minimize window.
    Minimize,
    /// Maximize window.
    Maximize,
    /// Restore window from maximized.
    Restore,
    /// Status dot.
    Dot,
    /// Loading indicator.
    Spinner,
    /// Warning or error.
    Alert,
}

impl Icon {
    /// Every icon variant, used by geometry tests.
    #[cfg(test)]
    pub(crate) const ALL: [Self; 22] = [
        Self::Project,
        Self::Terminal,
        Self::Host,
        Self::ChevronRight,
        Self::ChevronDown,
        Self::Plus,
        Self::Close,
        Self::Settings,
        Self::Lock,
        Self::Search,
        Self::Split,
        Self::Copy,
        Self::Reload,
        Self::PanelLeft,
        Self::PanelRight,
        Self::Hide,
        Self::Minimize,
        Self::Maximize,
        Self::Restore,
        Self::Dot,
        Self::Spinner,
        Self::Alert,
    ];
}

#[derive(Clone, Copy)]
enum Primitive {
    Line(&'static [(f32, f32)]),
    Closed(&'static [(f32, f32)]),
    Arc {
        cx: f32,
        cy: f32,
        r: f32,
        start_deg: f32,
        end_deg: f32,
    },
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        filled: bool,
    },
}

fn geometry(icon: Icon) -> &'static [Primitive] {
    match icon {
        Icon::Project => &[Primitive::Closed(&[
            (2.0, 4.5),
            (6.5, 4.5),
            (8.0, 6.0),
            (14.0, 6.0),
            (14.0, 13.0),
            (2.0, 13.0),
        ])],
        Icon::Terminal => &[
            Primitive::Closed(&[(2.0, 3.0), (14.0, 3.0), (14.0, 13.0), (2.0, 13.0)]),
            Primitive::Line(&[(5.0, 6.5), (7.5, 8.5), (5.0, 10.5)]),
            Primitive::Line(&[(9.5, 10.5), (11.0, 10.5)]),
        ],
        Icon::Host => &[
            Primitive::Closed(&[(3.0, 3.5), (13.0, 3.5), (13.0, 7.5), (3.0, 7.5)]),
            Primitive::Closed(&[(3.0, 8.5), (13.0, 8.5), (13.0, 12.5), (3.0, 12.5)]),
            Primitive::Circle {
                cx: 5.0,
                cy: 5.5,
                r: 0.7,
                filled: true,
            },
            Primitive::Circle {
                cx: 5.0,
                cy: 10.5,
                r: 0.7,
                filled: true,
            },
        ],
        Icon::ChevronRight => &[Primitive::Line(&[(6.0, 4.0), (10.0, 8.0), (6.0, 12.0)])],
        Icon::ChevronDown => &[Primitive::Line(&[(4.0, 6.0), (8.0, 10.0), (12.0, 6.0)])],
        Icon::Plus => &[
            Primitive::Line(&[(8.0, 3.5), (8.0, 12.5)]),
            Primitive::Line(&[(3.5, 8.0), (12.5, 8.0)]),
        ],
        Icon::Close => &[
            Primitive::Line(&[(4.0, 4.0), (12.0, 12.0)]),
            Primitive::Line(&[(12.0, 4.0), (4.0, 12.0)]),
        ],
        Icon::Settings => &[
            Primitive::Circle {
                cx: 8.0,
                cy: 8.0,
                r: 4.8,
                filled: false,
            },
            Primitive::Circle {
                cx: 8.0,
                cy: 8.0,
                r: 2.0,
                filled: false,
            },
            Primitive::Line(&[(12.8, 8.0), (14.2, 8.0)]),
            Primitive::Line(&[(11.394, 11.394), (12.384, 12.384)]),
            Primitive::Line(&[(8.0, 12.8), (8.0, 14.2)]),
            Primitive::Line(&[(4.606, 11.394), (3.616, 12.384)]),
            Primitive::Line(&[(3.2, 8.0), (1.8, 8.0)]),
            Primitive::Line(&[(4.606, 4.606), (3.616, 3.616)]),
            Primitive::Line(&[(8.0, 3.2), (8.0, 1.8)]),
            Primitive::Line(&[(11.394, 4.606), (12.384, 3.616)]),
        ],
        Icon::Lock => &[
            Primitive::Closed(&[(3.5, 7.5), (12.5, 7.5), (12.5, 13.5), (3.5, 13.5)]),
            Primitive::Arc {
                cx: 8.0,
                cy: 7.5,
                r: 3.2,
                start_deg: 180.0,
                end_deg: 360.0,
            },
            Primitive::Circle {
                cx: 8.0,
                cy: 10.3,
                r: 1.0,
                filled: true,
            },
        ],
        Icon::Search => &[
            Primitive::Circle {
                cx: 7.0,
                cy: 7.0,
                r: 4.0,
                filled: false,
            },
            Primitive::Line(&[(10.1, 10.1), (13.5, 13.5)]),
        ],
        Icon::Split => &[
            Primitive::Closed(&[(2.5, 3.0), (13.5, 3.0), (13.5, 13.0), (2.5, 13.0)]),
            Primitive::Line(&[(8.0, 3.0), (8.0, 13.0)]),
        ],
        Icon::Copy => &[
            Primitive::Closed(&[(5.5, 5.5), (13.5, 5.5), (13.5, 13.5), (5.5, 13.5)]),
            Primitive::Line(&[
                (3.0, 10.5),
                (2.5, 10.5),
                (2.5, 2.5),
                (10.5, 2.5),
                (10.5, 3.0),
            ]),
        ],
        Icon::Reload => &[
            Primitive::Arc {
                cx: 8.0,
                cy: 8.0,
                r: 5.0,
                start_deg: 40.0,
                end_deg: 320.0,
            },
            Primitive::Line(&[(9.5, 4.8), (11.83, 4.8), (11.83, 2.6)]),
        ],
        Icon::PanelLeft => &[
            Primitive::Closed(&[(2.5, 3.0), (13.5, 3.0), (13.5, 13.0), (2.5, 13.0)]),
            Primitive::Line(&[(6.0, 3.0), (6.0, 13.0)]),
        ],
        Icon::PanelRight => &[
            Primitive::Closed(&[(2.5, 3.0), (13.5, 3.0), (13.5, 13.0), (2.5, 13.0)]),
            Primitive::Line(&[(10.0, 3.0), (10.0, 13.0)]),
        ],
        Icon::Hide => &[
            Primitive::Line(&[(2.0, 8.0), (5.0, 4.8), (8.0, 4.0), (11.0, 4.8), (14.0, 8.0)]),
            Primitive::Line(&[
                (2.0, 8.0),
                (5.0, 11.2),
                (8.0, 12.0),
                (11.0, 11.2),
                (14.0, 8.0),
            ]),
            Primitive::Circle {
                cx: 8.0,
                cy: 8.0,
                r: 2.2,
                filled: false,
            },
            Primitive::Line(&[(3.0, 3.0), (13.0, 13.0)]),
        ],
        Icon::Minimize => &[Primitive::Line(&[(4.0, 8.0), (12.0, 8.0)])],
        Icon::Maximize => &[Primitive::Closed(&[
            (4.0, 4.0),
            (12.0, 4.0),
            (12.0, 12.0),
            (4.0, 12.0),
        ])],
        Icon::Restore => &[
            Primitive::Closed(&[(2.0, 2.0), (10.0, 2.0), (10.0, 10.0), (2.0, 10.0)]),
            Primitive::Closed(&[(6.0, 6.0), (14.0, 6.0), (14.0, 14.0), (6.0, 14.0)]),
        ],
        Icon::Dot => &[Primitive::Circle {
            cx: 8.0,
            cy: 8.0,
            r: 3.2,
            filled: true,
        }],
        Icon::Spinner => &[Primitive::Arc {
            cx: 8.0,
            cy: 8.0,
            r: 5.0,
            start_deg: -80.0,
            end_deg: 160.0,
        }],
        Icon::Alert => &[
            Primitive::Closed(&[(8.0, 2.5), (14.2, 13.2), (1.8, 13.2)]),
            Primitive::Line(&[(8.0, 6.3), (8.0, 9.8)]),
            Primitive::Circle {
                cx: 8.0,
                cy: 11.5,
                r: 0.7,
                filled: true,
            },
        ],
    }
}

fn arc_points(cx: f32, cy: f32, r: f32, start_deg: f32, end_deg: f32) -> Vec<(f32, f32)> {
    const SEGMENTS: u16 = 24;
    (0..=SEGMENTS)
        .map(|step| {
            let t = f32::from(step) / f32::from(SEGMENTS);
            let radians = (start_deg + (end_deg - start_deg) * t).to_radians();
            (cx + r * radians.cos(), cy + r * radians.sin())
        })
        .collect()
}

/// Paint `icon` centered inside `rect`. Maximize and restore use a bolder
/// stroke; all line icons get rounded caps.
pub(crate) fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let size = rect.width().min(rect.height());
    if size <= 0.0 {
        return;
    }
    let origin = Pos2::new(rect.center().x - size * 0.5, rect.center().y - size * 0.5);
    let scale = size / REFERENCE_SIZE;
    let map =
        |(x, y): (f32, f32)| -> Pos2 { Pos2::new(origin.x + x * scale, origin.y + y * scale) };

    let bold = matches!(icon, Icon::Maximize | Icon::Restore);
    let stroke_width = if bold {
        dim::ICON_STROKE * 2.0
    } else {
        dim::ICON_STROKE
    };
    let stroke = Stroke::new(stroke_width, color);
    // Radius of the round-cap circles at line endpoints (half the scaled stroke width).
    let round_radius = (stroke_width * scale * 0.5).max(1.0);

    for primitive in geometry(icon) {
        match primitive {
            Primitive::Line(points) => {
                let mapped: Vec<Pos2> = points.iter().copied().map(map).collect();
                if mapped.len() == 2 {
                    if round_radius > 0.0 {
                        painter.circle_filled(mapped[0], round_radius, color);
                        painter.circle_filled(mapped[1], round_radius, color);
                    }
                    painter.line_segment([mapped[0], mapped[1]], stroke);
                } else {
                    if round_radius > 0.0 {
                        for &p in &mapped {
                            painter.circle_filled(p, round_radius, color);
                        }
                    }
                    painter.add(Shape::line(mapped, stroke));
                }
            }
            Primitive::Closed(points) => {
                let mapped: Vec<Pos2> = points.iter().copied().map(map).collect();
                painter.add(Shape::closed_line(mapped, stroke));
            }
            Primitive::Arc {
                cx,
                cy,
                r,
                start_deg,
                end_deg,
            } => {
                let mapped: Vec<Pos2> = arc_points(*cx, *cy, *r, *start_deg, *end_deg)
                    .into_iter()
                    .map(map)
                    .collect();
                if round_radius > 0.0 {
                    if let (Some(first), Some(last)) = (mapped.first(), mapped.last()) {
                        painter.circle_filled(*first, round_radius, color);
                        painter.circle_filled(*last, round_radius, color);
                    }
                }
                painter.add(Shape::line(mapped, stroke));
            }
            Primitive::Circle { cx, cy, r, filled } => {
                let center = map((*cx, *cy));
                if *filled {
                    painter.circle_filled(center, *r * scale, color);
                } else {
                    painter.circle_stroke(center, *r * scale, stroke);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_in_box(x: f32, y: f32, icon: Icon) {
        assert!(
            (0.0..=REFERENCE_SIZE).contains(&x) && (0.0..=REFERENCE_SIZE).contains(&y),
            "{icon:?} point ({x}, {y}) escapes the 16 px reference box"
        );
    }

    #[test]
    fn every_icon_path_stays_inside_the_reference_box() {
        for icon in Icon::ALL {
            for primitive in geometry(icon) {
                match primitive {
                    Primitive::Line(points) | Primitive::Closed(points) => {
                        for &(x, y) in *points {
                            assert_in_box(x, y, icon);
                        }
                    }
                    Primitive::Circle { cx, cy, r, .. } => {
                        assert_in_box(cx - r, cy - r, icon);
                        assert_in_box(cx + r, cy + r, icon);
                    }
                    Primitive::Arc {
                        cx,
                        cy,
                        r,
                        start_deg,
                        end_deg,
                    } => {
                        for (x, y) in arc_points(*cx, *cy, *r, *start_deg, *end_deg) {
                            assert_in_box(x, y, icon);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn icon_set_has_unique_variants() {
        let mut seen = Vec::new();
        for icon in Icon::ALL {
            assert!(!seen.contains(&icon), "duplicate icon {icon:?}");
            seen.push(icon);
        }
        assert_eq!(seen.len(), 22);
    }
}
