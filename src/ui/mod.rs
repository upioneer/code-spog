pub mod cockpit;
pub mod dir_picker;
pub mod modals;
pub mod onboarding;
pub mod workspace_view;

use ratatui::layout::{Constraint, Direction, Layout, Rect};

pub const BRAILLE_SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// ANSI Shadow wordmark normalized to equal width with 2-space outer margins.
pub const CODE_SPOG_LOGO: [&str; 6] = [
    "   ██████╗ ██████╗ ██████╗ ███████╗    ███████╗██████╗  ██████╗  ██████╗   ",
    "  ██╔════╝██╔═══██╗██╔══██╗██╔════╝    ██╔════╝██╔══██╗██╔═══██╗██╔════╝   ",
    "  ██║     ██║   ██║██║  ██║█████╗      ███████╗██████╔╝██║   ██║██║  ███╗  ",
    "  ██║     ██║   ██║██║  ██║██╔══╝      ╚════██║██╔═══╝ ██║   ██║██║   ██║  ",
    "  ╚██████╗╚██████╔╝██████╔╝███████╗    ███████║██║     ╚██████╔╝╚██████╔╝  ",
    "   ╚═════╝ ╚═════╝ ╚═════╝ ╚══════╝    ╚══════╝╚═╝      ╚═════╝  ╚═════╝   ",
];

pub fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}
