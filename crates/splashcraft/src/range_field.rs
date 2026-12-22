//! Number fields typed freely and checked when the dialog's OK is pressed, as legacy 5.5's: a
//! number outside the range, or no number, brings the alert "Please enter a number between 1.00 and
//! 288.00 px." and the dialog stays open with what was typed. Fields legacy 5.5 clamps instead
//! (frame rate, Scale and Rotate) don't use it.

/// A field's range, and how its alert writes it.
#[derive(Debug, Clone, Copy)]
pub struct Range {
    pub min: f64,
    pub max: f64,
    /// Decimals in the alert ("1.00 and 288.00": 2; "2 and 300": 0).
    pub decimals: usize,
    /// The unit after the field's value and the alert's range ("px"), or "".
    pub unit: &'static str,
}

impl Range {
    /// Legacy 5.5's alert (its string -3822, "Please enter a number between %1 and %2.").
    pub fn message(&self) -> String {
        let unit = if self.unit.is_empty() {
            String::new()
        } else {
            format!(" {}", self.unit)
        };
        format!(
            "Please enter a number between {:.d$} and {:.d$}{unit}.",
            self.min,
            self.max,
            d = self.decimals
        )
    }

    /// The number typed (a unit after it allowed), if it is one within the range.
    pub fn parse(&self, text: &str) -> Option<f64> {
        let t = text.trim();
        let t = t.strip_suffix(self.unit).unwrap_or(t).trim();
        let v: f64 = t.parse().ok().filter(|v: &f64| v.is_finite())?;
        (self.min..=self.max).contains(&v).then_some(v)
    }

    /// How a value shows in the field ("10 px").
    pub fn show(&self, v: f64) -> String {
        let n = format!("{v:.2}");
        let n = n.trim_end_matches('0').trim_end_matches('.');
        if self.unit.is_empty() {
            n.to_owned()
        } else {
            format!("{n} {}", self.unit)
        }
    }
}

fn id(salt: &str) -> egui::Id {
    egui::Id::new(("range-field", salt))
}

/// The field (`salt` names it): what is typed is kept until [`take`] or [`forget`].
pub fn field(ui: &mut egui::Ui, salt: &str, value: f64, r: &Range, width: f32) -> egui::Response {
    let id = id(salt);
    let mut text = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| r.show(value));
    let resp = ui.add(egui::TextEdit::singleline(&mut text).desired_width(width));
    ui.data_mut(|d| d.insert_temp(id, text));
    resp
}

/// The field's value at OK: `value` if it wasn't drawn, else the number typed, or the
/// alert's text.
pub fn take(ctx: &egui::Context, salt: &str, value: f64, r: &Range) -> Result<f64, String> {
    match ctx.data(|d| d.get_temp::<String>(id(salt))) {
        None => Ok(value),
        Some(t) => r.parse(&t).ok_or_else(|| r.message()),
    }
}

/// Drops what was typed (the dialog closed).
pub fn forget(ctx: &egui::Context, salt: &str) {
    ctx.data_mut(|d| d.remove::<String>(id(salt)));
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: Range = Range {
        min: 1.0,
        max: 288.0,
        decimals: 2,
        unit: "px",
    };
    const UNDO: Range = Range {
        min: 2.0,
        max: 300.0,
        decimals: 0,
        unit: "",
    };

    #[test]
    fn messages_as_legacy() {
        assert_eq!(
            GRID.message(),
            "Please enter a number between 1.00 and 288.00 px."
        );
        assert_eq!(UNDO.message(), "Please enter a number between 2 and 300.");
    }

    #[test]
    fn parsing() {
        assert_eq!(GRID.parse("10 px"), Some(10.0));
        assert_eq!(GRID.parse(" 12.5"), Some(12.5));
        assert_eq!(GRID.parse("0 px"), None);
        assert_eq!(GRID.parse("abc"), None);
        assert_eq!(GRID.parse("289"), None);
        assert_eq!(UNDO.parse("9999"), None);
        assert_eq!(GRID.show(10.0), "10 px");
        assert_eq!(UNDO.show(100.0), "100");
    }
}
