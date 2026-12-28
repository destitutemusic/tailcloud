//! Public Share Links.
//!
//! Download and Drop Links exposed through Tailscale Funnel at `/s/<token>`:
//! link model and storage, password throttling, recipient pages, uploads,
//! streamed zips and the Funnel mount lifecycle. This module currently
//! carries the active-link seam the Host Quit flow uses; it returns no active
//! links until the Share Links ticket lands.

/// Source of the number of active Share Links on this Host.
pub trait ActiveLinks: Send + Sync {
    fn active_link_count(&self) -> usize;
}

/// The seam's default until Share Links exist: no active links.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoActiveLinks;

impl ActiveLinks for NoActiveLinks {
    fn active_link_count(&self) -> usize {
        0
    }
}

/// Copy shown when quitting with active Share Links would take them offline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuitWarning {
    pub count: usize,
    pub title: String,
    pub body: String,
}

/// Returns the Quit warning when active links exist; `None` means quit
/// normally without a warning.
pub fn quit_warning(links: &dyn ActiveLinks) -> Option<QuitWarning> {
    let count = links.active_link_count();
    if count == 0 {
        return None;
    }
    let verb = if count == 1 { "Link is" } else { "Links are" };
    Some(QuitWarning {
        count,
        title: format!("Quit TailCloud while {count} Share {verb} active?"),
        body: "Quitting takes these links offline immediately. Recipients see an error until you reopen TailCloud.".to_string(),
    })
}
