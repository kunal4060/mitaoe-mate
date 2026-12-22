use super::*;
#[test]
fn marks_figures_are_null_until_declared() {
    // Negative/non-finite figures are drift, never a relayed score;
    // an undeclared component relays null, never 0.
    assert_eq!(sane_figure(None), None);
    assert_eq!(sane_figure(Some(-1.0)), None);
    assert_eq!(sane_figure(Some(f64::NAN)), None);
    assert_eq!(sane_figure(Some(0.0)), Some(0.0));
}
