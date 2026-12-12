pub mod activity;
pub mod desktop;
pub mod epic;
pub mod game_pass;
pub mod installed_stores;
pub mod launch;
pub mod library;
pub mod metadata;
#[cfg(all(windows, any(feature = "desktop", test)))]
mod monitor;
pub mod steam;
pub mod workspace;
pub mod xbox;
#[cfg(any(feature = "desktop", test))]
mod xbox_account;

#[cfg(feature = "desktop")]
mod store_cache;
